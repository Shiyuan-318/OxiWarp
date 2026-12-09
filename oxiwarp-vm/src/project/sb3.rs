use crate::compiler::compiler::Compiler;
use crate::ecs::*;
use crate::error::{VmError, VmResult};
use crate::project::{Sb3Block, Sb3Project, Sb3VariableValue, Sb3ListValue, Sb3Primitive};
use crate::runtime::runtime::Runtime;
use crate::value::Value;

const MATH_NUM_PRIMITIVE: u8 = 4;
const POSITIVE_NUM_PRIMITIVE: u8 = 5;
const WHOLE_NUM_PRIMITIVE: u8 = 6;
const INTEGER_NUM_PRIMITIVE: u8 = 7;
const ANGLE_NUM_PRIMITIVE: u8 = 8;
const COLOR_PRIMITIVE: u8 = 9;
const TEXT_PRIMITIVE: u8 = 10;
const BROADCAST_PRIMITIVE: u8 = 11;
const VAR_PRIMITIVE: u8 = 12;
const LIST_PRIMITIVE: u8 = 13;

pub fn parse_project(json: &str) -> VmResult<Sb3Project> {
    serde_json::from_str(json).map_err(|e| VmError::ProjectLoadError(format!("JSON解析失败: {}", e)))
}

pub fn load_project_into_runtime(project: Sb3Project, runtime: &mut Runtime) -> VmResult<()> {
    runtime.stop_all();
    runtime.world = World::new();
    runtime.clone_count = 0;

    for target in &project.targets {
        let entity_id = runtime.world.create_entity();

        let rotation_style = target.rotationStyle
            .as_deref()
            .map(RotationStyle::from_str)
            .unwrap_or(RotationStyle::AllAround);

        runtime.world.transforms.insert(entity_id, Transform {
            x: target.x,
            y: target.y,
            direction: target.direction,
            size: target.size,
            rotation_style,
        });

        runtime.world.appearances.insert(entity_id, Appearance {
            costume_index: target.currentCostume,
            visible: target.visible,
            layer_order: target.layerOrder,
            effects: Effects::default(),
            say_text: None,
            say_type: SayType::None,
        });

        let mut vars = std::collections::HashMap::new();
        for (_var_id, var_val) in &target.variables {
            match var_val {
                Sb3VariableValue::Tuple(name, val) => {
                    vars.insert(name.clone(), json_value_to_scratch_value(val));
                }
                Sb3VariableValue::Simple(val) => {
                    vars.insert(format!("var_{}", vars.len()), json_value_to_scratch_value(val));
                }
            }
        }

        let mut lists = std::collections::HashMap::new();
        for (_, list_val) in &target.lists {
            match list_val {
                Sb3ListValue::Tuple(name, items) => {
                    let values: Vec<Value> = items.iter().map(json_value_to_scratch_value).collect();
                    lists.insert(name.clone(), values);
                }
                Sb3ListValue::Simple(items) => {
                    let values: Vec<Value> = items.iter().map(json_value_to_scratch_value).collect();
                    lists.insert(format!("list_{}", lists.len()), values);
                }
            }
        }

        runtime.world.variables.insert(entity_id, Variables { vars, lists });

        let costumes: Vec<CostumeData> = target.costumes.iter().map(|c| CostumeData {
            asset_id: c.assetId.clone(),
            name: c.name.clone(),
            data_format: c.dataFormat.clone(),
            rotation_center_x: c.rotationCenterX,
            rotation_center_y: c.rotationCenterY,
        }).collect();

        let sounds: Vec<SoundData> = target.sounds.iter().map(|s| SoundData {
            asset_id: s.assetId.clone(),
            name: s.name.clone(),
            data_format: s.dataFormat.clone(),
            rate: s.rate,
            sample_count: s.sampleCount,
        }).collect();

        runtime.world.sprite_infos.insert(entity_id, SpriteInfo {
            name: target.name.clone(),
            is_stage: target.isStage,
            is_original: true,
            costumes,
            sounds,
            volume: target.volume,
            draggable: target.draggable.unwrap_or(false),
            clone_source: None,
        });

        runtime.world.add_pen_state(entity_id, PenState::default());
        runtime.world.add_sound_effects(entity_id, SoundEffects::default());

        let blocks: std::collections::HashMap<String, Sb3Block> = target.blocks.iter()
            .filter_map(|(id, val)| {
                Sb3Block::from_json_value(val).map(|b| (id.clone(), b))
            })
            .collect();

        let compiler = Compiler::new();
        let compiled_scripts = compiler.compile_target_with_blocks(target, &blocks)?;

        let mut hat_blocks = Vec::new();
        let mut all_procedures: std::collections::HashMap<String, crate::ecs::ProcedureDef> = HashMap::new();
        for script in &compiled_scripts {
            hat_blocks.push(script.hat.clone());
            for (key, proc_def) in &script.procedures {
                all_procedures.entry(key.clone()).or_insert_with(|| proc_def.clone());
            }
        }

        runtime.world.scripts.insert(entity_id, Scripts {
            hat_blocks,
            compiled: compiled_scripts,
            procedures: all_procedures,
        });
    }

    Ok(())
}

fn json_value_to_scratch_value(val: &serde_json::Value) -> Value {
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
        serde_json::Value::Array(arr) => {
            let values: Vec<Value> = arr.iter().map(json_value_to_scratch_value).collect();
            Value::List(values)
        }
        _ => Value::Number(0.0),
    }
}

pub fn primitive_to_compiled_value(prim: &Sb3Primitive) -> crate::compiler::instruction::CompiledValue {
    use crate::compiler::instruction::CompiledValue;
    match prim.prim_type {
        MATH_NUM_PRIMITIVE | POSITIVE_NUM_PRIMITIVE | WHOLE_NUM_PRIMITIVE |
        INTEGER_NUM_PRIMITIVE | ANGLE_NUM_PRIMITIVE => {
            let n = prim.value.as_str()
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or_else(|| prim.value.as_f64().unwrap_or(0.0));
            CompiledValue::const_num(n)
        }
        TEXT_PRIMITIVE => {
            let s = prim.value.as_str().unwrap_or("").to_string();
            CompiledValue::const_str(&s)
        }
        COLOR_PRIMITIVE => {
            let s = prim.value.as_str().unwrap_or("#000000").to_string();
            CompiledValue::const_str(&s)
        }
        BROADCAST_PRIMITIVE => {
            let s = prim.value.as_str().unwrap_or("").to_string();
            CompiledValue::const_str(&s)
        }
        VAR_PRIMITIVE => {
            let name = prim.value.as_str().unwrap_or("").to_string();
            CompiledValue::Variable(name)
        }
        LIST_PRIMITIVE => {
            let name = prim.value.as_str().unwrap_or("").to_string();
            CompiledValue::Variable(name)
        }
        _ => CompiledValue::const_num(0.0),
    }
}

use std::collections::HashMap;
