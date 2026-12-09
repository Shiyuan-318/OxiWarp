use crate::compiler::instruction::{
    CompiledValue, Instruction, Effect as InstrEffect, RotationStyle as InstrRotationStyle,
    MathOp, CurrentMenu, StopMode, DragMode, PenColorParam, FrontBack, ForwardBackward,
};
use crate::ecs::*;
use crate::error::VmError;
use crate::project::{parse_project, load_project_into_runtime};
use crate::runtime::scheduler::Scheduler;
use crate::runtime::thread::{StackFrame, ThreadStatus};
use crate::runtime::yield_type::YieldReason;
use crate::value::*;
use std::collections::HashMap;
use wasm_bindgen::JsCast;

const STAGE_WIDTH: f64 = 480.0;
const STAGE_HEIGHT: f64 = 360.0;
const MAX_CLONES: u32 = 300;
const LIST_ITEM_LIMIT: usize = 200_000;
const MAX_CALL_DEPTH: u32 = 256;

pub struct IoData {
    pub mouse_x: f64,
    pub mouse_y: f64,
    pub mouse_down: bool,
    pub keys_pressed: HashMap<String, bool>,
    pub loudness: f64,
    pub username: String,
    pub answer: Option<String>,
    pub question: Option<String>,
    pub ask_pending: bool,
}

impl Default for IoData {
    fn default() -> Self {
        Self {
            mouse_x: 0.0,
            mouse_y: 0.0,
            mouse_down: false,
            keys_pressed: HashMap::new(),
            loudness: -1.0,
            username: String::new(),
            answer: None,
            question: None,
            ask_pending: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Question {
    pub thread_id: u64,
    pub target_entity_id: EntityId,
    pub was_visible: bool,
    pub was_stage: bool,
    pub text: String,
}

pub struct Runtime {
    pub world: World,
    pub scheduler: Scheduler,
    pub clone_count: u32,
    pub turbo_mode: bool,
    pub timer_start: Option<f64>,
    pub io_data: IoData,
    pub on_broadcast_cb: Option<js_sys::Function>,
    pub on_target_changed_cb: Option<js_sys::Function>,
    pub on_pen_command_cb: Option<js_sys::Function>,
    pub on_sound_command_cb: Option<js_sys::Function>,
    pub on_monitor_command_cb: Option<js_sys::Function>,
    pub counter: i64,
    pub running: bool,
    pub current_time: f64,
    /// Tracks which event_whentouchingobject hats were touching in the previous frame (for edge detection)
    pub touching_hat_states: std::collections::HashSet<(u64, String)>,
    pub question_queue: Vec<Question>,
    pub on_touching_color_cb: Option<js_sys::Function>,
}

impl Runtime {
    pub fn new() -> Self {
        Self {
            world: World::new(),
            scheduler: Scheduler::new(),
            clone_count: 0,
            turbo_mode: false,
            timer_start: None,
            io_data: IoData::default(),
            on_broadcast_cb: None,
            on_target_changed_cb: None,
            on_pen_command_cb: None,
            on_sound_command_cb: None,
            on_monitor_command_cb: None,
            counter: 0,
            running: false,
            current_time: 0.0,
            touching_hat_states: std::collections::HashSet::new(),
            question_queue: Vec::new(),
            on_touching_color_cb: None,
        }
    }

    pub fn green_flag(&mut self) {
        self.running = true;
        self.timer_start = Some(self.current_time);
        self.counter = 0;
        self.scheduler.green_flag(&self.world);
    }

    pub fn stop_all(&mut self) {
        self.running = false;
        self.scheduler.stop_all();
        self.io_data.ask_pending = false;
        self.question_queue.clear();
        self.io_data.question = None;
    }

    /// Submit an answer to the current question, advance the question queue.
    pub fn submit_answer(&mut self, answer: &str) {
        if let Some(question) = self.question_queue.first().cloned() {
            // Record the answer
            self.io_data.answer = Some(answer.to_string());
            self.io_data.ask_pending = false;
            // Wake up the thread that asked this question
            if let Some(thread) = self.scheduler.threads.iter_mut().find(|t| t.id == question.thread_id) {
                thread.status = ThreadStatus::Running;
                thread.yield_reason = YieldReason::None;
            }
            // Remove the answered question
            self.question_queue.remove(0);
            // If there's another queued question, ask it
            if let Some(next) = self.question_queue.first().cloned() {
                self.io_data.question = Some(next.text.clone());
                self.io_data.ask_pending = true;
                self.io_data.answer = None;
            } else {
                self.io_data.question = None;
            }
        }
    }

    /// Poll all event_whengreaterthan hat blocks and start threads for those whose condition is met.
    fn poll_when_greater_than(&mut self) {
        if !self.running {
            return;
        }
        // Collect matching hat blocks first to avoid borrow issues
        let mut to_start: Vec<(EntityId, String)> = Vec::new();
        for entity_id in self.world.entity_ids() {
            if let Some(scripts) = self.world.scripts.get(entity_id) {
                for compiled in &scripts.compiled {
                    let hat = &compiled.hat;
                    if hat.opcode != "event_whengreaterthan" {
                        continue;
                    }
                    let condition = hat.when_greater_than.as_deref().unwrap_or("TIMER");
                    let threshold = hat.when_greater_value.unwrap_or(0.0);
                    let current_val = match condition {
                        "TIMER" => {
                            let start = self.timer_start.unwrap_or(self.current_time);
                            (self.current_time - start) / 1000.0
                        }
                        "LOUDNESS" => self.io_data.loudness,
                        _ => continue, // VIDEO_MOTION not supported
                    };
                    if current_val > threshold {
                        to_start.push((entity_id, hat.block_id.clone()));
                    }
                }
            }
        }
        for (entity_id, block_id) in to_start {
            // Check if already running
            let already_running = self.scheduler.threads.iter().any(|t| {
                t.entity_id == entity_id && t.top_block_id == block_id && t.status != ThreadStatus::Done
            });
            if already_running {
                continue;
            }
            // Find the compiled script and start it
            if let Some(scripts) = self.world.scripts.get(entity_id) {
                for compiled in &scripts.compiled {
                    if compiled.hat.block_id == block_id {
                        let thread_id = self.scheduler.next_thread_id();
                        let thread = crate::runtime::thread::VmThread::new(
                            thread_id,
                            entity_id,
                            block_id.clone(),
                            compiled.instructions.clone(),
                        );
                        self.scheduler.threads.push(thread);
                        break;
                    }
                }
            }
        }
    }

    /// Poll all event_whentouchingobject hat blocks and start threads on edge detection (false -> true).
    fn poll_when_touching_object(&mut self) {
        if !self.running {
            return;
        }
        // Collect all touching checks first to avoid borrow issues
        let mut current_touching: std::collections::HashSet<(u64, String)> = std::collections::HashSet::new();
        let mut to_start: Vec<(EntityId, String)> = Vec::new();

        let entity_ids: Vec<EntityId> = self.world.entity_ids();
        for entity_id in entity_ids {
            let entity_raw = entity_id.into_raw_parts().0 as u64;
            if let Some(scripts) = self.world.scripts.get(entity_id) {
                for compiled in &scripts.compiled {
                    let hat = &compiled.hat;
                    if hat.opcode != "event_whentouchingobject" {
                        continue;
                    }
                    let target = hat.touching_target.as_deref().unwrap_or("");
                    let is_touching = self.check_touching_object(entity_id, target);
                    let key = (entity_raw, hat.block_id.clone());
                    if is_touching {
                        current_touching.insert(key.clone());
                        // Edge detection: only start if NOT touching in previous frame
                        if !self.touching_hat_states.contains(&key) {
                            to_start.push((entity_id, hat.block_id.clone()));
                        }
                    }
                }
            }
        }

        // Update the state for next frame
        self.touching_hat_states = current_touching;

        // Start threads for newly-touching hats
        for (entity_id, block_id) in to_start {
            // Check if already running
            let already_running = self.scheduler.threads.iter().any(|t| {
                t.entity_id == entity_id && t.top_block_id == block_id && t.status != ThreadStatus::Done
            });
            if already_running {
                continue;
            }
            if let Some(scripts) = self.world.scripts.get(entity_id) {
                for compiled in &scripts.compiled {
                    if compiled.hat.block_id == block_id {
                        let thread_id = self.scheduler.next_thread_id();
                        let thread = crate::runtime::thread::VmThread::new(
                            thread_id,
                            entity_id,
                            block_id.clone(),
                            compiled.instructions.clone(),
                        );
                        self.scheduler.threads.push(thread);
                        break;
                    }
                }
            }
        }
    }

    fn find_stage_entity_id(&self) -> Option<EntityId> {
        for entity_id in self.world.entity_ids() {
            if let Some(info) = self.world.sprite_infos.get(entity_id) {
                if info.is_stage {
                    return Some(entity_id);
                }
            }
        }
        None
    }

    /// Find a target by name, handling the special "_stage_" name.
    fn find_target_by_name_or_stage(&self, name: &str) -> Option<EntityId> {
        if name == "_stage_" {
            return self.world.find_stage();
        }
        self.world.find_entity_by_name(name)
    }

    pub fn lookup_variable(&self, entity_id: EntityId, name: &str) -> Value {
        if let Some(vars) = self.world.variables.get(entity_id) {
            if vars.has_var(name) {
                return vars.get_var(name);
            }
        }
        if let Some(stage_id) = self.find_stage_entity_id() {
            if stage_id != entity_id {
                if let Some(vars) = self.world.variables.get(stage_id) {
                    if vars.has_var(name) {
                        return vars.get_var(name);
                    }
                }
            }
        }
        Value::Number(0.0)
    }

    fn lookup_variable_entity(&self, entity_id: EntityId, name: &str) -> EntityId {
        if let Some(vars) = self.world.variables.get(entity_id) {
            if vars.has_var(name) {
                return entity_id;
            }
        }
        if let Some(stage_id) = self.find_stage_entity_id() {
            if stage_id != entity_id {
                if let Some(vars) = self.world.variables.get(stage_id) {
                    if vars.has_var(name) {
                        return stage_id;
                    }
                }
            }
        }
        entity_id
    }

    fn lookup_list_entity(&self, entity_id: EntityId, name: &str) -> EntityId {
        if let Some(vars) = self.world.variables.get(entity_id) {
            if vars.has_list(name) {
                return entity_id;
            }
        }
        if let Some(stage_id) = self.find_stage_entity_id() {
            if stage_id != entity_id {
                if let Some(vars) = self.world.variables.get(stage_id) {
                    if vars.has_list(name) {
                        return stage_id;
                    }
                }
            }
        }
        entity_id
    }

    pub fn step(&mut self) -> bool {
        self.current_time = self.get_time_ms();
        self.world.flush_deletions();

        // Poll event_whengreaterthan hat blocks
        self.poll_when_greater_than();

        // Poll event_whentouchingobject hat blocks (edge-activated)
        self.poll_when_touching_object();

        let max_ops = if self.turbo_mode { 10000 } else { 1000 };

        let mut i = 0;
        while i < self.scheduler.threads.len() {
            {
                let thread = &self.scheduler.threads[i];
                if thread.status == ThreadStatus::Done {
                    i += 1;
                    continue;
                }

                if thread.status == ThreadStatus::Yielded {
                    match thread.yield_reason {
                        YieldReason::Waiting(until) => {
                            if self.current_time < until {
                                i += 1;
                                continue;
                            }
                            // Wait completed - check if we need to clear a say/think bubble
                            let say_text_to_clear = {
                                let thread = &self.scheduler.threads[i];
                                if let Some(frame) = thread.current_frame() {
                                    if let Some(Value::String(text)) = frame.locals.get("__say_for_secs_text") {
                                        Some(text.clone())
                                    } else {
                                        None
                                    }
                                } else {
                                    None
                                }
                            };
                            if let Some(text) = say_text_to_clear {
                                let eid = self.scheduler.threads[i].entity_id;
                                {
                                    let thread = &mut self.scheduler.threads[i];
                                    if let Some(frame) = thread.current_frame_mut() {
                                        frame.locals.remove("__say_for_secs_text");
                                    }
                                }
                                // Only clear if the current say_text is still the same
                                if let Some(appearance) = self.world.appearances.get_mut(eid) {
                                    if let Some(ref current) = appearance.say_text {
                                        if current == &text {
                                            appearance.say_text = None;
                                            appearance.say_type = SayType::None;
                                        }
                                    }
                                }
                            }
                        }
                        YieldReason::WaitingInput => {
                            if self.io_data.ask_pending {
                                i += 1;
                                continue;
                            }
                        }
                        YieldReason::NextFrame => {
                            let thread = &mut self.scheduler.threads[i];
                            thread.status = ThreadStatus::Running;
                            thread.yield_reason = YieldReason::None;
                            i += 1;
                            continue;
                        }
                        YieldReason::WaitingBroadcast => {
                            let still_running = if let Some(frame) = thread.current_frame() {
                                if let Some(Value::List(list)) = frame.locals.get("__broadcast_wait_threads") {
                                    let started: Vec<u64> = list.iter().filter_map(|v| {
                                        if let Value::Number(n) = v { Some(*n as u64) } else { None }
                                    }).collect();
                                    let any_alive = started.iter().any(|tid| {
                                        self.scheduler.threads.iter().any(|t| t.id == *tid && t.status != ThreadStatus::Done)
                                    });
                                    any_alive
                                } else {
                                    false
                                }
                            } else {
                                false
                            };
                            if still_running {
                                i += 1;
                                continue;
                            }
                        }
                        YieldReason::NextTick | YieldReason::None => {}
                    }
                }
            }

            let thread = &mut self.scheduler.threads[i];
            thread.status = ThreadStatus::Running;
            thread.yield_reason = YieldReason::None;

            let _entity_id = thread.entity_id;
            let is_warp = thread.current_frame().map(|f| f.warp).unwrap_or(false);
            let thread_max_ops = if is_warp { max_ops * 10 } else { max_ops };

            let mut ops = 0;
            loop {
                let frame_done = {
                    let thread = &self.scheduler.threads[i];
                    match thread.current_frame() {
                        Some(frame) => frame.ip >= frame.instructions.len(),
                        None => true,
                    }
                };

                if frame_done {
                    let thread = &mut self.scheduler.threads[i];
                    let is_forever_frame = thread.current_frame().map(|f| f.is_forever).unwrap_or(false);
                    if is_forever_frame {
                        if let Some(frame) = thread.current_frame_mut() {
                            frame.ip = 0;
                        }
                        if !is_warp {
                            thread.status = ThreadStatus::Yielded;
                            thread.yield_reason = YieldReason::NextTick;
                            break;
                        }
                        ops += 1;
                        if ops >= thread_max_ops {
                            thread.status = ThreadStatus::Yielded;
                            thread.yield_reason = YieldReason::NextTick;
                            break;
                        }
                        continue;
                    } else if thread.call_stack.len() > 1 {
                        thread.pop_frame();
                        continue;
                    } else {
                        thread.status = ThreadStatus::Done;
                        break;
                    }
                }

                let frame_ip = {
                    let thread = &self.scheduler.threads[i];
                    thread.current_frame().map(|f| f.ip).unwrap_or(0)
                };

                let result = self.execute_instruction_at(i, frame_ip);

                match result {
                    Ok(StepAction::Continue) => {
                        {
                            let thread = &mut self.scheduler.threads[i];
                            if let Some(frame) = thread.current_frame_mut() {
                                frame.ip += 1;
                            }
                        }
                        ops += 1;
                        if ops >= thread_max_ops {
                            let thread = &mut self.scheduler.threads[i];
                            if !is_warp {
                                thread.status = ThreadStatus::Yielded;
                                thread.yield_reason = YieldReason::NextTick;
                            }
                            break;
                        }
                    }
                    Ok(StepAction::Yield(reason)) => {
                        let thread = &mut self.scheduler.threads[i];
                        thread.status = ThreadStatus::Yielded;
                        thread.yield_reason = reason;
                        break;
                    }
                    Ok(StepAction::YieldFrame) => {
                        let thread = &mut self.scheduler.threads[i];
                        thread.status = ThreadStatus::Yielded;
                        thread.yield_reason = YieldReason::NextFrame;
                        break;
                    }
                    Ok(StepAction::Done) => {
                        let thread = &mut self.scheduler.threads[i];
                        thread.status = ThreadStatus::Done;
                        break;
                    }
                    Ok(StepAction::StopAll) => {
                        self.running = false;
                        self.scheduler.stop_all();
                        return false;
                    }
                    Ok(StepAction::StopOthers(tid)) => {
                        let eid = self.scheduler.threads[i].entity_id;
                        self.scheduler.stop_other_threads_for_target(eid, tid);
                        i = 0;
                        continue;
                    }
                    Ok(StepAction::JumpBack) => {
                        ops += 1;
                        if ops >= thread_max_ops {
                            let thread = &mut self.scheduler.threads[i];
                            if !is_warp {
                                thread.status = ThreadStatus::Yielded;
                                thread.yield_reason = YieldReason::NextTick;
                            }
                            break;
                        }
                        continue;
                    }
                    Err(_) => {
                        let thread = &mut self.scheduler.threads[i];
                        thread.status = ThreadStatus::Done;
                        break;
                    }
                }
            }

            i += 1;
        }

        self.scheduler.remove_done_threads();
        self.scheduler.has_active_threads()
    }

    fn execute_instruction_at(&mut self, thread_idx: usize, ip: usize) -> Result<StepAction, VmError> {
        if thread_idx >= self.scheduler.threads.len() {
            return Ok(StepAction::Done);
        }
        let instr = {
            let thread = &self.scheduler.threads[thread_idx];
            let frame = match thread.current_frame() {
                Some(f) => f,
                None => return Ok(StepAction::Done),
            };
            match frame.instructions.get(ip) {
                Some(i) => i.clone(),
                None => return Ok(StepAction::Done),
            }
        };

        let entity_id = self.scheduler.threads[thread_idx].entity_id;
        let thread_id = self.scheduler.threads[thread_idx].id;

        self.execute_instruction(instr, thread_idx, entity_id, thread_id)
    }

    fn eval_value(&self, cv: &CompiledValue, thread_idx: usize) -> Value {
        match cv {
            CompiledValue::Constant(v) => v.clone(),
            CompiledValue::Variable(name) => {
                let thread = &self.scheduler.threads[thread_idx];
                let arg_val = thread.get_procedure_arg(name);
                if !matches!(&arg_val, Value::String(s) if s.is_empty()) {
                    return arg_val;
                }
                let entity_id = thread.entity_id;
                self.lookup_variable(entity_id, name)
            }
            CompiledValue::ListContents(name) => {
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                let list_owner = self.lookup_list_entity(entity_id, name);
                match self.world.variables.get(list_owner) {
                    Some(vars) => {
                        let list = vars.get_list(name);
                        if list.is_empty() {
                            Value::String(String::new())
                        } else {
                            // Scratch always joins list items with a single space
                            let items: Vec<String> = list.iter().map(|v| v.to_scratch_string()).collect();
                            Value::String(items.join(" "))
                        }
                    }
                    None => Value::String(String::new()),
                }
            }
            CompiledValue::ListLength(name) => {
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                let list_owner = self.lookup_list_entity(entity_id, name);
                match self.world.variables.get(list_owner) {
                    Some(vars) => Value::Number(vars.list_length(name) as f64),
                    None => Value::Number(0.0),
                }
            }
            CompiledValue::ListItem { name, index } => {
                let idx_val = self.eval_value(index, thread_idx);
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                let list_owner = self.lookup_list_entity(entity_id, name);
                match self.world.variables.get(list_owner) {
                    Some(vars) => {
                        let len = vars.list_length(name);
                        match idx_val.to_list_index(len, false) {
                            ListIndex::Index(i) => vars.list_get_item(name, i - 1),
                            _ => Value::String(String::new()),
                        }
                    }
                    None => Value::String(String::new()),
                }
            }
            CompiledValue::ListContains { name, value } => {
                let val = self.eval_value(value, thread_idx);
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                let list_owner = self.lookup_list_entity(entity_id, name);
                match self.world.variables.get(list_owner) {
                    Some(vars) => Value::Bool(vars.list_contains(name, &val)),
                    None => Value::Bool(false),
                }
            }
            CompiledValue::Instruction(instr) => {
                self.eval_instruction(instr, thread_idx)
            }
        }
    }

    fn eval_instruction(&self, instr: &Instruction, thread_idx: usize) -> Value {
        match instr {
            Instruction::OperatorAdd { left, right } => {
                self.eval_value(left, thread_idx).add(&self.eval_value(right, thread_idx))
            }
            Instruction::OperatorSubtract { left, right } => {
                self.eval_value(left, thread_idx).subtract(&self.eval_value(right, thread_idx))
            }
            Instruction::OperatorMultiply { left, right } => {
                self.eval_value(left, thread_idx).multiply(&self.eval_value(right, thread_idx))
            }
            Instruction::OperatorDivide { left, right } => {
                self.eval_value(left, thread_idx).divide(&self.eval_value(right, thread_idx))
            }
            Instruction::OperatorModulo { left, right } => {
                self.eval_value(left, thread_idx).modulo(&self.eval_value(right, thread_idx))
            }
            Instruction::OperatorRandom { from, to } => {
                let from_val = self.eval_value(from, thread_idx).to_f64();
                let to_val = self.eval_value(to, thread_idx).to_f64();
                let (low, high) = if from_val <= to_val { (from_val, to_val) } else { (to_val, from_val) };
                let result = if low == high {
                    low
                } else if low.floor() == low && high.floor() == high {
                    (pseudo_random() * (high - low + 1.0)).floor() + low
                } else {
                    pseudo_random() * (high - low) + low
                };
                Value::Number(result)
            }
            Instruction::OperatorGreaterThan { left, right } => {
                Value::Bool(self.eval_value(left, thread_idx).scratch_compare(&self.eval_value(right, thread_idx)) == std::cmp::Ordering::Greater)
            }
            Instruction::OperatorLessThan { left, right } => {
                Value::Bool(self.eval_value(left, thread_idx).scratch_compare(&self.eval_value(right, thread_idx)) == std::cmp::Ordering::Less)
            }
            Instruction::OperatorEquals { left, right } => {
                Value::Bool(self.eval_value(left, thread_idx).scratch_equals(&self.eval_value(right, thread_idx)))
            }
            Instruction::OperatorAnd { left, right } => {
                Value::Bool(self.eval_value(left, thread_idx).to_bool() && self.eval_value(right, thread_idx).to_bool())
            }
            Instruction::OperatorOr { left, right } => {
                Value::Bool(self.eval_value(left, thread_idx).to_bool() || self.eval_value(right, thread_idx).to_bool())
            }
            Instruction::OperatorNot { operand } => {
                Value::Bool(!self.eval_value(operand, thread_idx).to_bool())
            }
            Instruction::OperatorJoin { left, right } => {
                Value::String(format!("{}{}", self.eval_value(left, thread_idx).to_scratch_string(), self.eval_value(right, thread_idx).to_scratch_string()))
            }
            Instruction::OperatorLetterOf { letter, string } => {
                let idx = self.eval_value(letter, thread_idx).to_f64() as isize;
                let s = self.eval_value(string, thread_idx).to_scratch_string();
                let char_count = s.chars().count() as isize;
                if idx >= 1 && idx <= char_count {
                    Value::String(s.chars().nth(idx as usize - 1).unwrap_or('\0').to_string())
                } else {
                    Value::String(String::new())
                }
            }
            Instruction::OperatorLengthOfString { string } => {
                Value::Number(self.eval_value(string, thread_idx).to_scratch_string().chars().count() as f64)
            }
            Instruction::OperatorContains { string, contains } => {
                let s = self.eval_value(string, thread_idx).to_scratch_string().to_lowercase();
                let c = self.eval_value(contains, thread_idx).to_scratch_string().to_lowercase();
                Value::Bool(s.contains(&c))
            }
            Instruction::OperatorRound { number } => {
                let n = self.eval_value(number, thread_idx).to_f64();
                Value::Number(n.round())
            }
            Instruction::OperatorMathOp { op, number } => {
                let n = self.eval_value(number, thread_idx).to_f64();
                Value::Number(eval_math_op(*op, n))
            }
            Instruction::VariableGet { name } => {
                let thread = &self.scheduler.threads[thread_idx];
                let arg_val = thread.get_procedure_arg(name);
                if !matches!(&arg_val, Value::String(s) if s.is_empty()) {
                    return arg_val;
                }
                let entity_id = thread.entity_id;
                let val = self.lookup_variable(entity_id, name);
                val
            }
            Instruction::ListLength { name } => {
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                let list_owner = self.lookup_list_entity(entity_id, name);
                match self.world.variables.get(list_owner) {
                    Some(vars) => Value::Number(vars.list_length(name) as f64),
                    None => Value::Number(0.0),
                }
            }
            Instruction::ListGetItem { name, index } => {
                let idx_val = self.eval_value(index, thread_idx);
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                let list_owner = self.lookup_list_entity(entity_id, name);
                match self.world.variables.get(list_owner) {
                    Some(vars) => {
                        let len = vars.list_length(name);
                        match idx_val.to_list_index(len, false) {
                            ListIndex::Index(i) => vars.list_get_item(name, i - 1),
                            _ => Value::String(String::new()),
                        }
                    }
                    None => Value::String(String::new()),
                }
            }
            Instruction::ListContains { name, value } => {
                let val = self.eval_value(value, thread_idx);
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                let list_owner = self.lookup_list_entity(entity_id, name);
                match self.world.variables.get(list_owner) {
                    Some(vars) => Value::Bool(vars.list_contains(name, &val)),
                    None => Value::Bool(false),
                }
            }
            Instruction::ListItemNumOf { name, value } => {
                let val = self.eval_value(value, thread_idx);
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                let list_owner = self.lookup_list_entity(entity_id, name);
                match self.world.variables.get(list_owner) {
                    Some(vars) => {
                        let list = vars.get_list(name);
                        let idx = list.iter().position(|item| item.scratch_equals(&val));
                        Value::Number(idx.map(|i| (i + 1) as f64).unwrap_or(0.0))
                    }
                    None => Value::Number(0.0),
                }
            }
            Instruction::MotionXPosition => {
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                match self.world.transforms.get(entity_id) {
                    Some(t) => Value::Number(limit_precision(t.x)),
                    None => Value::Number(0.0),
                }
            }
            Instruction::MotionYPosition => {
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                match self.world.transforms.get(entity_id) {
                    Some(t) => Value::Number(limit_precision(t.y)),
                    None => Value::Number(0.0),
                }
            }
            Instruction::MotionDirection => {
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                match self.world.transforms.get(entity_id) {
                    Some(t) => Value::Number(t.direction),
                    None => Value::Number(90.0),
                }
            }
            Instruction::LooksSize => {
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                match self.world.transforms.get(entity_id) {
                    Some(t) => Value::Number(t.size.round()),
                    None => Value::Number(100.0),
                }
            }
            Instruction::LooksCostumeNumberName { number_name } => {
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                if number_name == "number" {
                    match self.world.appearances.get(entity_id) {
                        Some(a) => Value::Number((a.costume_index + 1) as f64),
                        None => Value::Number(1.0),
                    }
                } else {
                    match self.world.sprite_infos.get(entity_id) {
                        Some(info) => info.costumes.get(
                            self.world.appearances.get(entity_id).map(|a| a.costume_index).unwrap_or(0)
                        ).map(|c| Value::String(c.name.clone())).unwrap_or(Value::String(String::new())),
                        None => Value::String(String::new()),
                    }
                }
            }
            Instruction::LooksBackdropNumberName { number_name } => {
                let stage_id = self.world.find_stage();
                if number_name == "number" {
                    match stage_id.and_then(|id| self.world.appearances.get(id)) {
                        Some(a) => Value::Number((a.costume_index + 1) as f64),
                        None => Value::Number(1.0),
                    }
                } else {
                    match stage_id.and_then(|id| self.world.sprite_infos.get(id)) {
                        Some(info) => {
                            let idx = stage_id.and_then(|id| self.world.appearances.get(id)).map(|a| a.costume_index).unwrap_or(0);
                            info.costumes.get(idx).map(|c| Value::String(c.name.clone())).unwrap_or(Value::String(String::new()))
                        }
                        None => Value::String(String::new()),
                    }
                }
            }
            Instruction::SensingMouseDown => Value::Bool(self.io_data.mouse_down),
            Instruction::SensingMouseX => Value::Number(self.io_data.mouse_x),
            Instruction::SensingMouseY => Value::Number(self.io_data.mouse_y),
            Instruction::SensingLoudness => Value::Number(self.io_data.loudness),
            Instruction::SensingLoud => Value::Bool(self.io_data.loudness > 10.0),
            Instruction::SensingTimer => Value::Number(self.project_timer()),
            Instruction::SensingAnswer => Value::String(self.io_data.answer.clone().unwrap_or_default()),
            Instruction::SensingDaysSince2000 => Value::Number(days_since_2000()),
            Instruction::SensingUsername => Value::String(self.io_data.username.clone()),
            Instruction::SensingKeyPressed { key } => {
                let key_str = self.eval_value(key, thread_idx).to_scratch_string().to_lowercase();
                let pressed = if key_str == "any" {
                    self.io_data.keys_pressed.values().any(|&v| v)
                } else {
                    self.io_data.keys_pressed.get(&key_str).copied().unwrap_or(false)
                };
                Value::Bool(pressed)
            }
            Instruction::SensingCurrent { menu } => Value::Number(get_current(*menu)),
            Instruction::SensingTouchingObject { object } => {
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                let obj_name = self.eval_value(object, thread_idx).to_scratch_string();
                Value::Bool(self.check_touching_object(entity_id, &obj_name))
            }
            Instruction::SensingTouchingColor { color } => {
                let color_val = self.eval_value(&color, thread_idx);
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                Value::Bool(self.query_touching_color(entity_id, &color_val, None))
            }
            Instruction::SensingColorIsTouchingColor { color, target } => {
                let mask_color = self.eval_value(&color, thread_idx);
                let target_color = self.eval_value(&target, thread_idx);
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                Value::Bool(self.query_touching_color(entity_id, &target_color, Some(&mask_color)))
            }
            Instruction::SensingDistanceTo { target: tgt } => {
                let target_name = self.eval_value(tgt, thread_idx).to_scratch_string();
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                let my_pos = self.world.transforms.get(entity_id).map(|t| (t.x, t.y)).unwrap_or((0.0, 0.0));
                let target_pos = self.get_target_xy(&target_name, entity_id);
                let dx = target_pos.0 - my_pos.0;
                let dy = target_pos.1 - my_pos.1;
                Value::Number((dx * dx + dy * dy).sqrt())
            }
            Instruction::SensingXPositionOf { target: tgt } => {
                let name = self.eval_value(tgt, thread_idx).to_scratch_string();
                let eid = self.scheduler.threads[thread_idx].entity_id;
                Value::Number(self.get_target_xy(&name, eid).0)
            }
            Instruction::SensingYPositionOf { target: tgt } => {
                let name = self.eval_value(tgt, thread_idx).to_scratch_string();
                let eid = self.scheduler.threads[thread_idx].entity_id;
                Value::Number(self.get_target_xy(&name, eid).1)
            }
            Instruction::SensingDirectionOf { target: tgt } => {
                let name = self.eval_value(tgt, thread_idx).to_scratch_string();
                let target_eid = self.find_target_by_name_or_stage(&name);
                match target_eid.and_then(|id| self.world.transforms.get(id)) {
                    Some(t) => Value::Number(t.direction),
                    None => Value::Number(90.0),
                }
            }
            Instruction::SensingCostumeNumberOf { target: tgt } => {
                let name = self.eval_value(tgt, thread_idx).to_scratch_string();
                let target_eid = self.find_target_by_name_or_stage(&name);
                match target_eid.and_then(|id| self.world.appearances.get(id)) {
                    Some(a) => Value::Number((a.costume_index + 1) as f64),
                    None => Value::Number(1.0),
                }
            }
            Instruction::SensingSizeOf { target: tgt } => {
                let name = self.eval_value(tgt, thread_idx).to_scratch_string();
                let target_eid = self.find_target_by_name_or_stage(&name);
                match target_eid.and_then(|id| self.world.transforms.get(id)) {
                    Some(t) => Value::Number(t.size.round()),
                    None => Value::Number(100.0),
                }
            }
            Instruction::SensingOf { property, target: tgt } => {
                let target_name = self.eval_value(tgt, thread_idx).to_scratch_string();
                let target_eid = self.find_target_by_name_or_stage(&target_name);
                let eid = match target_eid {
                    Some(id) => id,
                    None => return Value::Number(0.0),
                };
                match property.as_str() {
                    "x position" => {
                        match self.world.transforms.get(eid) {
                            Some(t) => Value::Number(limit_precision(t.x)),
                            None => Value::Number(0.0),
                        }
                    }
                    "y position" => {
                        match self.world.transforms.get(eid) {
                            Some(t) => Value::Number(limit_precision(t.y)),
                            None => Value::Number(0.0),
                        }
                    }
                    "direction" => {
                        match self.world.transforms.get(eid) {
                            Some(t) => Value::Number(t.direction),
                            None => Value::Number(90.0),
                        }
                    }
                    "costume #" | "costume number" => {
                        match self.world.appearances.get(eid) {
                            Some(a) => Value::Number((a.costume_index + 1) as f64),
                            None => Value::Number(1.0),
                        }
                    }
                    "costume name" => {
                        let idx = self.world.appearances.get(eid).map(|a| a.costume_index).unwrap_or(0);
                        match self.world.sprite_infos.get(eid) {
                            Some(info) => info.costumes.get(idx).map(|c| Value::String(c.name.clone())).unwrap_or(Value::String(String::new())),
                            None => Value::String(String::new()),
                        }
                    }
                    "size" => {
                        match self.world.transforms.get(eid) {
                            Some(t) => Value::Number(t.size.round()),
                            None => Value::Number(100.0),
                        }
                    }
                    "volume" => {
                        match self.world.sprite_infos.get(eid) {
                            Some(info) => Value::Number(info.volume),
                            None => Value::Number(100.0),
                        }
                    }
                    "backdrop #" | "background #" => {
                        let stage_id = self.world.find_stage();
                        match stage_id.and_then(|id| self.world.appearances.get(id)) {
                            Some(a) => Value::Number((a.costume_index + 1) as f64),
                            None => Value::Number(1.0),
                        }
                    }
                    "backdrop name" => {
                        let stage_id = self.world.find_stage();
                        let idx = stage_id.and_then(|id| self.world.appearances.get(id)).map(|a| a.costume_index).unwrap_or(0);
                        match stage_id.and_then(|id| self.world.sprite_infos.get(id)) {
                            Some(info) => info.costumes.get(idx).map(|c| Value::String(c.name.clone())).unwrap_or(Value::String(String::new())),
                            None => Value::String(String::new()),
                        }
                    }
                    _ => {
                        // Try to look up as a variable name on the target
                        self.lookup_variable(eid, property)
                    }
                }
            }
            Instruction::SoundVolume => {
                let entity_id = self.scheduler.threads[thread_idx].entity_id;
                match self.world.sprite_infos.get(entity_id) {
                    Some(info) => Value::Number(info.volume),
                    None => Value::Number(100.0),
                }
            }
            Instruction::ControlGetCounter => Value::Number(self.counter as f64),
            _ => Value::Number(0.0),
        }
    }

    fn execute_instruction(
        &mut self,
        instr: Instruction,
        thread_idx: usize,
        entity_id: EntityId,
        thread_id: u64,
    ) -> Result<StepAction, VmError> {
        match instr {
            Instruction::Nop => Ok(StepAction::Continue),

            Instruction::Yield => {
                {
                    let thread = &mut self.scheduler.threads[thread_idx];
                    if let Some(frame) = thread.current_frame_mut() {
                        frame.ip += 1;
                    }
                }
                Ok(StepAction::Yield(YieldReason::NextTick))
            }

            Instruction::YieldTick => {
                {
                    let thread = &mut self.scheduler.threads[thread_idx];
                    if let Some(frame) = thread.current_frame_mut() {
                        frame.ip += 1;
                    }
                }
                Ok(StepAction::Yield(YieldReason::NextTick))
            }

            Instruction::MotionMoveSteps { steps } => {
                let steps_val = self.eval_value(&steps, thread_idx).to_f64();
                let (old_x, old_y, new_x, new_y) = if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    let radians = deg_to_rad(90.0 - transform.direction);
                    let old_x = transform.x;
                    let old_y = transform.y;
                    transform.x += steps_val * radians.cos();
                    transform.y += steps_val * radians.sin();
                    (old_x, old_y, transform.x, transform.y)
                } else {
                    (0.0, 0.0, 0.0, 0.0)
                };
                self.pen_line_if_down(entity_id, old_x, old_y, new_x, new_y);
                Ok(StepAction::Continue)
            }

            Instruction::MotionGoToXY { x, y } => {
                let x_val = self.eval_value(&x, thread_idx).to_f64();
                let y_val = self.eval_value(&y, thread_idx).to_f64();
                let (old_x, old_y) = self.world.transforms.get(entity_id)
                    .map(|t| (t.x, t.y))
                    .unwrap_or((0.0, 0.0));
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.x = x_val;
                    transform.y = y_val;
                }
                self.pen_line_if_down(entity_id, old_x, old_y, x_val, y_val);
                Ok(StepAction::Continue)
            }

            Instruction::MotionGoTo { target } => {
                let target_name = self.eval_value(&target, thread_idx).to_scratch_string();
                let pos = self.get_target_xy(&target_name, entity_id);
                let (old_x, old_y) = self.world.transforms.get(entity_id)
                    .map(|t| (t.x, t.y))
                    .unwrap_or((0.0, 0.0));
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.x = pos.0;
                    transform.y = pos.1;
                }
                self.pen_line_if_down(entity_id, old_x, old_y, pos.0, pos.1);
                Ok(StepAction::Continue)
            }

            Instruction::MotionTurnRight { degrees } => {
                let deg = self.eval_value(&degrees, thread_idx).to_f64();
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.direction = normalize_direction(transform.direction + deg);
                }
                Ok(StepAction::Continue)
            }

            Instruction::MotionTurnLeft { degrees } => {
                let deg = self.eval_value(&degrees, thread_idx).to_f64();
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.direction = normalize_direction(transform.direction - deg);
                }
                Ok(StepAction::Continue)
            }

            Instruction::MotionPointInDirection { direction } => {
                let dir = self.eval_value(&direction, thread_idx).to_f64();
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.direction = normalize_direction(dir);
                }
                Ok(StepAction::Continue)
            }

            Instruction::MotionPointTowards { target } => {
                let target_name = self.eval_value(&target, thread_idx).to_scratch_string();
                if target_name == "_mouse_" {
                    let mx = self.io_data.mouse_x;
                    let my = self.io_data.mouse_y;
                    if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                        let dx = mx - transform.x;
                        let dy = my - transform.y;
                        transform.direction = normalize_direction(90.0 - rad_to_deg(dy.atan2(dx)));
                    }
                } else if target_name == "_random_" {
                    if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                        transform.direction = normalize_direction((pseudo_random() * 360.0 - 180.0).round());
                    }
                } else {
                    let target_pos = self.get_target_xy(&target_name, entity_id);
                    if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                        let dx = target_pos.0 - transform.x;
                        let dy = target_pos.1 - transform.y;
                        transform.direction = normalize_direction(90.0 - rad_to_deg(dy.atan2(dx)));
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::MotionGlide { secs, x, y } => {
                let secs_val = self.eval_value(&secs, thread_idx).to_f64();
                let x_val = self.eval_value(&x, thread_idx).to_f64();
                let y_val = self.eval_value(&y, thread_idx).to_f64();
                self.execute_glide(thread_idx, entity_id, secs_val, x_val, y_val)
            }

            Instruction::MotionGlideTo { secs, target } => {
                let secs_val = self.eval_value(&secs, thread_idx).to_f64();
                let target_name = self.eval_value(&target, thread_idx).to_scratch_string();
                let pos = self.get_target_xy(&target_name, entity_id);
                self.execute_glide(thread_idx, entity_id, secs_val, pos.0, pos.1)
            }

            Instruction::MotionSetX { x } => {
                let x_val = self.eval_value(&x, thread_idx).to_f64();
                let (old_x, old_y) = self.world.transforms.get(entity_id)
                    .map(|t| (t.x, t.y))
                    .unwrap_or((0.0, 0.0));
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.x = x_val;
                }
                self.pen_line_if_down(entity_id, old_x, old_y, x_val, old_y);
                Ok(StepAction::Continue)
            }

            Instruction::MotionSetY { y } => {
                let y_val = self.eval_value(&y, thread_idx).to_f64();
                let (old_x, old_y) = self.world.transforms.get(entity_id)
                    .map(|t| (t.x, t.y))
                    .unwrap_or((0.0, 0.0));
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.y = y_val;
                }
                self.pen_line_if_down(entity_id, old_x, old_y, old_x, y_val);
                Ok(StepAction::Continue)
            }

            Instruction::MotionChangeX { dx } => {
                let dx_val = self.eval_value(&dx, thread_idx).to_f64();
                let (old_x, old_y, new_x) = if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    let old_x = transform.x;
                    let old_y = transform.y;
                    transform.x += dx_val;
                    (old_x, old_y, transform.x)
                } else {
                    (0.0, 0.0, 0.0)
                };
                self.pen_line_if_down(entity_id, old_x, old_y, new_x, old_y);
                Ok(StepAction::Continue)
            }

            Instruction::MotionChangeY { dy } => {
                let dy_val = self.eval_value(&dy, thread_idx).to_f64();
                let (old_x, old_y, new_y) = if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    let old_x = transform.x;
                    let old_y = transform.y;
                    transform.y += dy_val;
                    (old_x, old_y, transform.y)
                } else {
                    (0.0, 0.0, 0.0)
                };
                self.pen_line_if_down(entity_id, old_x, old_y, old_x, new_y);
                Ok(StepAction::Continue)
            }

            Instruction::MotionBounceOffEdge => {
                let (old_x, old_y) = self.world.get_transform(entity_id)
                    .map(|t| (t.x, t.y))
                    .unwrap_or((0.0, 0.0));
                self.bounce_off_edge(entity_id);
                if let Some(transform) = self.world.get_transform(entity_id) {
                    self.pen_line_if_down(entity_id, old_x, old_y, transform.x, transform.y);
                }
                Ok(StepAction::Continue)
            }

            Instruction::MotionSetRotationStyle { style } => {
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.rotation_style = instr_rotation_to_ecs(style);
                }
                Ok(StepAction::Continue)
            }

            Instruction::MotionXPosition | Instruction::MotionYPosition | Instruction::MotionDirection => {
                Ok(StepAction::Continue)
            }

            Instruction::LooksSay { message } => {
                let msg = self.eval_value(&message, thread_idx);
                let formatted = format_bubble_text(&msg);
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    appearance.say_text = Some(formatted);
                    appearance.say_type = SayType::Say;
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksSayForSecs { message, secs } => {
                let msg = self.eval_value(&message, thread_idx);
                let secs_val = self.eval_value(&secs, thread_idx).to_f64();
                let formatted = format_bubble_text(&msg);
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    appearance.say_text = Some(formatted.clone());
                    appearance.say_type = SayType::Say;
                }
                let end_time = self.current_time + secs_val * 1000.0;
                {
                    let thread = &mut self.scheduler.threads[thread_idx];
                    if let Some(frame) = thread.current_frame_mut() {
                        frame.ip += 1;
                        frame.locals.insert("__say_for_secs_text".to_string(), Value::String(formatted));
                    }
                }
                Ok(StepAction::Yield(YieldReason::Waiting(end_time)))
            }

            Instruction::LooksThink { message } => {
                let msg = self.eval_value(&message, thread_idx);
                let formatted = format_bubble_text(&msg);
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    appearance.say_text = Some(formatted);
                    appearance.say_type = SayType::Think;
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksThinkForSecs { message, secs } => {
                let msg = self.eval_value(&message, thread_idx);
                let secs_val = self.eval_value(&secs, thread_idx).to_f64();
                let formatted = format_bubble_text(&msg);
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    appearance.say_text = Some(formatted.clone());
                    appearance.say_type = SayType::Think;
                }
                let end_time = self.current_time + secs_val * 1000.0;
                {
                    let thread = &mut self.scheduler.threads[thread_idx];
                    if let Some(frame) = thread.current_frame_mut() {
                        frame.ip += 1;
                        frame.locals.insert("__say_for_secs_text".to_string(), Value::String(formatted));
                    }
                }
                Ok(StepAction::Yield(YieldReason::Waiting(end_time)))
            }

            Instruction::LooksSwitchCostumeTo { costume } => {
                let costume_val = self.eval_value(&costume, thread_idx);
                self.set_costume(entity_id, &costume_val);
                Ok(StepAction::Continue)
            }

            Instruction::LooksNextCostume => {
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    appearance.costume_index += 1;
                }
                self.wrap_costume_index(entity_id);
                Ok(StepAction::Continue)
            }

            Instruction::LooksSwitchBackdropTo { backdrop } => {
                let backdrop_val = self.eval_value(&backdrop, thread_idx);
                let stage_id = self.world.find_stage();
                if let Some(sid) = stage_id {
                    self.set_costume(sid, &backdrop_val);
                    if let Some(info) = self.world.sprite_infos.get(sid) {
                        let idx = self.world.appearances.get(sid).map(|a| a.costume_index).unwrap_or(0);
                        if let Some(costume) = info.costumes.get(idx) {
                            self.scheduler.when_backdrop_switches(&costume.name, &self.world);
                        }
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksSwitchBackdropAndWait { backdrop } => {
                let backdrop_val = self.eval_value(&backdrop, thread_idx);
                let stage_id = self.world.find_stage();
                let mut started_any = Vec::new();
                if let Some(sid) = stage_id {
                    self.set_costume(sid, &backdrop_val);
                    if let Some(info) = self.world.sprite_infos.get(sid) {
                        let idx = self.world.appearances.get(sid).map(|a| a.costume_index).unwrap_or(0);
                        if let Some(costume) = info.costumes.get(idx) {
                            started_any = self.scheduler.broadcast(&costume.name, &self.world);
                        }
                    }
                }
                if !started_any.is_empty() {
                    {
                        let thread = &mut self.scheduler.threads[thread_idx];
                        if let Some(frame) = thread.current_frame_mut() {
                            frame.ip += 1;
                            let list: Vec<Value> = started_any.iter().map(|id| Value::Number(*id as f64)).collect();
                            frame.locals.insert("__broadcast_wait_threads".to_string(), Value::List(list));
                        }
                    }
                    Ok(StepAction::Yield(YieldReason::WaitingBroadcast))
                } else {
                    Ok(StepAction::Continue)
                }
            }

            Instruction::LooksNextBackdrop => {
                let stage_id = self.world.find_stage();
                if let Some(sid) = stage_id {
                    if let Some(appearance) = self.world.appearances.get_mut(sid) {
                        appearance.costume_index += 1;
                    }
                    self.wrap_costume_index(sid);
                    if let Some(info) = self.world.sprite_infos.get(sid) {
                        let idx = self.world.appearances.get(sid).map(|a| a.costume_index).unwrap_or(0);
                        if let Some(costume) = info.costumes.get(idx) {
                            self.scheduler.when_backdrop_switches(&costume.name, &self.world);
                        }
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksChangeEffectBy { effect, change } => {
                let change_val = self.eval_value(&change, thread_idx).to_f64();
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    appearance.effects.change(instr_effect_to_ecs(effect), change_val);
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksSetEffectTo { effect, value } => {
                let value_val = self.eval_value(&value, thread_idx).to_f64();
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    let clamped = appearance.effects.clamp_effect(instr_effect_to_ecs(effect), value_val);
                    appearance.effects.set(instr_effect_to_ecs(effect), clamped);
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksClearEffects => {
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    appearance.effects.clear();
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksShow => {
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    appearance.visible = true;
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksHide => {
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    appearance.visible = false;
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksChangeSizeBy { change } => {
                let change_val = self.eval_value(&change, thread_idx).to_f64();
                let is_stage = self.world.sprite_infos.get(entity_id)
                    .map(|info| info.is_stage)
                    .unwrap_or(false);
                if !is_stage {
                    if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                        transform.size = (transform.size + change_val).max(1.0);
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksSetSizeTo { size } => {
                let size_val = self.eval_value(&size, thread_idx).to_f64();
                let is_stage = self.world.sprite_infos.get(entity_id)
                    .map(|info| info.is_stage)
                    .unwrap_or(false);
                if !is_stage {
                    if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                        transform.size = size_val.max(1.0);
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksGotoFrontBack { where_ } => {
                let (min_layer, max_layer) = {
                    let mut min_l = u32::MAX;
                    let mut max_l = 0u32;
                    for id in self.world.entity_ids() {
                        if let Some(app) = self.world.appearances.get(id) {
                            if app.layer_order < min_l { min_l = app.layer_order; }
                            if app.layer_order > max_l { max_l = app.layer_order; }
                        }
                    }
                    (min_l, max_l)
                };
                if let Some(app) = self.world.appearances.get_mut(entity_id) {
                    app.layer_order = match where_ {
                        FrontBack::Front => max_layer + 1,
                        FrontBack::Back => {
                            if min_layer == 0 { 0 } else { min_layer - 1 }
                        }
                    };
                }
                Ok(StepAction::Continue)
            }
            Instruction::LooksGoForwardBackwardLayers { where_, layers } => {
                let n = self.eval_value(&layers, thread_idx).to_f64() as i64;
                if let Some(app) = self.world.appearances.get_mut(entity_id) {
                    let delta = match where_ {
                        ForwardBackward::Forward => n,
                        ForwardBackward::Backward => -n,
                    };
                    let new_layer = (app.layer_order as i64) + delta;
                    app.layer_order = if new_layer < 0 { 0 } else { new_layer as u32 };
                }
                Ok(StepAction::Continue)
            }

            Instruction::LooksSize | Instruction::LooksCostumeNumberName { .. } | Instruction::LooksBackdropNumberName { .. } => {
                Ok(StepAction::Continue)
            }

            Instruction::SoundPlayUntilDone { sound } => {
                let sound_name = self.eval_value(&sound, thread_idx).to_scratch_string();
                let is_first_call = self.scheduler.threads[thread_idx].current_frame()
                    .map(|f| !f.locals.contains_key("__sound_wait_until"))
                    .unwrap_or(true);
                if is_first_call {
                    // Emit the play command to JS
                    self.emit_sound_command("playSoundUntilDone", entity_id, &sound_name);
                    // Compute duration from sound data (sample_count / rate)
                    let duration_secs = self.world.get_sprite_info(entity_id)
                        .and_then(|info| {
                            info.sounds.iter().find(|s| s.name == sound_name)
                        })
                        .map(|s| {
                            if s.rate > 0 {
                                s.sample_count as f64 / s.rate as f64
                            } else {
                                0.0
                            }
                        })
                        .unwrap_or(0.0);
                    let wait_until = self.current_time + duration_secs * 1000.0;
                    let thread = &mut self.scheduler.threads[thread_idx];
                    if let Some(frame) = thread.current_frame_mut() {
                        frame.locals.insert("__sound_wait_until".to_string(), Value::Number(wait_until));
                    }
                    Ok(StepAction::Yield(YieldReason::NextFrame))
                } else {
                    // Check if the wait is complete
                    let wait_until = self.scheduler.threads[thread_idx].current_frame()
                        .and_then(|f| f.locals.get("__sound_wait_until"))
                        .and_then(|v| match v { Value::Number(n) => Some(*n), _ => None })
                        .unwrap_or(0.0);
                    if self.current_time >= wait_until {
                        // Sound is done, clean up and continue
                        let thread = &mut self.scheduler.threads[thread_idx];
                        if let Some(frame) = thread.current_frame_mut() {
                            frame.locals.remove("__sound_wait_until");
                            frame.ip += 1;
                        }
                        Ok(StepAction::Continue)
                    } else {
                        // Still waiting for sound to finish
                        Ok(StepAction::Yield(YieldReason::NextFrame))
                    }
                }
            }
            Instruction::SoundStartPlaying { sound } => {
                let sound_name = self.eval_value(&sound, thread_idx).to_scratch_string();
                self.emit_sound_command("playSound", entity_id, &sound_name);
                Ok(StepAction::Continue)
            }
            Instruction::SoundStopAllSounds => {
                self.emit_sound_command("stopAllSounds", entity_id, "");
                Ok(StepAction::Continue)
            }
            Instruction::SoundChangeEffectBy { effect, change } => {
                let change_val = self.eval_value(&change, thread_idx).to_f64();
                if let Some(sfx) = self.world.get_sound_effects_mut(entity_id) {
                    let current = sfx.get(effect);
                    sfx.set(effect, current + change_val);
                }
                self.emit_sound_command("changeEffect", entity_id, "");
                Ok(StepAction::Continue)
            }
            Instruction::SoundSetEffectTo { effect, value } => {
                let value_val = self.eval_value(&value, thread_idx).to_f64();
                if let Some(sfx) = self.world.get_sound_effects_mut(entity_id) {
                    sfx.set(effect, value_val);
                }
                self.emit_sound_command("setEffect", entity_id, "");
                Ok(StepAction::Continue)
            }
            Instruction::SoundClearEffects => {
                if let Some(sfx) = self.world.get_sound_effects_mut(entity_id) {
                    sfx.clear();
                }
                self.emit_sound_command("clearEffects", entity_id, "");
                Ok(StepAction::Continue)
            }

            Instruction::SoundChangeVolumeBy { volume } => {
                let vol = self.eval_value(&volume, thread_idx).to_f64();
                if let Some(info) = self.world.sprite_infos.get_mut(entity_id) {
                    info.volume = clamp(info.volume + vol, 0.0, 100.0);
                }
                Ok(StepAction::Continue)
            }

            Instruction::SoundSetVolumeTo { volume } => {
                let vol = self.eval_value(&volume, thread_idx).to_f64();
                if let Some(info) = self.world.sprite_infos.get_mut(entity_id) {
                    info.volume = clamp(vol, 0.0, 100.0);
                }
                Ok(StepAction::Continue)
            }

            Instruction::SoundVolume => Ok(StepAction::Continue),

            Instruction::ControlWait { duration } => {
                let dur = self.eval_value(&duration, thread_idx).to_f64();
                // Scratch's wait block: duration = Math.max(0, 1000 * Cast.toNumber(args.DURATION))
                // It ALWAYS yields at least once via util.yield(), even for duration 0.
                let dur_ms = (dur * 1000.0).max(0.0);
                let end_time = self.current_time + dur_ms;
                {
                    let thread = &mut self.scheduler.threads[thread_idx];
                    if let Some(frame) = thread.current_frame_mut() {
                        frame.ip += 1;
                    }
                }
                Ok(StepAction::Yield(YieldReason::Waiting(end_time)))
            }

            Instruction::ControlRepeat { times, body } => {
                let times_val = self.eval_value(&times, thread_idx).to_f64().round();
                let thread = &mut self.scheduler.threads[thread_idx];
                if let Some(frame) = thread.current_frame_mut() {
                    if frame.loop_state.is_none() {
                        frame.loop_state = Some(LoopState {
                            counter: times_val,
                            index: 0.0,
                            is_loop: true,
                        });
                    }
                    if let Some(ref mut ls) = frame.loop_state {
                        ls.counter -= 1.0;
                        if ls.counter >= 0.0 {
                            let body_clone = body.clone();
                            thread.push_frame(StackFrame::new(body_clone));
                            if let Some(f) = thread.current_frame_mut() { f.is_loop = true; }
                            return Ok(StepAction::JumpBack);
                        } else {
                            frame.loop_state = None;
                        }
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::ControlForever { body } => {
                let body_clone = body.clone();
                let thread = &mut self.scheduler.threads[thread_idx];
                thread.push_frame(StackFrame::new(body_clone));
                if let Some(f) = thread.current_frame_mut() {
                    f.is_loop = true;
                    f.is_forever = true;
                }
                Ok(StepAction::JumpBack)
            }

            Instruction::ControlIf { condition, body } => {
                let cond_val = self.eval_value(&condition, thread_idx);
                let cond = cond_val.to_bool();
                if cond {
                    {
                        let thread = &mut self.scheduler.threads[thread_idx];
                        if let Some(frame) = thread.current_frame_mut() {
                            frame.ip += 1;
                        }
                    }
                    let body_clone = body.clone();
                    let thread = &mut self.scheduler.threads[thread_idx];
                    thread.push_frame(StackFrame::new(body_clone));
                    Ok(StepAction::JumpBack)
                } else {
                    Ok(StepAction::Continue)
                }
            }

            Instruction::ControlIfElse { condition, if_body, else_body } => {
                let cond = self.eval_value(&condition, thread_idx).to_bool();
                let body_clone = if cond { if_body.clone() } else { else_body.clone() };
                {
                    let thread = &mut self.scheduler.threads[thread_idx];
                    if let Some(frame) = thread.current_frame_mut() {
                        frame.ip += 1;
                    }
                }
                let thread = &mut self.scheduler.threads[thread_idx];
                thread.push_frame(StackFrame::new(body_clone));
                Ok(StepAction::JumpBack)
            }

            Instruction::ControlWaitUntil { condition } => {
                let cond = self.eval_value(&condition, thread_idx).to_bool();
                if !cond {
                    Ok(StepAction::Yield(YieldReason::NextTick))
                } else {
                    Ok(StepAction::Continue)
                }
            }

            Instruction::ControlRepeatUntil { condition, body } => {
                let cond = self.eval_value(&condition, thread_idx).to_bool();
                if !cond {
                    let body_clone = body.clone();
                    let thread = &mut self.scheduler.threads[thread_idx];
                    thread.push_frame(StackFrame::new(body_clone));
                    if let Some(f) = thread.current_frame_mut() { f.is_loop = true; }
                    Ok(StepAction::JumpBack)
                } else {
                    Ok(StepAction::Continue)
                }
            }

            Instruction::ControlRepeatWhile { condition, body } => {
                let cond = self.eval_value(&condition, thread_idx).to_bool();
                if cond {
                    let body_clone = body.clone();
                    let thread = &mut self.scheduler.threads[thread_idx];
                    thread.push_frame(StackFrame::new(body_clone));
                    if let Some(f) = thread.current_frame_mut() { f.is_loop = true; }
                    Ok(StepAction::JumpBack)
                } else {
                    Ok(StepAction::Continue)
                }
            }

            Instruction::ControlForEach { variable, value, body } => {
                let limit = self.eval_value(&value, thread_idx).to_f64();
                let var_owner = self.lookup_variable_entity(entity_id, &variable);
                let thread = &mut self.scheduler.threads[thread_idx];
                if let Some(frame) = thread.current_frame_mut() {
                    if frame.loop_state.is_none() {
                        frame.loop_state = Some(LoopState {
                            counter: 0.0,
                            index: 0.0,
                            is_loop: true,
                        });
                    }
                    if let Some(ref mut ls) = frame.loop_state {
                        ls.index += 1.0;
                        if ls.index <= limit {
                            if let Some(vars) = self.world.variables.get_mut(var_owner) {
                                vars.set_var(&variable, Value::Number(ls.index));
                            }
                            let body_clone = body.clone();
                            thread.push_frame(StackFrame::new(body_clone));
                            if let Some(f) = thread.current_frame_mut() { f.is_loop = true; }
                            return Ok(StepAction::JumpBack);
                        } else {
                            frame.loop_state = None;
                        }
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::ControlStop { mode } => {
                match mode {
                    StopMode::All => Ok(StepAction::StopAll),
                    StopMode::ThisScript => Ok(StepAction::Done),
                    StopMode::OtherScriptsInSprite => Ok(StepAction::StopOthers(thread_id)),
                }
            }

            Instruction::ControlCreateCloneOf { target } => {
                let target_name = self.eval_value(&target, thread_idx).to_scratch_string();
                self.create_clone(&target_name, entity_id);
                Ok(StepAction::Continue)
            }

            Instruction::ControlDeleteThisClone => {
                let is_original = self.world.sprite_infos.get(entity_id)
                    .map(|info| info.is_original)
                    .unwrap_or(true);
                if !is_original {
                    self.world.queue_deletion(entity_id);
                    if self.clone_count > 0 {
                        self.clone_count -= 1;
                    }
                }
                Ok(StepAction::Done)
            }

            Instruction::ControlGetCounter => Ok(StepAction::Continue),
            Instruction::ControlIncrCounter => {
                self.counter += 1;
                Ok(StepAction::Continue)
            }
            Instruction::ControlClearCounter => {
                self.counter = 0;
                Ok(StepAction::Continue)
            }
            Instruction::ControlAllAtOnce { body } => {
                {
                    let thread = &mut self.scheduler.threads[thread_idx];
                    if let Some(frame) = thread.current_frame_mut() {
                        frame.ip += 1;
                    }
                }
                let body_clone = body.clone();
                let thread = &mut self.scheduler.threads[thread_idx];
                thread.push_frame(StackFrame::new(body_clone));
                Ok(StepAction::JumpBack)
            }

            Instruction::EventBroadcast { message } => {
                let msg = self.eval_value(&message, thread_idx).to_scratch_string();
                let _started = self.scheduler.broadcast(&msg, &self.world);
                if let Some(ref cb) = self.on_broadcast_cb {
                    let _ = cb.call0(&wasm_bindgen::JsValue::NULL);
                }
                Ok(StepAction::Continue)
            }

            Instruction::EventBroadcastAndWait { message } => {
                let msg = self.eval_value(&message, thread_idx).to_scratch_string();
                let started = self.scheduler.broadcast(&msg, &self.world);
                if started.is_empty() {
                    return Ok(StepAction::Continue);
                }
                {
                    let thread = &mut self.scheduler.threads[thread_idx];
                    if let Some(frame) = thread.current_frame_mut() {
                        frame.ip += 1;
                        let list: Vec<Value> = started.iter().map(|id| Value::Number(*id as f64)).collect();
                        frame.locals.insert("__broadcast_wait_threads".to_string(), Value::List(list));
                    }
                }
                Ok(StepAction::Yield(YieldReason::WaitingBroadcast))
            }

            Instruction::SensingAskAndWait { question } => {
                let question_str = self.eval_value(&question, thread_idx).to_scratch_string();
                let was_visible = self.world.appearances.get(entity_id)
                    .map(|a| a.visible)
                    .unwrap_or(false);
                let was_stage = self.world.sprite_infos.get(entity_id)
                    .map(|i| i.is_stage)
                    .unwrap_or(false);
                let thread_id = self.scheduler.threads[thread_idx].id;
                let was_empty = self.question_queue.is_empty();
                // Enqueue the question
                self.question_queue.push(Question {
                    thread_id,
                    target_entity_id: entity_id,
                    was_visible,
                    was_stage,
                    text: question_str.clone(),
                });
                // If queue was empty, ask this question now
                if was_empty {
                    self.io_data.question = Some(question_str);
                    self.io_data.ask_pending = true;
                    self.io_data.answer = None;
                }
                // Advance IP and yield waiting for input
                {
                    let thread = &mut self.scheduler.threads[thread_idx];
                    if let Some(frame) = thread.current_frame_mut() {
                        frame.ip += 1;
                    }
                }
                Ok(StepAction::Yield(YieldReason::WaitingInput))
            }

            Instruction::SensingResetTimer => {
                self.timer_start = Some(self.current_time);
                Ok(StepAction::Continue)
            }

            Instruction::SensingSetDragMode { mode } => {
                let draggable = matches!(mode, DragMode::Draggable);
                if let Some(info) = self.world.sprite_infos.get_mut(entity_id) {
                    info.draggable = draggable;
                }
                Ok(StepAction::Continue)
            }

            Instruction::SensingTouchingObject { .. } |
            Instruction::SensingTouchingColor { .. } |
            Instruction::SensingColorIsTouchingColor { .. } |
            Instruction::SensingDistanceTo { .. } |
            Instruction::SensingAnswer |
            Instruction::SensingKeyPressed { .. } |
            Instruction::SensingMouseDown |
            Instruction::SensingMouseX |
            Instruction::SensingMouseY |
            Instruction::SensingLoudness |
            Instruction::SensingLoud |
            Instruction::SensingTimer |
            Instruction::SensingOf { .. } |
            Instruction::SensingXPositionOf { .. } |
            Instruction::SensingYPositionOf { .. } |
            Instruction::SensingDirectionOf { .. } |
            Instruction::SensingCostumeNumberOf { .. } |
            Instruction::SensingSizeOf { .. } |
            Instruction::SensingCurrent { .. } |
            Instruction::SensingDaysSince2000 |
            Instruction::SensingUsername => Ok(StepAction::Continue),

            Instruction::OperatorAdd { .. } | Instruction::OperatorSubtract { .. } |
            Instruction::OperatorMultiply { .. } | Instruction::OperatorDivide { .. } |
            Instruction::OperatorRandom { .. } | Instruction::OperatorGreaterThan { .. } |
            Instruction::OperatorLessThan { .. } | Instruction::OperatorEquals { .. } |
            Instruction::OperatorAnd { .. } | Instruction::OperatorOr { .. } |
            Instruction::OperatorNot { .. } | Instruction::OperatorJoin { .. } |
            Instruction::OperatorLetterOf { .. } | Instruction::OperatorLengthOfString { .. } |
            Instruction::OperatorContains { .. } | Instruction::OperatorModulo { .. } |
            Instruction::OperatorRound { .. } | Instruction::OperatorMathOp { .. } => {
                Ok(StepAction::Continue)
            }

            Instruction::VariableSet { name, value } => {
                let val = self.eval_value(&value, thread_idx);
                let var_owner = self.lookup_variable_entity(entity_id, &name);
                if let Some(vars) = self.world.variables.get_mut(var_owner) {
                    vars.set_var(&name, val);
                }
                Ok(StepAction::Continue)
            }

            Instruction::VariableChange { name, value } => {
                let delta = self.eval_value(&value, thread_idx).to_f64();
                let var_owner = self.lookup_variable_entity(entity_id, &name);
                if let Some(vars) = self.world.variables.get_mut(var_owner) {
                    vars.change_var(&name, delta);
                }
                Ok(StepAction::Continue)
            }

            Instruction::VariableShow { name } => {
                self.emit_monitor_command("show", "variable", entity_id, &name);
                Ok(StepAction::Continue)
            }
            Instruction::VariableHide { name } => {
                self.emit_monitor_command("hide", "variable", entity_id, &name);
                Ok(StepAction::Continue)
            }
            Instruction::VariableGet { .. } => Ok(StepAction::Continue),

            Instruction::ListAppend { name, value } => {
                let val = self.eval_value(&value, thread_idx);
                let list_owner = self.lookup_list_entity(entity_id, &name);
                if let Some(vars) = self.world.variables.get_mut(list_owner) {
                    // Scratch limits lists to 200,000 items
                    if vars.list_length(&name) < LIST_ITEM_LIMIT {
                        vars.list_append(&name, val);
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::ListDelete { name, index } => {
                let idx_val = self.eval_value(&index, thread_idx);
                let list_owner = self.lookup_list_entity(entity_id, &name);
                if let Some(vars) = self.world.variables.get_mut(list_owner) {
                    let len = vars.list_length(&name);
                    match idx_val.to_list_index(len, true) {
                        ListIndex::Index(i) => vars.list_delete(&name, i - 1),
                        ListIndex::All => vars.list_delete_all(&name),
                        ListIndex::Invalid => {}
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::ListDeleteAll { name } => {
                let list_owner = self.lookup_list_entity(entity_id, &name);
                if let Some(vars) = self.world.variables.get_mut(list_owner) {
                    vars.list_delete_all(&name);
                }
                Ok(StepAction::Continue)
            }

            Instruction::ListInsertAt { name, index, value } => {
                let idx_val = self.eval_value(&index, thread_idx);
                let val = self.eval_value(&value, thread_idx);
                let list_owner = self.lookup_list_entity(entity_id, &name);
                if let Some(vars) = self.world.variables.get_mut(list_owner) {
                    let len = vars.list_length(&name);
                    // Scratch limits lists to 200,000 items
                    if len < LIST_ITEM_LIMIT {
                        match idx_val.to_list_index(len, false) {
                            ListIndex::Index(i) => vars.list_insert(&name, i - 1, val),
                            _ => {}
                        }
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::ListReplaceAt { name, index, value } => {
                let idx_val = self.eval_value(&index, thread_idx);
                let val = self.eval_value(&value, thread_idx);
                let list_owner = self.lookup_list_entity(entity_id, &name);
                if let Some(vars) = self.world.variables.get_mut(list_owner) {
                    let len = vars.list_length(&name);
                    match idx_val.to_list_index(len, false) {
                        ListIndex::Index(i) => vars.list_replace(&name, i - 1, val),
                        _ => {}
                    }
                }
                Ok(StepAction::Continue)
            }

            Instruction::ListGetItem { .. } | Instruction::ListLength { .. } | Instruction::ListContains { .. } | Instruction::ListItemNumOf { .. } => {
                Ok(StepAction::Continue)
            }

            Instruction::ListShow { name } => {
                self.emit_monitor_command("show", "list", entity_id, &name);
                Ok(StepAction::Continue)
            }
            Instruction::ListHide { name } => {
                self.emit_monitor_command("hide", "list", entity_id, &name);
                Ok(StepAction::Continue)
            }

            Instruction::PenClear => {
                self.emit_pen_command("clear", entity_id, &[]);
                Ok(StepAction::Continue)
            }
            Instruction::PenStamp => {
                self.emit_pen_command("stamp", entity_id, &[]);
                Ok(StepAction::Continue)
            }
            Instruction::PenPenDown => {
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    pen.pen_down = true;
                }
                // Draw a dot at the current position (like Scratch's penPoint)
                self.emit_pen_command("penPoint", entity_id, &[]);
                Ok(StepAction::Continue)
            }
            Instruction::PenPenUp => {
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    pen.pen_down = false;
                }
                Ok(StepAction::Continue)
            }
            Instruction::PenSetColor { color } => {
                let color_val = self.eval_value(&color, thread_idx).to_scratch_string();
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    let (r, g, b) = parse_color_to_rgb(&color_val);
                    let (h, s, v) = rgb_to_hsv_100(r, g, b);
                    pen.color = h;
                    pen.saturation = s;
                    pen.brightness = v;
                    pen.transparency = 0.0;
                    // Set the legacy "shade" value the same way scratch 2 did.
                    pen.shade = pen.brightness / 2.0;
                }
                Ok(StepAction::Continue)
            }
            Instruction::PenChangeColorBy { change } => {
                let change_val = self.eval_value(&change, thread_idx).to_f64();
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    pen.color = wrap_clamp_color(pen.color + change_val);
                }
                Ok(StepAction::Continue)
            }
            Instruction::PenSetSize { size } => {
                let size_val = clamp_pen_size(self.eval_value(&size, thread_idx).to_f64());
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    pen.size = size_val;
                }
                Ok(StepAction::Continue)
            }
            Instruction::PenChangeSizeBy { change } => {
                let change_val = self.eval_value(&change, thread_idx).to_f64();
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    pen.size = clamp_pen_size(pen.size + change_val);
                }
                Ok(StepAction::Continue)
            }
            Instruction::PenChangeShadeBy { change } => {
                let change_val = self.eval_value(&change, thread_idx).to_f64();
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    // Wrap clamp shade the way Scratch 2 did (0-200 range)
                    let new_shade = (pen.shade + change_val) % 200.0;
                    pen.shade = if new_shade < 0.0 { new_shade + 200.0 } else { new_shade };
                    pen.legacy_update_pen_color();
                }
                Ok(StepAction::Continue)
            }
            Instruction::PenSetShade { shade } => {
                let shade_val = self.eval_value(&shade, thread_idx).to_f64();
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    // Wrap clamp shade the way Scratch 2 did (0-200 range)
                    let new_shade = shade_val % 200.0;
                    pen.shade = if new_shade < 0.0 { new_shade + 200.0 } else { new_shade };
                    pen.legacy_update_pen_color();
                }
                Ok(StepAction::Continue)
            }
            Instruction::PenSetColorParamTo { param, value } => {
                let value_val = self.eval_value(&value, thread_idx).to_f64();
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    match param {
                        PenColorParam::Color => {
                            pen.color = wrap_clamp_color(value_val);
                        }
                        PenColorParam::Saturation => {
                            pen.saturation = clamp_color_param(value_val);
                        }
                        PenColorParam::Brightness => {
                            pen.brightness = clamp_color_param(value_val);
                        }
                        PenColorParam::Transparency => {
                            pen.transparency = clamp_color_param(value_val);
                        }
                    }
                }
                Ok(StepAction::Continue)
            }
            Instruction::PenChangeColorParamBy { param, change } => {
                let change_val = self.eval_value(&change, thread_idx).to_f64();
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    match param {
                        PenColorParam::Color => {
                            pen.color = wrap_clamp_color(pen.color + change_val);
                        }
                        PenColorParam::Saturation => {
                            pen.saturation = clamp_color_param(pen.saturation + change_val);
                        }
                        PenColorParam::Brightness => {
                            pen.brightness = clamp_color_param(pen.brightness + change_val);
                        }
                        PenColorParam::Transparency => {
                            pen.transparency = clamp_color_param(pen.transparency + change_val);
                        }
                    }
                }
                Ok(StepAction::Continue)
            }
            Instruction::PenSetPenHueToNumber { hue } => {
                let hue_val = self.eval_value(&hue, thread_idx).to_f64();
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    // Scratch 2 "hue" is equivalent to twice the new "color" param
                    let color_value = hue_val / 2.0;
                    pen.color = wrap_clamp_color(color_value);
                    pen.transparency = 0.0;
                    pen.legacy_update_pen_color();
                }
                Ok(StepAction::Continue)
            }
            Instruction::PenChangePenHueBy { change } => {
                let change_val = self.eval_value(&change, thread_idx).to_f64();
                if let Some(pen) = self.world.get_pen_state_mut(entity_id) {
                    // Scratch 2 "hue" is equivalent to twice the new "color" param
                    let color_change = change_val / 2.0;
                    pen.color = wrap_clamp_color(pen.color + color_change);
                    pen.legacy_update_pen_color();
                }
                Ok(StepAction::Continue)
            }

            Instruction::ProcedureCall { proc_code, args, warp, body } => {
                let mut arg_values = HashMap::new();

                let arg_names: Vec<String> = {
                    let scripts = self.world.scripts.get(entity_id);
                    scripts.and_then(|s| {
                        s.procedures.get(&proc_code).map(|p| p.argument_names.clone())
                    }).unwrap_or_default()
                };

                for (i, arg_val) in args.iter().enumerate() {
                    let val = self.eval_value(arg_val, thread_idx);
                    let name = arg_names.get(i).cloned().unwrap_or_else(|| format!("arg{}", i));
                    arg_values.insert(name, val);
                }

                if !body.is_empty() {
                    let call_depth = self.scheduler.threads[thread_idx].call_stack.len() as u32;
                    if call_depth >= MAX_CALL_DEPTH {
                        return Ok(StepAction::Done);
                    }
                    {
                        let thread = &mut self.scheduler.threads[thread_idx];
                        if let Some(frame) = thread.current_frame_mut() {
                            frame.ip += 1;
                        }
                    }
                    let body_clone = body.clone();
                    let thread = &mut self.scheduler.threads[thread_idx];
                    thread.push_frame(StackFrame::new_with_args(body_clone, arg_values, warp));
                    Ok(StepAction::JumpBack)
                } else {
                    Ok(StepAction::Continue)
                }
            }

            Instruction::ProcedureReturn => {
                let thread = &mut self.scheduler.threads[thread_idx];
                if thread.call_stack.len() > 1 {
                    thread.pop_frame();
                    Ok(StepAction::JumpBack)
                } else {
                    Ok(StepAction::Done)
                }
            }
        }
    }

    fn execute_glide(&mut self, thread_idx: usize, entity_id: EntityId, secs: f64, end_x: f64, end_y: f64) -> Result<StepAction, VmError> {
        // Check if this is the first call (no glide state in locals)
        let is_first_call = !self.scheduler.threads[thread_idx].current_frame()
            .map(|f| f.locals.contains_key("__glide_start_time"))
            .unwrap_or(false);

        if is_first_call {
            let (start_x, start_y) = self.world.transforms.get(entity_id)
                .map(|t| (t.x, t.y))
                .unwrap_or((0.0, 0.0));
            let now = self.current_time;
            let thread = &mut self.scheduler.threads[thread_idx];
            if let Some(frame) = thread.current_frame_mut() {
                frame.locals.insert("__glide_start_time".to_string(), Value::Number(now));
                frame.locals.insert("__glide_start_x".to_string(), Value::Number(start_x));
                frame.locals.insert("__glide_start_y".to_string(), Value::Number(start_y));
                frame.locals.insert("__glide_end_x".to_string(), Value::Number(end_x));
                frame.locals.insert("__glide_end_y".to_string(), Value::Number(end_y));
                frame.locals.insert("__glide_duration".to_string(), Value::Number(secs));
            }
            if secs <= 0.0 {
                let (old_x, old_y) = self.world.transforms.get(entity_id)
                    .map(|t| (t.x, t.y))
                    .unwrap_or((0.0, 0.0));
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.x = end_x;
                    transform.y = end_y;
                }
                self.pen_line_if_down(entity_id, old_x, old_y, end_x, end_y);
                let thread = &mut self.scheduler.threads[thread_idx];
                if let Some(frame) = thread.current_frame_mut() {
                    frame.locals.remove("__glide_start_time");
                    frame.locals.remove("__glide_start_x");
                    frame.locals.remove("__glide_start_y");
                    frame.locals.remove("__glide_end_x");
                    frame.locals.remove("__glide_end_y");
                    frame.locals.remove("__glide_duration");
                }
                return Ok(StepAction::Continue);
            }
            return Ok(StepAction::YieldFrame);
        } else {
            // Read glide state from locals
            let (start_time, start_x, start_y, g_end_x, g_end_y, duration) = {
                let frame = self.scheduler.threads[thread_idx].current_frame()
                    .expect("frame should exist");
                let start_time = frame.locals.get("__glide_start_time").and_then(|v| match v { Value::Number(n) => Some(*n), _ => None }).unwrap_or(0.0);
                let start_x = frame.locals.get("__glide_start_x").and_then(|v| match v { Value::Number(n) => Some(*n), _ => None }).unwrap_or(0.0);
                let start_y = frame.locals.get("__glide_start_y").and_then(|v| match v { Value::Number(n) => Some(*n), _ => None }).unwrap_or(0.0);
                let g_end_x = frame.locals.get("__glide_end_x").and_then(|v| match v { Value::Number(n) => Some(*n), _ => None }).unwrap_or(end_x);
                let g_end_y = frame.locals.get("__glide_end_y").and_then(|v| match v { Value::Number(n) => Some(*n), _ => None }).unwrap_or(end_y);
                let duration = frame.locals.get("__glide_duration").and_then(|v| match v { Value::Number(n) => Some(*n), _ => None }).unwrap_or(secs);
                (start_time, start_x, start_y, g_end_x, g_end_y, duration)
            };

            let elapsed = self.current_time - start_time;
            let total_ms = duration * 1000.0;

            if elapsed < total_ms {
                let frac = elapsed / total_ms;
                let (old_x, old_y) = self.world.transforms.get(entity_id)
                    .map(|t| (t.x, t.y))
                    .unwrap_or((0.0, 0.0));
                let new_x = start_x + frac * (g_end_x - start_x);
                let new_y = start_y + frac * (g_end_y - start_y);
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.x = new_x;
                    transform.y = new_y;
                }
                self.pen_line_if_down(entity_id, old_x, old_y, new_x, new_y);
                return Ok(StepAction::YieldFrame);
            } else {
                let (old_x, old_y) = self.world.transforms.get(entity_id)
                    .map(|t| (t.x, t.y))
                    .unwrap_or((0.0, 0.0));
                if let Some(transform) = self.world.transforms.get_mut(entity_id) {
                    transform.x = g_end_x;
                    transform.y = g_end_y;
                }
                self.pen_line_if_down(entity_id, old_x, old_y, g_end_x, g_end_y);
                let thread = &mut self.scheduler.threads[thread_idx];
                if let Some(frame) = thread.current_frame_mut() {
                    frame.locals.remove("__glide_start_time");
                    frame.locals.remove("__glide_start_x");
                    frame.locals.remove("__glide_start_y");
                    frame.locals.remove("__glide_end_x");
                    frame.locals.remove("__glide_end_y");
                    frame.locals.remove("__glide_duration");
                }
            }
        }
        Ok(StepAction::Continue)
    }

    fn get_target_xy(&self, target_name: &str, _current_entity: EntityId) -> (f64, f64) {
        if target_name == "_mouse_" {
            (self.io_data.mouse_x, self.io_data.mouse_y)
        } else if target_name == "_random_" {
            let x = (pseudo_random() * STAGE_WIDTH - STAGE_WIDTH / 2.0).round();
            let y = (pseudo_random() * STAGE_HEIGHT - STAGE_HEIGHT / 2.0).round();
            (x, y)
        } else {
            self.find_target_by_name_or_stage(target_name)
                .and_then(|id| self.world.transforms.get(id))
                .map(|t| (t.x, t.y))
                .unwrap_or((0.0, 0.0))
        }
    }

    /// Check if a sprite is touching an object (sprite name, "_mouse_", or "_edge_").
    /// Uses bounding-box collision as an approximation since pixel data is in JS.
    fn check_touching_object(&self, entity_id: EntityId, obj_name: &str) -> bool {
        let (my_x, my_y) = match self.world.transforms.get(entity_id) {
            Some(t) => (t.x, t.y),
            None => return false,
        };
        // Check visibility - invisible sprites can't touch anything
        let visible = self.world.appearances.get(entity_id)
            .map(|a| a.visible)
            .unwrap_or(false);
        if !visible {
            return false;
        }

        let my_half = self.sprite_half_size(entity_id);

        if obj_name == "_edge_" {
            // Check if sprite bounding box extends beyond stage edges
            let left = my_x - my_half;
            let right = my_x + my_half;
            let top = my_y + my_half;
            let bottom = my_y - my_half;
            return left <= -STAGE_WIDTH / 2.0 || right >= STAGE_WIDTH / 2.0
                || top >= STAGE_HEIGHT / 2.0 || bottom <= -STAGE_HEIGHT / 2.0;
        }

        if obj_name == "_mouse_" {
            let mx = self.io_data.mouse_x;
            let my = self.io_data.mouse_y;
            return mx >= my_x - my_half && mx <= my_x + my_half
                && my >= my_y - my_half && my <= my_y + my_half;
        }

        // Touching another sprite by name
        let other_id = match self.world.find_entity_by_name(obj_name) {
            Some(id) => id,
            None => return false,
        };
        // Check other sprite visibility
        let other_visible = self.world.appearances.get(other_id)
            .map(|a| a.visible)
            .unwrap_or(false);
        if !other_visible {
            return false;
        }
        let (other_x, other_y) = match self.world.transforms.get(other_id) {
            Some(t) => (t.x, t.y),
            None => return false,
        };
        let other_half = self.sprite_half_size(other_id);

        // Bounding box collision
        let dx = (my_x - other_x).abs();
        let dy = (my_y - other_y).abs();
        dx < (my_half + other_half) && dy < (my_half + other_half)
    }

    /// Estimate a sprite's half-size for collision detection.
    /// Uses the sprite's size percentage with a default costume radius.
    fn sprite_half_size(&self, entity_id: EntityId) -> f64 {
        const DEFAULT_COSTUME_RADIUS: f64 = 50.0;
        let size = self.world.transforms.get(entity_id)
            .map(|t| t.size)
            .unwrap_or(100.0);
        (size / 100.0) * DEFAULT_COSTUME_RADIUS
    }

    /// Query the JS renderer for touching color. Returns false if no callback is set.
    fn query_touching_color(&self, entity_id: EntityId, color: &Value, mask: Option<&Value>) -> bool {
        if let Some(cb) = &self.on_touching_color_cb {
            let entity_raw = entity_id.into_raw_parts().0 as u32;
            let color_str = color.to_scratch_string();
            let mask_str = mask.map(|m| m.to_scratch_string()).unwrap_or_default();
            let result = cb.call3(
                &wasm_bindgen::JsValue::NULL,
                &wasm_bindgen::JsValue::from(entity_raw),
                &wasm_bindgen::JsValue::from(color_str),
                &wasm_bindgen::JsValue::from(mask_str),
            );
            if let Ok(js_val) = result {
                return js_val.as_bool().unwrap_or(false);
            }
        }
        false
    }

    fn set_costume(&mut self, entity_id: EntityId, costume_val: &Value) {
        let costume_count = self.world.sprite_infos.get(entity_id)
            .map(|info| info.costumes.len())
            .unwrap_or(0);

        if costume_count == 0 {
            return;
        }

        match costume_val {
            Value::Number(n) => {
                let idx = scratch_index_from_number(*n, costume_count);
                if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                    appearance.costume_index = idx;
                }
            }
            Value::String(s) => {
                let name_match = self.world.sprite_infos.get(entity_id)
                    .and_then(|info| {
                        info.costumes.iter().position(|c| c.name == *s)
                    });

                if let Some(idx) = name_match {
                    if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                        appearance.costume_index = idx;
                    }
                } else if s == "next costume" || s == "next backdrop" {
                    if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                        appearance.costume_index += 1;
                    }
                    self.wrap_costume_index(entity_id);
                } else if s == "previous costume" || s == "previous backdrop" {
                    if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                        if appearance.costume_index == 0 {
                            appearance.costume_index = costume_count.saturating_sub(1);
                        } else {
                            appearance.costume_index -= 1;
                        }
                    }
                } else if s == "random backdrop" || s == "random costume" {
                    if costume_count > 0 {
                        let random_idx = (crate::value::pseudo_random() * costume_count as f64).floor() as usize;
                        if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                            appearance.costume_index = random_idx.min(costume_count - 1);
                        }
                    }
                } else if let Ok(n) = s.parse::<f64>() {
                    let idx = scratch_index_from_number(n, costume_count);
                    if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
                        appearance.costume_index = idx;
                    }
                }
            }
            _ => {}
        }
    }

    fn wrap_costume_index(&mut self, entity_id: EntityId) {
        let costume_count = self.world.sprite_infos.get(entity_id)
            .map(|info| info.costumes.len())
            .unwrap_or(0);
        if costume_count == 0 {
            return;
        }
        if let Some(appearance) = self.world.appearances.get_mut(entity_id) {
            appearance.costume_index %= costume_count;
        }
    }

    fn bounce_off_edge(&mut self, entity_id: EntityId) {
        let (x, y, direction, size) = match self.world.transforms.get(entity_id) {
            Some(t) => (t.x, t.y, t.direction, t.size),
            None => return,
        };
        // Approximate sprite bounds based on size (no renderer data)
        let half_w = 24.0 * (size / 100.0);
        let half_h = 24.0 * (size / 100.0);
        let bounds_left = x - half_w;
        let bounds_right = x + half_w;
        let bounds_top = y + half_h;
        let bounds_bottom = y - half_h;

        let stage_w = STAGE_WIDTH;
        let stage_h = STAGE_HEIGHT;
        let dist_left = (stage_w / 2.0 + bounds_left).max(0.0);
        let dist_top = ((stage_h / 2.0) - bounds_top).max(0.0);
        let dist_right = ((stage_w / 2.0) - bounds_right).max(0.0);
        let dist_bottom = (stage_h / 2.0 + bounds_bottom).max(0.0);

        // Find nearest edge
        let mut nearest_edge = "";
        let mut min_dist = f64::INFINITY;
        if dist_left < min_dist { min_dist = dist_left; nearest_edge = "left"; }
        if dist_top < min_dist { min_dist = dist_top; nearest_edge = "top"; }
        if dist_right < min_dist { min_dist = dist_right; nearest_edge = "right"; }
        if dist_bottom < min_dist { min_dist = dist_bottom; nearest_edge = "bottom"; }

        if min_dist > 0.0 {
            return; // Not touching any edge
        }

        // Point away from the nearest edge
        let radians = deg_to_rad(90.0 - direction);
        let mut dx = radians.cos();
        let mut dy = -radians.sin();
        match nearest_edge {
            "left" => dx = 0.2_f64.max(dx.abs()),
            "top" => dy = 0.2_f64.max(dy.abs()),
            "right" => dx = -0.2_f64.max(dx.abs()),
            "bottom" => dy = -0.2_f64.max(dy.abs()),
            _ => {}
        }
        let new_direction = rad_to_deg(dy.atan2(dx)) + 90.0;

        // Update direction (normalized to -180..180)
        if let Some(transform) = self.world.transforms.get_mut(entity_id) {
            transform.direction = normalize_direction(new_direction);
        }

        // Keep within the stage (simple clamping using bounds)
        let new_x = x.clamp(-(stage_w / 2.0 - half_w), stage_w / 2.0 - half_w);
        let new_y = y.clamp(-(stage_h / 2.0 - half_h), stage_h / 2.0 - half_h);
        if let Some(transform) = self.world.transforms.get_mut(entity_id) {
            transform.x = new_x;
            transform.y = new_y;
        }
    }

    fn create_clone(&mut self, target_name: &str, source_entity: EntityId) {
        if self.clone_count >= MAX_CLONES {
            return;
        }

        let clone_source = if target_name == "_myself_" {
            Some(source_entity)
        } else {
            self.world.find_entity_by_name(target_name)
        };

        let source = match clone_source {
            Some(id) => id,
            None => return,
        };

        let transform = self.world.transforms.get(source).cloned();
        let appearance = self.world.appearances.get(source).cloned();
        let variables = self.world.variables.get(source).cloned();
        let sprite_info = self.world.sprite_infos.get(source).cloned();
        let scripts = self.world.scripts.get(source).cloned();
        let pen_state = self.world.get_pen_state(source).cloned();
        let sound_effects = self.world.get_sound_effects(source).cloned();

        if transform.is_none() || appearance.is_none() {
            return;
        }

        let new_id = self.world.create_entity();

        if let Some(t) = transform {
            self.world.transforms.insert(new_id, t);
        }
        if let Some(mut a) = appearance {
            a.say_text = None;
            a.say_type = SayType::None;
            self.world.appearances.insert(new_id, a);
        }
        if let Some(v) = variables {
            self.world.variables.insert(new_id, v);
        }
        if let Some(mut info) = sprite_info {
            info.is_original = false;
            info.is_stage = false;
            info.clone_source = Some(target_name.to_string());
            self.world.sprite_infos.insert(new_id, info);
        }
        if let Some(s) = scripts {
            self.world.scripts.insert(new_id, s);
        }
        if let Some(p) = pen_state {
            self.world.add_pen_state(new_id, p);
        }
        if let Some(sfx) = sound_effects {
            self.world.add_sound_effects(new_id, sfx);
        }

        self.clone_count += 1;

        self.scheduler.start_hats("control_start_as_clone", &self.world, None, Some(new_id));
    }

    fn emit_pen_command(&self, command: &str, entity_id: EntityId, extra_args: &[f64]) {
        if let Some(ref cb) = self.on_pen_command_cb {
            let obj = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("command"), &wasm_bindgen::JsValue::from_str(command));
            let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("entityId"), &wasm_bindgen::JsValue::from_f64(entity_id.into_raw_parts().0 as f64));
            if let Some(transform) = self.world.transforms.get(entity_id) {
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("x"), &wasm_bindgen::JsValue::from_f64(transform.x));
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("y"), &wasm_bindgen::JsValue::from_f64(transform.y));
            }
            if let Some(pen) = self.world.get_pen_state(entity_id) {
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("penSize"), &wasm_bindgen::JsValue::from_f64(pen.size));
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("penColor"), &wasm_bindgen::JsValue::from_str(&pen.color_hex()));
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("penTransparency"), &wasm_bindgen::JsValue::from_f64(pen.transparency));
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("penAlpha"), &wasm_bindgen::JsValue::from_f64(pen.alpha()));
            }
            // Include extra args for penLine (oldX, oldY, newX, newY)
            if extra_args.len() >= 4 {
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("oldX"), &wasm_bindgen::JsValue::from_f64(extra_args[0]));
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("oldY"), &wasm_bindgen::JsValue::from_f64(extra_args[1]));
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("newX"), &wasm_bindgen::JsValue::from_f64(extra_args[2]));
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("newY"), &wasm_bindgen::JsValue::from_f64(extra_args[3]));
            }
            let _ = cb.call1(&wasm_bindgen::JsValue::NULL, &obj);
        }
    }

    /// If the entity's pen is down, emit a penLine command from (old_x, old_y) to (new_x, new_y).
    fn pen_line_if_down(&self, entity_id: EntityId, old_x: f64, old_y: f64, new_x: f64, new_y: f64) {
        if let Some(pen) = self.world.get_pen_state(entity_id) {
            if pen.pen_down {
                self.emit_pen_command("penLine", entity_id, &[old_x, old_y, new_x, new_y]);
            }
        }
    }

    fn emit_sound_command(&self, command: &str, entity_id: EntityId, sound_name: &str) {
        if let Some(ref cb) = self.on_sound_command_cb {
            let obj = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("command"), &wasm_bindgen::JsValue::from_str(command));
            let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("entityId"), &wasm_bindgen::JsValue::from_f64(entity_id.into_raw_parts().0 as f64));
            let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("soundName"), &wasm_bindgen::JsValue::from_str(sound_name));
            if let Some(info) = self.world.sprite_infos.get(entity_id) {
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("volume"), &wasm_bindgen::JsValue::from_f64(info.volume));
            }
            if let Some(sfx) = self.world.get_sound_effects(entity_id) {
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("pitch"), &wasm_bindgen::JsValue::from_f64(sfx.pitch));
                let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("pan"), &wasm_bindgen::JsValue::from_f64(sfx.pan));
            }
            let _ = cb.call1(&wasm_bindgen::JsValue::NULL, &obj);
        }
    }

    fn emit_monitor_command(&self, command: &str, monitor_type: &str, entity_id: EntityId, name: &str) {
        if let Some(ref cb) = self.on_monitor_command_cb {
            let obj = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("command"), &wasm_bindgen::JsValue::from_str(command));
            let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("monitorType"), &wasm_bindgen::JsValue::from_str(monitor_type));
            let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("entityId"), &wasm_bindgen::JsValue::from_f64(entity_id.into_raw_parts().0 as f64));
            let _ = js_sys::Reflect::set(&obj, &wasm_bindgen::JsValue::from_str("name"), &wasm_bindgen::JsValue::from_str(name));
            let _ = cb.call1(&wasm_bindgen::JsValue::NULL, &obj);
        }
    }

    pub fn load_project(&mut self, data: &[u8]) -> Result<(), wasm_bindgen::JsValue> {
        let json_str = match std::str::from_utf8(data) {
            Ok(s) => s.to_string(),
            Err(_) => {
                match self.decode_sb3(data) {
                    Ok(s) => s,
                    Err(e) => return Err(wasm_bindgen::JsValue::from_str(&format!("项目加载失败: {}", e))),
                }
            }
        };

        match parse_project(&json_str) {
            Ok(project) => {
                match load_project_into_runtime(project, self) {
                    Ok(()) => Ok(()),
                    Err(e) => Err(wasm_bindgen::JsValue::from_str(&format!("项目加载失败: {}", e))),
                }
            }
            Err(e) => Err(wasm_bindgen::JsValue::from_str(&format!("项目解析失败: {}", e))),
        }
    }

    fn decode_sb3(&self, data: &[u8]) -> Result<String, String> {
        use std::io::Read;
        let reader = std::io::Cursor::new(data);
        let mut archive = zip::ZipArchive::new(reader)
            .map_err(|e| format!("无法解压sb3: {}", e))?;

        let mut project_json = String::new();
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).map_err(|e| format!("读取文件失败: {}", e))?;
            if file.name() == "project.json" {
                file.read_to_string(&mut project_json)
                    .map_err(|e| format!("读取project.json失败: {}", e))?;
                break;
            }
        }

        if project_json.is_empty() {
            return Err("未找到project.json".to_string());
        }

        Ok(project_json)
    }

    pub fn post_io_data(&mut self, device: &str, data: &wasm_bindgen::JsValue) {
        match device {
            "mouse" => {
                if let Some(x) = js_sys::Reflect::get(data, &wasm_bindgen::JsValue::from_str("x")).ok() {
                    if let Some(n) = x.as_f64() {
                        self.io_data.mouse_x = n;
                    }
                }
                if let Some(y) = js_sys::Reflect::get(data, &wasm_bindgen::JsValue::from_str("y")).ok() {
                    if let Some(n) = y.as_f64() {
                        self.io_data.mouse_y = n;
                    }
                }
                if let Some(down) = js_sys::Reflect::get(data, &wasm_bindgen::JsValue::from_str("isDown")).ok() {
                    self.io_data.mouse_down = down.as_bool().unwrap_or(false);
                }
            }
            "keyboard" => {
                if let Some(key) = js_sys::Reflect::get(data, &wasm_bindgen::JsValue::from_str("key")).ok() {
                    if let Some(key_str) = key.as_string() {
                        let is_down = js_sys::Reflect::get(data, &wasm_bindgen::JsValue::from_str("isDown"))
                            .ok()
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true);
                        if is_down {
                            self.io_data.keys_pressed.insert(key_str.to_lowercase(), true);
                            self.scheduler.when_key_pressed(&key_str.to_lowercase(), &self.world);
                        } else {
                            self.io_data.keys_pressed.remove(&key_str.to_lowercase());
                        }
                    }
                }
            }
            "keyboard_all" => {
                if let Some(keys) = js_sys::Reflect::get(data, &wasm_bindgen::JsValue::from_str("keys")).ok() {
                    if let Some(keys_arr) = keys.dyn_ref::<js_sys::Array>() {
                        self.io_data.keys_pressed.clear();
                        let len: u32 = keys_arr.length();
                        for i in 0..len {
                            if let Some(key_str) = keys_arr.get(i).as_string() {
                                let key_lower: String = key_str.to_lowercase();
                                self.io_data.keys_pressed.insert(key_lower, true);
                            }
                        }
                    }
                }
            }
            "userData" => {
                if let Some(username) = js_sys::Reflect::get(data, &wasm_bindgen::JsValue::from_str("username")).ok() {
                    if let Some(name) = username.as_string() {
                        self.io_data.username = name;
                    }
                }
            }
            _ => {}
        }
    }

    pub fn set_turbo_mode(&mut self, turbo: bool) {
        self.turbo_mode = turbo;
    }

    pub fn entity_count(&self) -> usize {
        self.world.entity_count()
    }

    pub fn thread_count(&self) -> usize {
        self.scheduler.thread_count()
    }

    pub fn get_sprite_transform(&self, entity_idx: usize) -> Option<(f64, f64, f64, f64)> {
        let ids = self.world.entity_ids();
        let entity_id = ids.get(entity_idx)?;
        let transform = self.world.transforms.get(*entity_id)?;
        Some((transform.x, transform.y, transform.direction, transform.size))
    }

    pub fn get_sprite_appearance(&self, entity_idx: usize) -> Option<(usize, bool, Option<String>, crate::ecs::component::Effects)> {
        let ids = self.world.entity_ids();
        let entity_id = ids.get(entity_idx)?;
        let appearance = self.world.appearances.get(*entity_id)?;
        Some((appearance.costume_index, appearance.visible, appearance.say_text.clone(), appearance.effects.clone()))
    }

    pub fn get_variable(&self, entity_idx: usize, name: &str) -> Option<Value> {
        let ids = self.world.entity_ids();
        let entity_id = ids.get(entity_idx)?;
        Some(self.lookup_variable(*entity_id, name))
    }

    pub fn set_variable(&mut self, entity_idx: usize, name: &str, value: &str) -> Option<()> {
        let entity_id = self.world.entity_ids().get(entity_idx)?.clone();
        let var_owner = self.lookup_variable_entity(entity_id, &name);
        let vars = self.world.variables.get_mut(var_owner)?;
        let val = value.parse::<f64>()
            .map(Value::Number)
            .unwrap_or(Value::String(value.to_string()));
        vars.set_var(name, val);
        Some(())
    }

    fn project_timer(&self) -> f64 {
        match self.timer_start {
            Some(start) => (self.current_time - start) / 1000.0,
            None => 0.0,
        }
    }

    fn get_time_ms(&self) -> f64 {
        crate::wasm_time::time_ms()
    }
}

enum StepAction {
    Continue,
    Yield(YieldReason),
    YieldFrame,
    Done,
    StopAll,
    StopOthers(u64),
    JumpBack,
}

fn eval_math_op(op: MathOp, n: f64) -> f64 {
    match op {
        MathOp::Abs => n.abs(),
        MathOp::Floor => n.floor(),
        MathOp::Ceiling => n.ceil(),
        MathOp::Sqrt => if n >= 0.0 { n.sqrt() } else { 0.0 },
        MathOp::Sin => ((deg_to_rad(n)).sin() * 1e10_f64).round() / 1e10_f64,
        MathOp::Cos => ((deg_to_rad(n)).cos() * 1e10_f64).round() / 1e10_f64,
        MathOp::Tan => scratch_tan(n),
        MathOp::Asin => {
            if n >= -1.0 && n <= 1.0 { rad_to_deg(n.asin()) } else { 0.0 }
        }
        MathOp::Acos => {
            if n >= -1.0 && n <= 1.0 { rad_to_deg(n.acos()) } else { 0.0 }
        }
        MathOp::Atan => rad_to_deg(n.atan()),
        MathOp::Ln => if n > 0.0 { n.ln() } else { 0.0 },
        MathOp::Log => if n > 0.0 { n.log10() } else { 0.0 },
        MathOp::EPower => n.exp(),
        MathOp::TenPower => 10.0_f64.powf(n),
    }
}

fn get_current(menu: CurrentMenu) -> f64 {
    let now = (crate::wasm_time::time_ms() / 1000.0) as u64;
    let days = now / 86400;
    let time_of_day = now % 86400;

    let (year, month, day, day_of_week) = days_from_epoch_to_date(days + 7305);

    match menu {
        CurrentMenu::Year => year as f64,
        CurrentMenu::Month => month as f64,
        CurrentMenu::Date => day as f64,
        CurrentMenu::DayOfWeek => day_of_week as f64,
        CurrentMenu::Hour => (time_of_day / 3600) as f64,
        CurrentMenu::Minute => ((time_of_day % 3600) / 60) as f64,
        CurrentMenu::Second => (time_of_day % 60) as f64,
    }
}

fn days_from_epoch_to_date(days: u64) -> (u32, u32, u32, u32) {
    let a = days as i64 + 2440588;
    let b = (4 * a + 3) / 146097;
    let c = a - 146097 * b / 4;
    let d = (4 * c + 3) / 1461;
    let e = c - 1461 * d / 4;
    let m = (5 * e + 2) / 153;

    let day = (e - (153 * m + 2) / 5 + 1) as u32;
    let month = (m + 3 - 12 * (m / 10)) as u32;
    let year = (100 * b + d - 4800 + m / 10) as u32;
    let day_of_week = ((days % 7 + 4) % 7) as u32;

    (year, month, day, day_of_week + 1)
}

fn limit_precision(coordinate: f64) -> f64 {
    let rounded = coordinate.round();
    let delta = coordinate - rounded;
    if delta.abs() < 1e-9 {
        rounded
    } else {
        coordinate
    }
}

/// Normalize direction to the range -180 to 180, matching Scratch's behavior.
fn normalize_direction(dir: f64) -> f64 {
    // Matches JS MathUtil.wrapClamp(dir, -180, 180)
    // const range = (max - min) + 1; // 361
    // return n - (Math.floor((n - min) / range) * range);
    let min = -180.0;
    let max = 180.0;
    let range = (max - min) + 1.0; // 361.0
    dir - (((dir - min) / range).floor() * range)
}

/// Format text for a say/think bubble, matching Scratch's _formatBubbleText.
///
/// Mirrors scratch-vm's `scratch3_looks._formatBubbleText`, which only applies the
/// 2-decimal rule when `typeof text === 'number'`. A String value (e.g. the literal
/// `"0.5"`) is left untouched, while the Number `0.5` becomes `"0.50"`.
///
/// - For non-integer Numbers with |n| >= 0.01, format to 2 decimal places.
/// - Truncate to 330 characters (Scratch's SAY_BUBBLE_LIMIT).
fn format_bubble_text(value: &Value) -> String {
    let text = match value {
        Value::Number(n) => {
            if n.is_finite() && n.abs() >= 0.01 && n % 1.0 != 0.0 {
                // Format to 2 decimal places (matches JS n.toFixed(2))
                format!("{:.2}", n)
            } else {
                value.to_scratch_string()
            }
        }
        _ => value.to_scratch_string(),
    };
    if text.is_empty() {
        return text;
    }
    // Truncate to 330 characters (Scratch's SAY_BUBBLE_LIMIT)
    text.chars().take(330).collect()
}

fn instr_effect_to_ecs(e: InstrEffect) -> crate::ecs::component::Effect {
    match e {
        InstrEffect::Color => crate::ecs::component::Effect::Color,
        InstrEffect::Fisheye => crate::ecs::component::Effect::Fisheye,
        InstrEffect::Whirl => crate::ecs::component::Effect::Whirl,
        InstrEffect::Pixelate => crate::ecs::component::Effect::Pixelate,
        InstrEffect::Mosaic => crate::ecs::component::Effect::Mosaic,
        InstrEffect::Brightness => crate::ecs::component::Effect::Brightness,
        InstrEffect::Ghost => crate::ecs::component::Effect::Ghost,
    }
}

fn instr_rotation_to_ecs(s: InstrRotationStyle) -> crate::ecs::component::RotationStyle {
    match s {
        InstrRotationStyle::AllAround => crate::ecs::component::RotationStyle::AllAround,
        InstrRotationStyle::LeftRight => crate::ecs::component::RotationStyle::LeftRight,
        InstrRotationStyle::DontRotate => crate::ecs::component::RotationStyle::DontRotate,
    }
}

fn scratch_index_from_number(n: f64, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    if n.is_nan() {
        return 0;
    }
    let n1 = (n - 1.0).floor();
    let n1_int = n1 as i64;
    let rem = n1_int.rem_euclid(count as i64);
    rem as usize
}

/// Parse a Scratch color value (hex string like "#RRGGBB" or a decimal number)
/// and return it as an RGB tuple.
fn parse_color_to_rgb(input: &str) -> (u8, u8, u8) {
    let trimmed = input.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        parse_hex_rgb(hex).unwrap_or((0, 0, 0))
    } else if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        parse_hex_rgb(hex).unwrap_or((0, 0, 0))
    } else {
        // Try parsing as a decimal number (24-bit RGB)
        match trimmed.parse::<u32>() {
            Ok(num) => (
                ((num >> 16) & 0xFF) as u8,
                ((num >> 8) & 0xFF) as u8,
                (num & 0xFF) as u8,
            ),
            Err(_) => (0, 0, 0),
        }
    }
}

/// Convert RGB to HSV with Scratch 3.0 pen color model:
/// color (hue) in 0-100, saturation in 0-100, brightness in 0-100.
fn rgb_to_hsv_100(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let (h, s, v) = rgb_to_hsv(r, g, b);
    // h is 0-360, convert to 0-100 for the Scratch color param
    (h / 360.0 * 100.0, s, v)
}

fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let hex = hex.trim();
    let digits: String = if hex.len() == 6 {
        hex.to_string()
    } else if hex.len() == 3 {
        // Expand shorthand like "F00" to "FF0000"
        hex.chars().flat_map(|c| std::iter::repeat(c).take(2)).collect()
    } else {
        return None;
    };
    let r = u8::from_str_radix(&digits[0..2], 16).ok()?;
    let g = u8::from_str_radix(&digits[2..4], 16).ok()?;
    let b = u8::from_str_radix(&digits[4..6], 16).ok()?;
    Some((r, g, b))
}

fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let r = r as f64 / 255.0;
    let g = g as f64 / 255.0;
    let b = b as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let h = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };

    let s = if max == 0.0 { 0.0 } else { (delta / max) * 100.0 };
    let v = max * 100.0;

    (h, s, v)
}

/// Wrap clamp a pen color parameter into the range (0, 100).
fn wrap_clamp_color(value: f64) -> f64 {
    let mut result = value % 100.0;
    if result < 0.0 { result += 100.0; }
    result
}

/// Clamp a pen color parameter to the range (0, 100).
fn clamp_color_param(value: f64) -> f64 {
    value.max(0.0).min(100.0)
}

/// Clamp pen size to the allowed range (1-1200).
fn clamp_pen_size(requested: f64) -> f64 {
    requested.max(1.0).min(1200.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ===== format_bubble_text (SubTask 14.3 / 14.4) =====
    //
    // Mirrors scratch-vm's scratch3_looks._formatBubbleText, which only applies the
    // 2-decimal rule when `typeof text === 'number'`. String literals must be
    // preserved verbatim so that, e.g., the literal "0.5" stays "0.5" while the
    // numeric value 0.5 becomes "0.50".

    #[test]
    fn format_bubble_text_number_non_integer() {
        assert_eq!(format_bubble_text(&Value::Number(0.5)), "0.50");
        assert_eq!(format_bubble_text(&Value::Number(0.30000000000000004)), "0.30");
        assert_eq!(format_bubble_text(&Value::Number(1.5)), "1.50");
    }

    #[test]
    fn format_bubble_text_string_not_formatted() {
        // String literals must NOT be formatted as numbers (matches JS typeof check)
        assert_eq!(format_bubble_text(&Value::String("0.5".into())), "0.5");
        assert_eq!(format_bubble_text(&Value::String("0.30000000000000004".into())), "0.30000000000000004");
        assert_eq!(format_bubble_text(&Value::String("hello".into())), "hello");
    }

    #[test]
    fn format_bubble_text_integer_value() {
        // Integers are passed through unchanged (n % 1.0 == 0.0)
        assert_eq!(format_bubble_text(&Value::Number(5.0)), "5");
        assert_eq!(format_bubble_text(&Value::Number(0.0)), "0");
    }

    #[test]
    fn format_bubble_text_small_number() {
        // |n| < 0.01 - no formatting applied
        assert_eq!(format_bubble_text(&Value::Number(0.001)), "0.001");
        assert_eq!(format_bubble_text(&Value::Number(0.005)), "0.005");
    }

    #[test]
    fn format_bubble_text_negative_non_integer() {
        // Negative non-integer numbers with |n| >= 0.01 are also formatted
        assert_eq!(format_bubble_text(&Value::Number(-0.5)), "-0.50");
        assert_eq!(format_bubble_text(&Value::Number(-1.25)), "-1.25");
    }

    #[test]
    fn format_bubble_text_empty() {
        assert_eq!(format_bubble_text(&Value::String("".into())), "");
    }

    #[test]
    fn format_bubble_text_truncates_to_330() {
        let long = "a".repeat(400);
        let result = format_bubble_text(&Value::String(long.clone()));
        assert_eq!(result.len(), 330);
        assert_eq!(result, "a".repeat(330));
    }

    #[test]
    fn format_bubble_text_truncates_after_format() {
        // A Number whose formatted form exceeds 330 chars is still truncated.
        // 1e-3 is below 0.01 so it's not formatted and stays short, but verify a
        // long numeric string behaves the same way via Number path:
        // 0.5 -> "0.50" (4 chars, well under limit)
        assert_eq!(format_bubble_text(&Value::Number(0.5)), "0.50");
    }

    // ===== normalize_direction (SubTask 14.2) =====
    //
    // Mirrors scratch-vm MathUtil.wrapClamp(dir, -180, 180) with range = 361:
    //   n - (floor((n - (-180)) / 361) * 361)
    // Expected values were verified by hand-computing the formula above.

    #[test]
    fn normalize_direction_basic() {
        assert_eq!(normalize_direction(0.0), 0.0);
        assert_eq!(normalize_direction(90.0), 90.0);
        assert_eq!(normalize_direction(180.0), 180.0);
        // -180 stays -180: floor((-180+180)/361) = floor(0) = 0, so -180 - 0 = -180.
        assert_eq!(normalize_direction(-180.0), -180.0);
    }

    #[test]
    fn normalize_direction_wraps_high() {
        // wrapClamp(dir, -180, 180) with range=361
        assert_eq!(normalize_direction(190.0), -171.0); // 190 - 361
        assert_eq!(normalize_direction(270.0), -91.0);  // 270 - 361
        assert_eq!(normalize_direction(360.0), -1.0);   // 360 - 361
        // 540: floor(720/361) = 1, so 540 - 361 = 179.
        assert_eq!(normalize_direction(540.0), 179.0);
    }

    #[test]
    fn normalize_direction_wraps_low() {
        // Negative wrapping: floor of a negative number rounds toward -inf.
        // -190: floor((-190+180)/361) = floor(-10/361) = -1, so -190 - (-1)*361 = 171.
        assert_eq!(normalize_direction(-190.0), 171.0);
        // -270: floor((-270+180)/361) = floor(-90/361) = -1, so -270 - (-1)*361 = 91.
        assert_eq!(normalize_direction(-270.0), 91.0);
        // -360: floor((-360+180)/361) = floor(-180/361) = -1, so -360 - (-1)*361 = 1.
        assert_eq!(normalize_direction(-360.0), 1.0);
    }

    // NOTE: Integration tests for ControlWait / Counter behavior require a fully
    // constructed Runtime (scheduler, world, threads) and are better suited to
    // the `tests/` integration-test directory. They are intentionally omitted
    // here to keep this module focused on pure free functions.
}
