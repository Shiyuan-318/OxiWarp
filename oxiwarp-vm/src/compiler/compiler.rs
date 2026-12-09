use crate::compiler::instruction::*;
use crate::compiler::optimize;
use crate::ecs::{CompiledScript, HatBlock, ProcedureDef};
use crate::error::VmResult;
use crate::project::{Sb3Block, Sb3Target, Sb3Field, primitive_to_compiled_value};
use crate::value::Value;
use std::collections::HashMap;

pub struct Compiler;

fn get_field_value_as_string(field: Option<&Sb3Field>) -> String {
    match field {
        Some(f) => {
            match &f.value {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Number(n) => n.to_string(),
                _ => f.value.to_string().trim_matches('"').to_string(),
            }
        }
        None => String::new(),
    }
}

impl Compiler {
    pub fn new() -> Self {
        Self
    }

    pub fn compile_target_with_blocks(&self, _target: &Sb3Target, blocks: &HashMap<String, Sb3Block>) -> VmResult<Vec<CompiledScript>> {
        let mut scripts = Vec::new();
        let mut procedures = HashMap::new();

        let top_level_blocks: Vec<(&String, &Sb3Block)> = blocks.iter()
            .filter(|(_, block)| block.topLevel && !block.shadow)
            .collect();

        for (block_id, block) in &top_level_blocks {
            if block.opcode == "procedures_definition" {
                if let Some(proc) = self.compile_procedure_definition(block_id, block, blocks)? {
                    procedures.insert(proc.proc_code.clone(), proc);
                }
                continue;
            }

            let hat = self.extract_hat_info(block_id, block, blocks)?;

            let mut instructions = self.compile_block_chain(block_id, blocks)?;

            optimize::constant_fold(&mut instructions);

            scripts.push(CompiledScript {
                hat,
                instructions,
                procedures: HashMap::new(),
            });
        }

        for script in &mut scripts {
            self.inject_procedure_bodies(&mut script.instructions, &procedures);
        }

        for script in &mut scripts {
            Self::store_procedures_in_script(script, &procedures);
        }

        Ok(scripts)
    }

    fn store_procedures_in_script(script: &mut CompiledScript, procedures: &HashMap<String, ProcedureDef>) {
        for proc_def in procedures.values() {
            let mut proc_with_bodies = proc_def.clone();
            Self::inject_procedure_bodies_recursive(&mut proc_with_bodies.body, procedures);
            script.procedures.insert(proc_with_bodies.proc_code.clone(), proc_with_bodies);
        }
    }

    fn inject_procedure_bodies(&self, instructions: &mut Vec<Instruction>, procedures: &HashMap<String, ProcedureDef>) {
        Self::inject_procedure_bodies_recursive(instructions, procedures);
    }

    fn inject_procedure_bodies_recursive(instructions: &mut Vec<Instruction>, procedures: &HashMap<String, ProcedureDef>) {
        for instr in instructions.iter_mut() {
            match instr {
                Instruction::ControlRepeat { body, .. } |
                Instruction::ControlForever { body, .. } |
                Instruction::ControlIf { body, .. } |
                Instruction::ControlRepeatUntil { body, .. } |
                Instruction::ControlRepeatWhile { body, .. } |
                Instruction::ControlForEach { body, .. } |
                Instruction::ControlAllAtOnce { body } => {
                    Self::inject_procedure_bodies_recursive(body, procedures);
                }
                Instruction::ControlIfElse { if_body, else_body, .. } => {
                    Self::inject_procedure_bodies_recursive(if_body, procedures);
                    Self::inject_procedure_bodies_recursive(else_body, procedures);
                }
                Instruction::ProcedureCall { proc_code, body, .. } => {
                    if let Some(proc_def) = procedures.get(proc_code) {
                        *body = proc_def.body.clone();
                        Self::inject_procedure_bodies_recursive(body, procedures);
                    }
                }
                _ => {}
            }
        }
    }

    fn compile_procedure_definition(
        &self,
        _block_id: &str,
        block: &Sb3Block,
        blocks: &HashMap<String, Sb3Block>,
    ) -> VmResult<Option<ProcedureDef>> {
        let custom_block_input = block.inputs.get("custom_block");
        let custom_block_id = custom_block_input
            .and_then(|input| input.get_block_id());

        let custom_block = match custom_block_id {
            Some(id) => blocks.get(id),
            None => None,
        };

        let proc_code = custom_block
            .and_then(|b| b.mutation.as_ref())
            .and_then(|m| m.proccode.clone())
            .or_else(|| block.mutation.as_ref().and_then(|m| m.proccode.clone()))
            .unwrap_or_default();

        if proc_code.is_empty() {
            return Ok(None);
        }

        let argument_names: Vec<String> = block.mutation.as_ref()
            .and_then(|m| m.argumentnames.clone())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let argument_defaults: Vec<Value> = block.mutation.as_ref()
            .and_then(|m| m.argumentdefaults.clone())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| vec![Value::Number(0.0); argument_names.len()]);

        let warp = block.mutation.as_ref()
            .and_then(|m| m.warp)
            .unwrap_or(false);

        let body = self.compile_branch(block, 1, blocks)?;

        Ok(Some(ProcedureDef {
            proc_code,
            argument_names,
            argument_defaults,
            warp,
            body,
        }))
    }

    fn extract_hat_info(&self, block_id: &str, block: &Sb3Block, blocks: &HashMap<String, Sb3Block>) -> VmResult<HatBlock> {
        let opcode = &block.opcode;

        let (message, key, backdrop, when_greater_than, when_greater_value, touching_target) = match opcode.as_str() {
            "event_whenbroadcastreceived" => {
                let msg = block.fields.get("BROADCAST_OPTION")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("")
                    .to_string();
                (Some(msg), None, None, None, None, None)
            }
            "event_whenkeypressed" => {
                let k = block.fields.get("KEY_OPTION")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("any")
                    .to_string();
                (None, Some(k), None, None, None, None)
            }
            "event_whenbackdropswitchesto" => {
                let bd = block.fields.get("BACKDROP")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("")
                    .to_string();
                (None, None, Some(bd), None, None, None)
            }
            "event_whengreaterthan" => {
                let wgt = block.fields.get("WHENGREATERTHAN")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("TIMER")
                    .to_string();
                let val = block.inputs.get("VALUE")
                    .and_then(|i| i.get_block_id())
                    .and_then(|bid| blocks.get(bid))
                    .and_then(|b| b.fields.get("NUM"))
                    .and_then(|f| f.value.as_str())
                    .and_then(|s| s.parse::<f64>().ok());
                (None, None, None, Some(wgt), val, None)
            }
            "event_whentouchingobject" => {
                // The touching target is in the TOUCHINGOBJECTMENU input
                let target = block.inputs.get("TOUCHINGOBJECTMENU")
                    .and_then(|i| i.get_block_id())
                    .and_then(|bid| blocks.get(bid))
                    .and_then(|b| b.fields.get("TOUCHINGOBJECTMENU"))
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("")
                    .to_string();
                (None, None, None, None, None, Some(target))
            }
            _ => (None, None, None, None, None, None),
        };

        Ok(HatBlock {
            opcode: opcode.clone(),
            block_id: block_id.to_string(),
            message,
            key,
            backdrop,
            when_greater_than,
            when_greater_value,
            touching_target,
        })
    }

    fn compile_block_chain(
        &self,
        start_block_id: &str,
        blocks: &HashMap<String, Sb3Block>,
    ) -> VmResult<Vec<Instruction>> {
        let mut instructions = Vec::new();
        let mut current_id = Some(start_block_id.to_string());

        while let Some(id) = current_id {
            let block = match blocks.get(&id) {
                Some(b) => b,
                None => break,
            };

            if block.topLevel && !instructions.is_empty() {
                break;
            }

            let instruction = self.compile_block(block, blocks)?;
            instructions.push(instruction);

            current_id = block.next.clone();
        }

        Ok(instructions)
    }

    fn compile_block(
        &self,
        block: &Sb3Block,
        blocks: &HashMap<String, Sb3Block>,
    ) -> VmResult<Instruction> {
        match block.opcode.as_str() {
            "motion_movesteps" => {
                let steps = self.compile_input_field(block, "STEPS", blocks)?;
                Ok(Instruction::MotionMoveSteps { steps })
            }
            "motion_gotoxy" => {
                let x = self.compile_input_field(block, "X", blocks)?;
                let y = self.compile_input_field(block, "Y", blocks)?;
                Ok(Instruction::MotionGoToXY { x, y })
            }
            "motion_goto" => {
                let target = self.compile_input_field(block, "TO", blocks)?;
                Ok(Instruction::MotionGoTo { target })
            }
            "motion_turnright" => {
                let degrees = self.compile_input_field(block, "DEGREES", blocks)?;
                Ok(Instruction::MotionTurnRight { degrees })
            }
            "motion_turnleft" => {
                let degrees = self.compile_input_field(block, "DEGREES", blocks)?;
                Ok(Instruction::MotionTurnLeft { degrees })
            }
            "motion_pointindirection" => {
                let direction = self.compile_input_field(block, "DIRECTION", blocks)?;
                Ok(Instruction::MotionPointInDirection { direction })
            }
            "motion_pointtowards" => {
                let target = self.compile_input_field(block, "TOWARDS", blocks)?;
                Ok(Instruction::MotionPointTowards { target })
            }
            "motion_glidesecstoxy" => {
                let secs = self.compile_input_field(block, "SECS", blocks)?;
                let x = self.compile_input_field(block, "X", blocks)?;
                let y = self.compile_input_field(block, "Y", blocks)?;
                Ok(Instruction::MotionGlide { secs, x, y })
            }
            "motion_glideto" => {
                let secs = self.compile_input_field(block, "SECS", blocks)?;
                let target = self.compile_input_field(block, "TO", blocks)?;
                Ok(Instruction::MotionGlideTo { secs, target })
            }
            "motion_setx" => {
                let x = self.compile_input_field(block, "X", blocks)?;
                Ok(Instruction::MotionSetX { x })
            }
            "motion_sety" => {
                let y = self.compile_input_field(block, "Y", blocks)?;
                Ok(Instruction::MotionSetY { y })
            }
            "motion_changexby" => {
                let dx = self.compile_input_field(block, "DX", blocks)?;
                Ok(Instruction::MotionChangeX { dx })
            }
            "motion_changeyby" => {
                let dy = self.compile_input_field(block, "DY", blocks)?;
                Ok(Instruction::MotionChangeY { dy })
            }
            "motion_ifonedgebounce" => Ok(Instruction::MotionBounceOffEdge),
            "motion_setrotationstyle" => {
                let style_str = block.fields.get("STYLE")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("all around");
                let style = match style_str {
                    "left-right" => RotationStyle::LeftRight,
                    "don't rotate" => RotationStyle::DontRotate,
                    _ => RotationStyle::AllAround,
                };
                Ok(Instruction::MotionSetRotationStyle { style })
            }
            "motion_xposition" => Ok(Instruction::MotionXPosition),
            "motion_yposition" => Ok(Instruction::MotionYPosition),
            "motion_direction" => Ok(Instruction::MotionDirection),
            // Scroll reporters - Scratch 3.0 doesn't support scrolling, always return 0
            "motion_xscroll" | "motion_yscroll" => Ok(Instruction::Nop),

            "looks_say" => {
                let message = self.compile_input_field(block, "MESSAGE", blocks)?;
                Ok(Instruction::LooksSay { message })
            }
            "looks_sayforsecs" => {
                let message = self.compile_input_field(block, "MESSAGE", blocks)?;
                let secs = self.compile_input_field(block, "SECS", blocks)?;
                Ok(Instruction::LooksSayForSecs { message, secs })
            }
            "looks_think" => {
                let message = self.compile_input_field(block, "MESSAGE", blocks)?;
                Ok(Instruction::LooksThink { message })
            }
            "looks_thinkforsecs" => {
                let message = self.compile_input_field(block, "MESSAGE", blocks)?;
                let secs = self.compile_input_field(block, "SECS", blocks)?;
                Ok(Instruction::LooksThinkForSecs { message, secs })
            }
            "looks_switchcostumeto" => {
                let costume = self.compile_input_field(block, "COSTUME", blocks)?;
                Ok(Instruction::LooksSwitchCostumeTo { costume })
            }
            "looks_nextcostume" => Ok(Instruction::LooksNextCostume),
            "looks_switchbackdropto" => {
                let backdrop = self.compile_input_field(block, "BACKDROP", blocks)?;
                Ok(Instruction::LooksSwitchBackdropTo { backdrop })
            }
            "looks_switchbackdroptoandwait" => {
                let backdrop = self.compile_input_field(block, "BACKDROP", blocks)?;
                Ok(Instruction::LooksSwitchBackdropAndWait { backdrop })
            }
            "looks_nextbackdrop" => Ok(Instruction::LooksNextBackdrop),
            "looks_changeeffectby" => {
                let effect_str = block.fields.get("EFFECT")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("color");
                let effect = Effect::from_str(effect_str).unwrap_or(Effect::Ghost);
                let change = self.compile_input_field(block, "CHANGE", blocks)?;
                Ok(Instruction::LooksChangeEffectBy { effect, change })
            }
            "looks_seteffectto" => {
                let effect_str = block.fields.get("EFFECT")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("color");
                let effect = Effect::from_str(effect_str).unwrap_or(Effect::Ghost);
                let value = self.compile_input_field(block, "VALUE", blocks)?;
                Ok(Instruction::LooksSetEffectTo { effect, value })
            }
            "looks_cleargraphiceffects" => Ok(Instruction::LooksClearEffects),
            "looks_show" => Ok(Instruction::LooksShow),
            "looks_hide" => Ok(Instruction::LooksHide),
            "looks_changesizeby" => {
                let change = self.compile_input_field(block, "CHANGE", blocks)?;
                Ok(Instruction::LooksChangeSizeBy { change })
            }
            "looks_setsizeto" => {
                let size = self.compile_input_field(block, "SIZE", blocks)?;
                Ok(Instruction::LooksSetSizeTo { size })
            }
            "looks_gotofrontback" => {
                let where_str = block.fields.get("FRONT_BACK")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("front");
                let where_ = match where_str {
                    "back" => FrontBack::Back,
                    _ => FrontBack::Front,
                };
                Ok(Instruction::LooksGotoFrontBack { where_ })
            }
            "looks_goforwardbackwardlayers" => {
                let where_str = block.fields.get("FORWARD_BACKWARD")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("forward");
                let where_ = match where_str {
                    "backward" => ForwardBackward::Backward,
                    _ => ForwardBackward::Forward,
                };
                let layers = self.compile_input_field(block, "NUM", blocks)?;
                Ok(Instruction::LooksGoForwardBackwardLayers { where_, layers })
            }
            "looks_size" => Ok(Instruction::LooksSize),
            "looks_costumenumbername" => {
                let number_name = block.fields.get("NUMBER_NAME")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("number")
                    .to_string();
                Ok(Instruction::LooksCostumeNumberName { number_name })
            }
            "looks_backdropnumbername" => {
                let number_name = block.fields.get("NUMBER_NAME")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("number")
                    .to_string();
                Ok(Instruction::LooksBackdropNumberName { number_name })
            }

            "sound_playuntildone" => {
                let sound = self.compile_input_field(block, "SOUND_MENU", blocks)?;
                Ok(Instruction::SoundPlayUntilDone { sound })
            }
            "sound_play" => {
                let sound = self.compile_input_field(block, "SOUND_MENU", blocks)?;
                Ok(Instruction::SoundStartPlaying { sound })
            }
            "sound_stopallsounds" => Ok(Instruction::SoundStopAllSounds),
            "sound_changeeffectby" => {
                let effect_str = block.fields.get("EFFECT")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("pitch");
                let effect = SoundEffect::from_str(effect_str).unwrap_or(SoundEffect::Pitch);
                let change = self.compile_input_field(block, "VALUE", blocks)?;
                Ok(Instruction::SoundChangeEffectBy { effect, change })
            }
            "sound_seteffectto" => {
                let effect_str = block.fields.get("EFFECT")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("pitch");
                let effect = SoundEffect::from_str(effect_str).unwrap_or(SoundEffect::Pitch);
                let value = self.compile_input_field(block, "VALUE", blocks)?;
                Ok(Instruction::SoundSetEffectTo { effect, value })
            }
            "sound_cleareffects" => Ok(Instruction::SoundClearEffects),
            "sound_changevolumeby" => {
                let volume = self.compile_input_field(block, "VOLUME", blocks)?;
                Ok(Instruction::SoundChangeVolumeBy { volume })
            }
            "sound_setvolumeto" => {
                let volume = self.compile_input_field(block, "VOLUME", blocks)?;
                Ok(Instruction::SoundSetVolumeTo { volume })
            }
            "sound_volume" => Ok(Instruction::SoundVolume),

            "control_wait" => {
                let duration = self.compile_input_field(block, "DURATION", blocks)?;
                Ok(Instruction::ControlWait { duration })
            }
            "control_repeat" => {
                let times = self.compile_input_field(block, "TIMES", blocks)?;
                let body = self.compile_branch(block, 1, blocks)?;
                Ok(Instruction::ControlRepeat { times, body })
            }
            "control_forever" => {
                let body = self.compile_branch(block, 1, blocks)?;
                Ok(Instruction::ControlForever { body })
            }
            "control_if" => {
                let condition = self.compile_input_field(block, "CONDITION", blocks)?;
                let body = self.compile_branch(block, 1, blocks)?;
                Ok(Instruction::ControlIf { condition, body })
            }
            "control_if_else" => {
                let condition = self.compile_input_field(block, "CONDITION", blocks)?;
                let if_body = self.compile_branch(block, 1, blocks)?;
                let else_body = self.compile_branch(block, 2, blocks)?;
                Ok(Instruction::ControlIfElse { condition, if_body, else_body })
            }
            "control_wait_until" | "control_waituntil" => {
                let condition = self.compile_input_field(block, "CONDITION", blocks)?;
                Ok(Instruction::ControlWaitUntil { condition })
            }
            "control_repeat_until" => {
                let condition = self.compile_input_field(block, "CONDITION", blocks)?;
                let body = self.compile_branch(block, 1, blocks)?;
                Ok(Instruction::ControlRepeatUntil { condition, body })
            }
            "control_while" => {
                let condition = self.compile_input_field(block, "CONDITION", blocks)?;
                let body = self.compile_branch(block, 1, blocks)?;
                Ok(Instruction::ControlRepeatWhile { condition, body })
            }
            "control_for_each" => {
                let variable = get_field_value_as_string(block.fields.get("VARIABLE"));
                let value = self.compile_input_field(block, "VALUE", blocks)?;
                let body = self.compile_branch(block, 1, blocks)?;
                Ok(Instruction::ControlForEach { variable, value, body })
            }
            "control_stop" => {
                let mode_str = block.fields.get("STOP_OPTION")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("all");
                let mode = match mode_str {
                    "this script" => StopMode::ThisScript,
                    "all" => StopMode::All,
                    "other scripts in sprite" | "other scripts in stage" => StopMode::OtherScriptsInSprite,
                    _ => StopMode::All,
                };
                Ok(Instruction::ControlStop { mode })
            }
            "control_create_clone_of" => {
                let target = self.compile_input_field(block, "CLONE_OPTION", blocks)?;
                Ok(Instruction::ControlCreateCloneOf { target })
            }
            "control_delete_this_clone" => Ok(Instruction::ControlDeleteThisClone),
            "control_get_counter" => Ok(Instruction::ControlGetCounter),
            "control_incr_counter" => Ok(Instruction::ControlIncrCounter),
            "control_clear_counter" => Ok(Instruction::ControlClearCounter),
            "control_all_at_once" => {
                let body = self.compile_branch(block, 1, blocks)?;
                Ok(Instruction::ControlAllAtOnce { body })
            }

            "event_broadcast" => {
                let message = self.compile_input_field(block, "BROADCAST_INPUT", blocks)?;
                Ok(Instruction::EventBroadcast { message })
            }
            "event_broadcastandwait" => {
                let message = self.compile_input_field(block, "BROADCAST_INPUT", blocks)?;
                Ok(Instruction::EventBroadcastAndWait { message })
            }

            "sensing_touchingobject" => {
                let object = self.compile_input_field(block, "TOUCHINGOBJECTMENU", blocks)?;
                Ok(Instruction::SensingTouchingObject { object })
            }
            "sensing_touchingcolor" => {
                let color = self.compile_input_field(block, "COLOR", blocks)?;
                Ok(Instruction::SensingTouchingColor { color })
            }
            "sensing_coloristouchingcolor" => {
                let color = self.compile_input_field(block, "COLOR", blocks)?;
                let target = self.compile_input_field(block, "COLOR2", blocks)?;
                Ok(Instruction::SensingColorIsTouchingColor { color, target })
            }
            "sensing_distanceto" => {
                let target = self.compile_input_field(block, "DISTANCETOMENU", blocks)?;
                Ok(Instruction::SensingDistanceTo { target })
            }
            "sensing_askandwait" => {
                let question = self.compile_input_field(block, "QUESTION", blocks)?;
                Ok(Instruction::SensingAskAndWait { question })
            }
            "sensing_answer" => Ok(Instruction::SensingAnswer),
            "sensing_keypressed" => {
                let key = self.compile_input_field(block, "KEY_OPTION", blocks)?;
                Ok(Instruction::SensingKeyPressed { key })
            }
            "sensing_mousedown" => Ok(Instruction::SensingMouseDown),
            "sensing_mousex" => Ok(Instruction::SensingMouseX),
            "sensing_mousey" => Ok(Instruction::SensingMouseY),
            "sensing_loudness" => Ok(Instruction::SensingLoudness),
            "sensing_loud" => Ok(Instruction::SensingLoud),
            "sensing_timer" => Ok(Instruction::SensingTimer),
            "sensing_resettimer" => Ok(Instruction::SensingResetTimer),
            "sensing_of" => {
                let property = block.fields.get("PROPERTY")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("")
                    .to_string();
                let target = self.compile_input_field(block, "OBJECT", blocks)?;
                Ok(Instruction::SensingOf { property, target })
            }
            "sensing_setdragmode" => {
                let mode_str = block.fields.get("DRAG_MODE")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("not draggable");
                let mode = match mode_str {
                    "draggable" => DragMode::Draggable,
                    _ => DragMode::NotDraggable,
                };
                Ok(Instruction::SensingSetDragMode { mode })
            }
            "sensing_xpositionof" => {
                let target = self.compile_input_field(block, "OBJECT", blocks)?;
                Ok(Instruction::SensingXPositionOf { target })
            }
            "sensing_ypositionof" => {
                let target = self.compile_input_field(block, "OBJECT", blocks)?;
                Ok(Instruction::SensingYPositionOf { target })
            }
            "sensing_directionof" => {
                let target = self.compile_input_field(block, "OBJECT", blocks)?;
                Ok(Instruction::SensingDirectionOf { target })
            }
            "sensing_costumenumbername" => {
                let target = self.compile_input_field(block, "OBJECT", blocks)?;
                Ok(Instruction::SensingCostumeNumberOf { target })
            }
            "sensing_sizeof" => {
                let target = self.compile_input_field(block, "OBJECT", blocks)?;
                Ok(Instruction::SensingSizeOf { target })
            }
            "sensing_current" => {
                let menu_str = block.fields.get("CURRENTMENU")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("HOUR");
                let menu = match menu_str {
                    "YEAR" => CurrentMenu::Year,
                    "MONTH" => CurrentMenu::Month,
                    "DATE" => CurrentMenu::Date,
                    "DAYOFWEEK" => CurrentMenu::DayOfWeek,
                    "HOUR" => CurrentMenu::Hour,
                    "MINUTE" => CurrentMenu::Minute,
                    "SECOND" => CurrentMenu::Second,
                    _ => CurrentMenu::Hour,
                };
                Ok(Instruction::SensingCurrent { menu })
            }
            "sensing_dayssince2000" => Ok(Instruction::SensingDaysSince2000),
            "sensing_username" => Ok(Instruction::SensingUsername),

            "operator_add" => {
                let left = self.compile_input_field(block, "NUM1", blocks)?;
                let right = self.compile_input_field(block, "NUM2", blocks)?;
                Ok(Instruction::OperatorAdd { left, right })
            }
            "operator_subtract" => {
                let left = self.compile_input_field(block, "NUM1", blocks)?;
                let right = self.compile_input_field(block, "NUM2", blocks)?;
                Ok(Instruction::OperatorSubtract { left, right })
            }
            "operator_multiply" => {
                let left = self.compile_input_field(block, "NUM1", blocks)?;
                let right = self.compile_input_field(block, "NUM2", blocks)?;
                Ok(Instruction::OperatorMultiply { left, right })
            }
            "operator_divide" => {
                let left = self.compile_input_field(block, "NUM1", blocks)?;
                let right = self.compile_input_field(block, "NUM2", blocks)?;
                Ok(Instruction::OperatorDivide { left, right })
            }
            "operator_random" => {
                let from = self.compile_input_field(block, "FROM", blocks)?;
                let to = self.compile_input_field(block, "TO", blocks)?;
                Ok(Instruction::OperatorRandom { from, to })
            }
            "operator_gt" => {
                let left = self.compile_input_field(block, "OPERAND1", blocks)?;
                let right = self.compile_input_field(block, "OPERAND2", blocks)?;
                Ok(Instruction::OperatorGreaterThan { left, right })
            }
            "operator_lt" => {
                let left = self.compile_input_field(block, "OPERAND1", blocks)?;
                let right = self.compile_input_field(block, "OPERAND2", blocks)?;
                Ok(Instruction::OperatorLessThan { left, right })
            }
            "operator_equals" => {
                let left = self.compile_input_field(block, "OPERAND1", blocks)?;
                let right = self.compile_input_field(block, "OPERAND2", blocks)?;
                Ok(Instruction::OperatorEquals { left, right })
            }
            "operator_and" => {
                let left = self.compile_input_field(block, "OPERAND1", blocks)?;
                let right = self.compile_input_field(block, "OPERAND2", blocks)?;
                Ok(Instruction::OperatorAnd { left, right })
            }
            "operator_or" => {
                let left = self.compile_input_field(block, "OPERAND1", blocks)?;
                let right = self.compile_input_field(block, "OPERAND2", blocks)?;
                Ok(Instruction::OperatorOr { left, right })
            }
            "operator_not" => {
                let operand = self.compile_input_field(block, "OPERAND", blocks)?;
                Ok(Instruction::OperatorNot { operand })
            }
            "operator_join" => {
                let left = self.compile_input_field(block, "STRING1", blocks)?;
                let right = self.compile_input_field(block, "STRING2", blocks)?;
                Ok(Instruction::OperatorJoin { left, right })
            }
            "operator_letter_of" | "operator_letterof" => {
                let letter = self.compile_input_field(block, "LETTER", blocks)?;
                let string = self.compile_input_field(block, "STRING", blocks)?;
                Ok(Instruction::OperatorLetterOf { letter, string })
            }
            "operator_length" => {
                let string = self.compile_input_field(block, "STRING", blocks)?;
                Ok(Instruction::OperatorLengthOfString { string })
            }
            "operator_contains" => {
                let string = self.compile_input_field(block, "STRING1", blocks)?;
                let contains = self.compile_input_field(block, "STRING2", blocks)?;
                Ok(Instruction::OperatorContains { string, contains })
            }
            "operator_mod" => {
                let left = self.compile_input_field(block, "NUM1", blocks)?;
                let right = self.compile_input_field(block, "NUM2", blocks)?;
                Ok(Instruction::OperatorModulo { left, right })
            }
            "operator_round" => {
                let number = self.compile_input_field(block, "NUM", blocks)?;
                Ok(Instruction::OperatorRound { number })
            }
            "operator_mathop" => {
                let op_str = block.fields.get("OPERATOR")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("abs");
                let op = match op_str {
                    "abs" => MathOp::Abs,
                    "floor" => MathOp::Floor,
                    "ceiling" => MathOp::Ceiling,
                    "sqrt" => MathOp::Sqrt,
                    "sin" => MathOp::Sin,
                    "cos" => MathOp::Cos,
                    "tan" => MathOp::Tan,
                    "asin" => MathOp::Asin,
                    "acos" => MathOp::Acos,
                    "atan" => MathOp::Atan,
                    "ln" => MathOp::Ln,
                    "log" => MathOp::Log,
                    "e ^" => MathOp::EPower,
                    "10 ^" => MathOp::TenPower,
                    _ => MathOp::Abs,
                };
                let number = self.compile_input_field(block, "NUM", blocks)?;
                Ok(Instruction::OperatorMathOp { op, number })
            }

            "data_setvariableto" => {
                let name = get_field_value_as_string(block.fields.get("VARIABLE"));
                let value = self.compile_input_field(block, "VALUE", blocks)?;
                Ok(Instruction::VariableSet { name, value })
            }
            "data_changevariableby" => {
                let name = get_field_value_as_string(block.fields.get("VARIABLE"));
                let value = self.compile_input_field(block, "VALUE", blocks)?;
                Ok(Instruction::VariableChange { name, value })
            }
            "data_showvariable" => {
                let name = get_field_value_as_string(block.fields.get("VARIABLE"));
                Ok(Instruction::VariableShow { name })
            }
            "data_hidevariable" => {
                let name = get_field_value_as_string(block.fields.get("VARIABLE"));
                Ok(Instruction::VariableHide { name })
            }
            "data_variable" => {
                let name = get_field_value_as_string(block.fields.get("VARIABLE"));
                Ok(Instruction::VariableGet { name })
            }
            "data_addtolist" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                let value = self.compile_input_field(block, "ITEM", blocks)?;
                Ok(Instruction::ListAppend { name, value })
            }
            "data_deleteoflist" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                let index = self.compile_input_field(block, "INDEX", blocks)?;
                Ok(Instruction::ListDelete { name, index })
            }
            "data_deletealloflist" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                Ok(Instruction::ListDeleteAll { name })
            }
            "data_insertatlist" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                let index = self.compile_input_field(block, "INDEX", blocks)?;
                let value = self.compile_input_field(block, "ITEM", blocks)?;
                Ok(Instruction::ListInsertAt { name, index, value })
            }
            "data_replaceitemoflist" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                let index = self.compile_input_field(block, "INDEX", blocks)?;
                let value = self.compile_input_field(block, "ITEM", blocks)?;
                Ok(Instruction::ListReplaceAt { name, index, value })
            }
            "data_itemoflist" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                let index = self.compile_input_field(block, "INDEX", blocks)?;
                Ok(Instruction::ListGetItem { name, index })
            }
            "data_lengthoflist" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                Ok(Instruction::ListLength { name })
            }
            "data_listcontainsitem" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                let value = self.compile_input_field(block, "ITEM", blocks)?;
                Ok(Instruction::ListContains { name, value })
            }
            "data_itemnumoflist" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                let value = self.compile_input_field(block, "ITEM", blocks)?;
                Ok(Instruction::ListItemNumOf { name, value })
            }
            "data_showlist" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                Ok(Instruction::ListShow { name })
            }
            "data_hidelist" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                Ok(Instruction::ListHide { name })
            }

            "pen_clear" => Ok(Instruction::PenClear),
            "pen_stamp" => Ok(Instruction::PenStamp),
            "pen_penDown" => Ok(Instruction::PenPenDown),
            "pen_penUp" => Ok(Instruction::PenPenUp),
            "pen_setPenColorToColor" => {
                let color = self.compile_input_field(block, "COLOR", blocks)?;
                Ok(Instruction::PenSetColor { color })
            }
            "pen_changePenColorParamBy" => {
                let param_str = block.fields.get("COLOR_PARAM")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("color");
                let param = PenColorParam::from_str(param_str).unwrap_or(PenColorParam::Color);
                let change = self.compile_input_field(block, "VALUE", blocks)?;
                Ok(Instruction::PenChangeColorParamBy { param, change })
            }
            "pen_setPenColorParamTo" => {
                let param_str = block.fields.get("COLOR_PARAM")
                    .and_then(|f| f.value.as_str())
                    .unwrap_or("color");
                let param = PenColorParam::from_str(param_str).unwrap_or(PenColorParam::Color);
                let value = self.compile_input_field(block, "VALUE", blocks)?;
                Ok(Instruction::PenSetColorParamTo { param, value })
            }
            "pen_setPenSizeTo" => {
                let size = self.compile_input_field(block, "SIZE", blocks)?;
                Ok(Instruction::PenSetSize { size })
            }
            "pen_changePenSizeBy" => {
                let change = self.compile_input_field(block, "SIZE", blocks)?;
                Ok(Instruction::PenChangeSizeBy { change })
            }
            "pen_changePenShadeBy" => {
                let change = self.compile_input_field(block, "SHADE", blocks)?;
                Ok(Instruction::PenChangeShadeBy { change })
            }
            "pen_setPenShadeToNumber" => {
                let shade = self.compile_input_field(block, "SHADE", blocks)?;
                Ok(Instruction::PenSetShade { shade })
            }
            "pen_setPenHueToNumber" => {
                let hue = self.compile_input_field(block, "HUE", blocks)?;
                Ok(Instruction::PenSetPenHueToNumber { hue })
            }
            "pen_changePenHueBy" => {
                let change = self.compile_input_field(block, "HUE", blocks)?;
                Ok(Instruction::PenChangePenHueBy { change })
            }

            "procedures_definition" => Ok(Instruction::Nop),
            "procedures_prototype" => Ok(Instruction::Nop),
            "procedures_call" => {
                let proc_code = block.mutation.as_ref()
                    .and_then(|m| m.proccode.clone())
                    .unwrap_or_default();
                let warp = block.mutation.as_ref()
                    .and_then(|m| m.warp)
                    .unwrap_or(false);
                let args = self.compile_procedure_args(block, blocks)?;
                Ok(Instruction::ProcedureCall { proc_code, args, warp, body: Vec::new() })
            }

            "event_whenflagclicked" => Ok(Instruction::Nop),
            "event_whenkeypressed" => Ok(Instruction::Nop),
            "event_whenbroadcastreceived" => Ok(Instruction::Nop),
            "event_whenbackdropswitchesto" => Ok(Instruction::Nop),
            "event_whengreaterthan" => Ok(Instruction::Nop),
            "event_whenthisspriteclicked" => Ok(Instruction::Nop),
            "event_whenstageclicked" => Ok(Instruction::Nop),
            "event_whentouchingobject" => Ok(Instruction::Nop),
            "control_start_as_clone" => Ok(Instruction::Nop),

            _ => Ok(Instruction::Nop),
        }
    }

    fn compile_input_field(
        &self,
        block: &Sb3Block,
        field_name: &str,
        blocks: &HashMap<String, Sb3Block>,
    ) -> VmResult<CompiledValue> {
        if let Some(input) = block.inputs.get(field_name) {
            if let Some(block_id) = input.get_block_id() {
                if let Some(input_block) = blocks.get(block_id) {
                    if input_block.shadow && input_block.opcode != "procedures_prototype" {
                        return self.compile_shadow_block(input_block);
                    } else if !input_block.shadow {
                        let instr = self.compile_block(input_block, blocks)?;
                        return Ok(CompiledValue::Instruction(Box::new(instr)));
                    }
                }
            }
            if let Some(ref prim) = input.primitive {
                return Ok(primitive_to_compiled_value(prim));
            }
            if let Some(shadow_id) = input.get_shadow_id() {
                if let Some(shadow_block) = blocks.get(shadow_id) {
                    return self.compile_shadow_block(shadow_block);
                }
            }
        }

        if let Some(field) = block.fields.get(field_name) {
            return Ok(CompiledValue::Constant(json_value_to_compiled(&field.value)));
        }

        Ok(CompiledValue::const_num(0.0))
    }

    fn compile_shadow_block(&self, block: &Sb3Block) -> VmResult<CompiledValue> {
        match block.opcode.as_str() {
            "math_number" | "math_positive_number" | "math_whole_number" | "math_integer" => {
                let val = block.fields.get("NUM")
                    .map(|f| &f.value)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Ok(CompiledValue::const_num(val))
            }
            "text" => {
                let val = block.fields.get("TEXT")
                    .map(|f| &f.value)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                Ok(CompiledValue::const_str(&val))
            }
            "colour_picker" => {
                let val = block.fields.get("COLOUR")
                    .map(|f| &f.value)
                    .and_then(|v| v.as_str())
                    .unwrap_or("#000000")
                    .to_string();
                Ok(CompiledValue::const_str(&val))
            }
            "argument_reporter_string_number" | "argument_reporter_boolean" => {
                let name = block.fields.get("VALUE")
                    .map(|f| &f.value)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                Ok(CompiledValue::Variable(name))
            }
            "broadcast_menu" => {
                let val = block.fields.get("BROADCAST_OPTION")
                    .map(|f| &f.value)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                Ok(CompiledValue::const_str(&val))
            }
            "sound_sounds_menu" => {
                let val = block.fields.get("SOUND_MENU")
                    .map(|f| &f.value)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                Ok(CompiledValue::const_str(&val))
            }
            "data_variable" => {
                let name = get_field_value_as_string(block.fields.get("VARIABLE"));
                Ok(CompiledValue::Variable(name))
            }
            "data_listcontents" => {
                let name = get_field_value_as_string(block.fields.get("LIST"));
                Ok(CompiledValue::ListContents(name))
            }
            _ => Ok(CompiledValue::const_num(0.0)),
        }
    }

    fn compile_branch(
        &self,
        block: &Sb3Block,
        branch_index: usize,
        blocks: &HashMap<String, Sb3Block>,
    ) -> VmResult<Vec<Instruction>> {
        let input_name = if branch_index > 1 {
            format!("SUBSTACK{}", branch_index)
        } else {
            "SUBSTACK".to_string()
        };
        if let Some(input) = block.inputs.get(&input_name) {
            if let Some(block_id) = input.get_block_id() {
                return self.compile_block_chain(block_id, blocks);
            }
        }
        Ok(Vec::new())
    }

    fn compile_procedure_args(
        &self,
        block: &Sb3Block,
        blocks: &HashMap<String, Sb3Block>,
    ) -> VmResult<Vec<CompiledValue>> {
        let mut args = Vec::new();

        let arg_names: Vec<String> = block.mutation.as_ref()
            .and_then(|m| m.argumentnames.clone())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        for (i, _name) in arg_names.iter().enumerate() {
            let input_name = if i == 0 {
                "input0".to_string()
            } else {
                format!("input{}", i)
            };

            if let Some(input) = block.inputs.get(&input_name) {
                if let Some(block_id) = input.get_block_id() {
                    if let Some(input_block) = blocks.get(block_id) {
                        if input_block.shadow {
                            args.push(self.compile_shadow_block(input_block)?);
                        } else {
                            let instr = self.compile_block(input_block, blocks)?;
                            args.push(CompiledValue::Instruction(Box::new(instr)));
                        }
                        continue;
                    }
                }
                if let Some(ref prim) = input.primitive {
                    args.push(primitive_to_compiled_value(prim));
                    continue;
                }
            }

            args.push(CompiledValue::const_str(""));
        }

        Ok(args)
    }
}

impl Default for Compiler {
    fn default() -> Self {
        Self::new()
    }
}

fn json_value_to_compiled(val: &serde_json::Value) -> Value {
    match val {
        serde_json::Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                Value::Number(f)
            } else {
                Value::Number(0.0)
            }
        }
        serde_json::Value::String(s) => {
            if let Ok(f) = s.parse::<f64>() {
                Value::Number(f)
            } else {
                Value::String(s.clone())
            }
        }
        serde_json::Value::Bool(b) => Value::Bool(*b),
        _ => Value::Number(0.0),
    }
}
