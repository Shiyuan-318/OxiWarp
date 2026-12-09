use crate::runtime::Runtime;
use wasm_bindgen::prelude::*;
use std::panic::catch_unwind;
use std::panic::AssertUnwindSafe;

#[wasm_bindgen]
pub struct JsRuntime {
    runtime: Runtime,
    #[allow(dead_code)]
    panic_hook_set: bool,
}

fn log_to_js(msg: &str) {
    web_sys::console::log_1(&JsValue::from_str(msg));
}

fn ensure_panic_hook() {
    std::sync::Once::new().call_once(|| {
        console_error_panic_hook::set_once();
    });
}

#[wasm_bindgen]
impl JsRuntime {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        ensure_panic_hook();
        Self {
            runtime: Runtime::new(),
            panic_hook_set: true,
        }
    }

    pub fn start(&mut self) {
        let result = catch_unwind(AssertUnwindSafe(|| {
            self.runtime.green_flag();
        }));
        if result.is_err() {
            log_to_js("[OxiWarp] PANIC in start()");
        }
    }

    pub fn stop_all(&mut self) {
        let result = catch_unwind(AssertUnwindSafe(|| {
            self.runtime.stop_all();
        }));
        if result.is_err() {
            log_to_js("[OxiWarp] PANIC in stop_all()");
        }
    }

    pub fn step(&mut self) -> bool {
        let result = catch_unwind(AssertUnwindSafe(|| {
            self.runtime.step()
        }));
        match result {
            Ok(has_threads) => has_threads,
            Err(_) => {
                log_to_js("[OxiWarp] PANIC in step() - recovered");
                false
            }
        }
    }

    pub fn load_project(&mut self, data: &[u8]) -> Result<(), JsValue> {
        let data_owned = data.to_vec();
        let result = catch_unwind(AssertUnwindSafe(|| {
            self.runtime.load_project(&data_owned)
        }));
        match result {
            Ok(inner) => inner,
            Err(_) => Err(JsValue::from_str("PANIC during project loading")),
        }
    }

    pub fn set_on_broadcast(&mut self, callback: js_sys::Function) {
        self.runtime.on_broadcast_cb = Some(callback);
    }

    pub fn set_on_target_changed(&mut self, callback: js_sys::Function) {
        self.runtime.on_target_changed_cb = Some(callback);
    }

    pub fn set_on_pen_command(&mut self, callback: js_sys::Function) {
        self.runtime.on_pen_command_cb = Some(callback);
    }

    pub fn set_on_sound_command(&mut self, callback: js_sys::Function) {
        self.runtime.on_sound_command_cb = Some(callback);
    }

    pub fn set_on_monitor_command(&mut self, callback: js_sys::Function) {
        self.runtime.on_monitor_command_cb = Some(callback);
    }

    pub fn submit_answer(&mut self, answer: &str) {
        self.runtime.submit_answer(answer);
    }

    pub fn set_on_touching_color_callback(&mut self, cb: js_sys::Function) {
        self.runtime.on_touching_color_cb = Some(cb);
    }

    pub fn get_sprite_transform(&self, entity_idx: usize) -> Result<JsValue, JsValue> {
        let ids = self.runtime.world.entity_ids();
        match ids.get(entity_idx) {
            Some(entity_id) => {
                match self.runtime.world.transforms.get(*entity_id) {
                    Some(transform) => {
                        let obj = js_sys::Object::new();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("x"), &JsValue::from_f64(transform.x))?;
                        js_sys::Reflect::set(&obj, &JsValue::from_str("y"), &JsValue::from_f64(transform.y))?;
                        js_sys::Reflect::set(&obj, &JsValue::from_str("direction"), &JsValue::from_f64(transform.direction))?;
                        js_sys::Reflect::set(&obj, &JsValue::from_str("size"), &JsValue::from_f64(transform.size))?;
                        Ok(obj.into())
                    }
                    None => Err(JsValue::from_str("Transform not found")),
                }
            }
            None => Err(JsValue::from_str("Entity index out of bounds")),
        }
    }

    pub fn set_sprite_xy(&mut self, entity_idx: usize, x: f64, y: f64) -> Result<(), JsValue> {
        let ids = self.runtime.world.entity_ids();
        match ids.get(entity_idx) {
            Some(entity_id) => {
                match self.runtime.world.transforms.get_mut(*entity_id) {
                    Some(transform) => {
                        transform.x = x;
                        transform.y = y;
                        Ok(())
                    }
                    None => Err(JsValue::from_str("Transform not found")),
                }
            }
            None => Err(JsValue::from_str("Entity index out of bounds")),
        }
    }

    pub fn get_sprite_appearance(&self, entity_idx: usize) -> Result<JsValue, JsValue> {
        let ids = self.runtime.world.entity_ids();
        match ids.get(entity_idx) {
            Some(entity_id) => {
                match self.runtime.world.appearances.get(*entity_id) {
                    Some(appearance) => {
                        let obj = js_sys::Object::new();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("costumeIndex"), &JsValue::from_f64(appearance.costume_index as f64))?;
                        js_sys::Reflect::set(&obj, &JsValue::from_str("visible"), &JsValue::from_bool(appearance.visible))?;
                        let say_val = match &appearance.say_text {
                            Some(text) => JsValue::from_str(text),
                            None => JsValue::NULL,
                        };
                        js_sys::Reflect::set(&obj, &JsValue::from_str("sayText"), &say_val)?;

                        let effects_obj = js_sys::Object::new();
                        js_sys::Reflect::set(&effects_obj, &JsValue::from_str("color"), &JsValue::from_f64(appearance.effects.color))?;
                        js_sys::Reflect::set(&effects_obj, &JsValue::from_str("fisheye"), &JsValue::from_f64(appearance.effects.fisheye))?;
                        js_sys::Reflect::set(&effects_obj, &JsValue::from_str("whirl"), &JsValue::from_f64(appearance.effects.whirl))?;
                        js_sys::Reflect::set(&effects_obj, &JsValue::from_str("pixelate"), &JsValue::from_f64(appearance.effects.pixelate))?;
                        js_sys::Reflect::set(&effects_obj, &JsValue::from_str("mosaic"), &JsValue::from_f64(appearance.effects.mosaic))?;
                        js_sys::Reflect::set(&effects_obj, &JsValue::from_str("brightness"), &JsValue::from_f64(appearance.effects.brightness))?;
                        js_sys::Reflect::set(&effects_obj, &JsValue::from_str("ghost"), &JsValue::from_f64(appearance.effects.ghost))?;
                        js_sys::Reflect::set(&obj, &JsValue::from_str("effects"), &effects_obj.into())?;

                        Ok(obj.into())
                    }
                    None => Err(JsValue::from_str("Appearance not found")),
                }
            }
            None => Err(JsValue::from_str("Entity index out of bounds")),
        }
    }

    pub fn post_io_data(&mut self, device: &str, data: &JsValue) {
        self.runtime.post_io_data(device, data);
    }

    pub fn set_turbo_mode(&mut self, turbo: bool) {
        self.runtime.set_turbo_mode(turbo);
    }

    pub fn get_all_sprites(&self) -> JsValue {
        let arr = js_sys::Array::new();
        let ids = self.runtime.world.entity_ids();
        for (_idx, entity_id) in ids.iter().enumerate() {
            let obj = js_sys::Object::new();
            if let Some(info) = self.runtime.world.sprite_infos.get(*entity_id) {
                js_sys::Reflect::set(&obj, &JsValue::from_str("name"), &JsValue::from_str(&info.name)).ok();
                js_sys::Reflect::set(&obj, &JsValue::from_str("isStage"), &JsValue::from_bool(info.is_stage)).ok();
            }
            if let Some(transform) = self.runtime.world.transforms.get(*entity_id) {
                js_sys::Reflect::set(&obj, &JsValue::from_str("x"), &JsValue::from_f64(transform.x)).ok();
                js_sys::Reflect::set(&obj, &JsValue::from_str("y"), &JsValue::from_f64(transform.y)).ok();
                js_sys::Reflect::set(&obj, &JsValue::from_str("direction"), &JsValue::from_f64(transform.direction)).ok();
            }
            if let Some(appearance) = self.runtime.world.appearances.get(*entity_id) {
                js_sys::Reflect::set(&obj, &JsValue::from_str("visible"), &JsValue::from_bool(appearance.visible)).ok();
            }
            arr.push(&obj.into());
        }
        arr.into()
    }

    pub fn entity_count(&self) -> usize {
        self.runtime.entity_count()
    }

    pub fn entity_ids(&self) -> Vec<u64> {
        let ids = self.runtime.world.entity_ids();
        ids.iter().map(|id| id.into_raw_parts().0 as u64).collect()
    }

    pub fn entity_names(&self) -> Vec<String> {
        let ids = self.runtime.world.entity_ids();
        ids.iter().map(|id| {
            self.runtime.world.sprite_infos.get(*id)
                .map(|info| info.name.clone())
                .unwrap_or_default()
        }).collect()
    }

    pub fn thread_count(&self) -> usize {
        self.runtime.thread_count()
    }

    pub fn on_sprite_clicked(&mut self, entity_idx: usize) {
        let ids = self.runtime.world.entity_ids();
        if let Some(entity_id) = ids.get(entity_idx) {
            let entity_id = *entity_id;
            self.runtime.scheduler.when_sprite_clicked(entity_id, &self.runtime.world);
        }
    }

    pub fn on_stage_clicked(&mut self) {
        self.runtime.scheduler.when_stage_clicked(&self.runtime.world);
    }

    pub fn get_variable(&self, entity_idx: usize, name: &str) -> Result<JsValue, JsValue> {
        match self.runtime.get_variable(entity_idx, name) {
            Some(val) => {
                match val {
                    crate::value::Value::Number(n) => Ok(JsValue::from_f64(n)),
                    crate::value::Value::String(s) => Ok(JsValue::from_str(&s)),
                    crate::value::Value::Bool(b) => Ok(JsValue::from_bool(b)),
                    _ => Ok(JsValue::NULL),
                }
            }
            None => Err(JsValue::from_str("Entity not found")),
        }
    }

    pub fn set_variable(&mut self, entity_idx: usize, name: &str, value: &str) -> Result<(), JsValue> {
        self.runtime.set_variable(entity_idx, name, value)
            .ok_or_else(|| JsValue::from_str("Entity not found"))
    }

    #[wasm_bindgen(js_name = debugInfo)]
    pub fn debug_info(&self) -> String {
        format!(
            "entities={}, threads={}, running={}",
            self.runtime.entity_count(),
            self.runtime.thread_count(),
            self.runtime.running,
        )
    }

    #[wasm_bindgen(js_name = dumpVariables)]
    pub fn dump_variables(&self) -> String {
        let mut result = String::new();
        for entity_id in self.runtime.world.entity_ids() {
            if let Some(info) = self.runtime.world.sprite_infos.get(entity_id) {
                let name = &info.name;
                let is_stage = info.is_stage;
                result.push_str(&format!("[Entity {:?} {}{}] ", entity_id, if is_stage { "STAGE " } else { "" }, name));
                if let Some(vars) = self.runtime.world.variables.get(entity_id) {
                    result.push_str("vars: ");
                    for (var_name, var_val) in &vars.vars {
                        result.push_str(&format!("'{}'={:?}; ", var_name, var_val));
                    }
                    result.push_str("lists: ");
                    for (list_name, list_val) in &vars.lists {
                        result.push_str(&format!("'{}'=[{:?}]; ", list_name, list_val));
                    }
                } else {
                    result.push_str("(no variables)");
                }
                result.push('\n');
            }
        }
        result
    }

    #[wasm_bindgen(js_name = testVariableLookup)]
    pub fn test_variable_lookup(&self, entity_idx: usize, var_name: &str) -> String {
        let ids = self.runtime.world.entity_ids();
        match ids.get(entity_idx) {
            Some(entity_id) => {
                let val = self.runtime.lookup_variable(*entity_id, var_name);
                format!("Lookup '{}' on entity {:?}: {:?}", var_name, entity_id, val)
            }
            None => format!("Entity index {} not found", entity_idx),
        }
    }

    #[wasm_bindgen(js_name = getAllVariables)]
    pub fn get_all_variables(&self) -> JsValue {
        let arr = js_sys::Array::new();
        let ids = self.runtime.world.entity_ids();
        for (entity_idx, entity_id) in ids.iter().enumerate() {
            if let Some(info) = self.runtime.world.sprite_infos.get(*entity_id) {
                if let Some(vars) = self.runtime.world.variables.get(*entity_id) {
                    for (var_name, var_val) in &vars.vars {
                        let obj = js_sys::Object::new();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("entityIdx"), &JsValue::from_f64(entity_idx as f64)).ok();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("entityName"), &JsValue::from_str(&info.name)).ok();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("isStage"), &JsValue::from_bool(info.is_stage)).ok();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("varName"), &JsValue::from_str(var_name)).ok();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("isList"), &JsValue::from_bool(false)).ok();
                        let val_js = match var_val {
                            crate::value::Value::Number(n) => JsValue::from_f64(*n),
                            crate::value::Value::String(s) => JsValue::from_str(s),
                            crate::value::Value::Bool(b) => JsValue::from_bool(*b),
                            _ => JsValue::NULL,
                        };
                        js_sys::Reflect::set(&obj, &JsValue::from_str("value"), &val_js).ok();
                        arr.push(&obj.into());
                    }
                    for (list_name, list_val) in &vars.lists {
                        let obj = js_sys::Object::new();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("entityIdx"), &JsValue::from_f64(entity_idx as f64)).ok();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("entityName"), &JsValue::from_str(&info.name)).ok();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("isStage"), &JsValue::from_bool(info.is_stage)).ok();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("varName"), &JsValue::from_str(list_name)).ok();
                        js_sys::Reflect::set(&obj, &JsValue::from_str("isList"), &JsValue::from_bool(true)).ok();
                        let list_arr = js_sys::Array::new();
                        for item in list_val {
                            let item_js = match item {
                                crate::value::Value::Number(n) => JsValue::from_f64(*n),
                                crate::value::Value::String(s) => JsValue::from_str(s),
                                crate::value::Value::Bool(b) => JsValue::from_bool(*b),
                                _ => JsValue::NULL,
                            };
                            list_arr.push(&item_js);
                        }
                        js_sys::Reflect::set(&obj, &JsValue::from_str("value"), &list_arr.into()).ok();
                        arr.push(&obj.into());
                    }
                }
            }
        }
        arr.into()
    }
}

impl Default for JsRuntime {
    fn default() -> Self {
        Self::new()
    }
}
