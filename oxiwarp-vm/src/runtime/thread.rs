use crate::compiler::instruction::Instruction;
use crate::ecs::LoopState;
use crate::ecs::EntityId;
use crate::runtime::yield_type::YieldReason;
use std::collections::HashMap;
use crate::value::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum ThreadStatus {
    Running,
    Yielded,
    Done,
}

#[derive(Debug, Clone)]
pub struct StackFrame {
    pub instructions: Vec<Instruction>,
    pub ip: usize,
    pub locals: HashMap<String, Value>,
    pub loop_state: Option<LoopState>,
    pub reporter_value: Option<Value>,
    pub procedure_args: HashMap<String, Value>,
    pub is_loop: bool,
    pub is_forever: bool,
    pub warp: bool,
}

impl StackFrame {
    pub fn new(instructions: Vec<Instruction>) -> Self {
        Self {
            instructions,
            ip: 0,
            locals: HashMap::new(),
            loop_state: None,
            reporter_value: None,
            procedure_args: HashMap::new(),
            is_loop: false,
            is_forever: false,
            warp: false,
        }
    }

    pub fn new_with_args(instructions: Vec<Instruction>, args: HashMap<String, Value>, warp: bool) -> Self {
        Self {
            instructions,
            ip: 0,
            locals: HashMap::new(),
            loop_state: None,
            reporter_value: None,
            procedure_args: args,
            is_loop: false,
            is_forever: false,
            warp,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VmThread {
    pub id: u64,
    pub entity_id: EntityId,
    pub top_block_id: String,
    pub call_stack: Vec<StackFrame>,
    pub status: ThreadStatus,
    pub yield_reason: YieldReason,
    pub wait_until: Option<f64>,
    pub stack_click: bool,
    pub update_monitor: bool,
}

impl VmThread {
    pub fn new(id: u64, entity_id: EntityId, top_block_id: String, instructions: Vec<Instruction>) -> Self {
        Self {
            id,
            entity_id,
            top_block_id,
            call_stack: vec![StackFrame::new(instructions)],
            status: ThreadStatus::Running,
            yield_reason: YieldReason::None,
            wait_until: None,
            stack_click: false,
            update_monitor: false,
        }
    }

    pub fn current_frame(&self) -> Option<&StackFrame> {
        self.call_stack.last()
    }

    pub fn current_frame_mut(&mut self) -> Option<&mut StackFrame> {
        self.call_stack.last_mut()
    }

    pub fn push_frame(&mut self, frame: StackFrame) {
        self.call_stack.push(frame);
    }

    pub fn pop_frame(&mut self) -> Option<StackFrame> {
        if self.call_stack.len() > 1 {
            self.call_stack.pop()
        } else {
            None
        }
    }

    pub fn at_stack_top(&self) -> bool {
        self.call_stack.len() == 1
    }

    pub fn get_procedure_arg(&self, name: &str) -> Value {
        for frame in self.call_stack.iter().rev() {
            if let Some(val) = frame.procedure_args.get(name) {
                return val.clone();
            }
        }
        Value::String(String::new())
    }
}
