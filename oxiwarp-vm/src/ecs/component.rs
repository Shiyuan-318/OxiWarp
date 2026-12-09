use crate::compiler::instruction::Instruction;
use crate::value::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RotationStyle {
    AllAround,
    LeftRight,
    DontRotate,
}

impl RotationStyle {
    pub fn from_str(s: &str) -> Self {
        match s {
            "left-right" => RotationStyle::LeftRight,
            "don't rotate" => RotationStyle::DontRotate,
            _ => RotationStyle::AllAround,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    Color,
    Fisheye,
    Whirl,
    Pixelate,
    Mosaic,
    Brightness,
    Ghost,
}

impl Effect {
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "color" => Some(Effect::Color),
            "fisheye" => Some(Effect::Fisheye),
            "whirl" => Some(Effect::Whirl),
            "pixelate" => Some(Effect::Pixelate),
            "mosaic" => Some(Effect::Mosaic),
            "brightness" => Some(Effect::Brightness),
            "ghost" => Some(Effect::Ghost),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Effects {
    pub color: f64,
    pub fisheye: f64,
    pub whirl: f64,
    pub pixelate: f64,
    pub mosaic: f64,
    pub brightness: f64,
    pub ghost: f64,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            color: 0.0,
            fisheye: 0.0,
            whirl: 0.0,
            pixelate: 0.0,
            mosaic: 0.0,
            brightness: 0.0,
            ghost: 0.0,
        }
    }
}

impl Effects {
    pub fn get(&self, effect: Effect) -> f64 {
        match effect {
            Effect::Color => self.color,
            Effect::Fisheye => self.fisheye,
            Effect::Whirl => self.whirl,
            Effect::Pixelate => self.pixelate,
            Effect::Mosaic => self.mosaic,
            Effect::Brightness => self.brightness,
            Effect::Ghost => self.ghost,
        }
    }

    pub fn set(&mut self, effect: Effect, value: f64) {
        match effect {
            Effect::Color => self.color = value,
            Effect::Fisheye => self.fisheye = value,
            Effect::Whirl => self.whirl = value,
            Effect::Pixelate => self.pixelate = value,
            Effect::Mosaic => self.mosaic = value,
            Effect::Brightness => self.brightness = value,
            Effect::Ghost => self.ghost = value,
        }
    }

    pub fn change(&mut self, effect: Effect, delta: f64) {
        let new_val = self.get(effect) + delta;
        self.set(effect, self.clamp_effect(effect, new_val));
    }

    pub fn clamp_effect(&self, effect: Effect, value: f64) -> f64 {
        match effect {
            Effect::Ghost => value.max(0.0).min(100.0),
            Effect::Brightness => value.max(-100.0).min(100.0),
            _ => value,
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone)]
pub struct SoundEffects {
    pub pitch: f64,
    pub pan: f64,
}

impl Default for SoundEffects {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            pan: 0.0,
        }
    }
}

impl SoundEffects {
    pub fn get(&self, effect: crate::compiler::instruction::SoundEffect) -> f64 {
        match effect {
            crate::compiler::instruction::SoundEffect::Pitch => self.pitch,
            crate::compiler::instruction::SoundEffect::Pan => self.pan,
        }
    }

    pub fn set(&mut self, effect: crate::compiler::instruction::SoundEffect, value: f64) {
        match effect {
            crate::compiler::instruction::SoundEffect::Pitch => self.pitch = value.max(-360.0).min(360.0),
            crate::compiler::instruction::SoundEffect::Pan => self.pan = value.max(-100.0).min(100.0),
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone)]
pub struct Transform {
    pub x: f64,
    pub y: f64,
    pub direction: f64,
    pub size: f64,
    pub rotation_style: RotationStyle,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            direction: 90.0,
            size: 100.0,
            rotation_style: RotationStyle::AllAround,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Appearance {
    pub costume_index: usize,
    pub visible: bool,
    pub layer_order: u32,
    pub effects: Effects,
    pub say_text: Option<String>,
    pub say_type: SayType,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SayType {
    Say,
    Think,
    None,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            costume_index: 0,
            visible: true,
            layer_order: 0,
            effects: Effects::default(),
            say_text: None,
            say_type: SayType::None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HatBlock {
    pub opcode: String,
    pub block_id: String,
    pub message: Option<String>,
    pub key: Option<String>,
    pub backdrop: Option<String>,
    pub when_greater_than: Option<String>,
    pub when_greater_value: Option<f64>,
    pub touching_target: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CompiledScript {
    pub hat: HatBlock,
    pub instructions: Vec<Instruction>,
    pub procedures: HashMap<String, ProcedureDef>,
}

#[derive(Debug, Clone)]
pub struct Scripts {
    pub hat_blocks: Vec<HatBlock>,
    pub compiled: Vec<CompiledScript>,
    pub procedures: HashMap<String, ProcedureDef>,
}

impl Default for Scripts {
    fn default() -> Self {
        Self {
            hat_blocks: Vec::new(),
            compiled: Vec::new(),
            procedures: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcedureDef {
    pub proc_code: String,
    pub argument_names: Vec<String>,
    pub argument_defaults: Vec<Value>,
    pub warp: bool,
    pub body: Vec<Instruction>,
}

#[derive(Debug, Clone)]
pub struct Variables {
    pub vars: HashMap<String, Value>,
    pub lists: HashMap<String, Vec<Value>>,
}

impl Default for Variables {
    fn default() -> Self {
        Self {
            vars: HashMap::new(),
            lists: HashMap::new(),
        }
    }
}

impl Variables {
    pub fn has_var(&self, name: &str) -> bool {
        self.vars.contains_key(name)
    }

    pub fn get_var(&self, name: &str) -> Value {
        self.vars.get(name).cloned().unwrap_or(Value::Number(0.0))
    }

    pub fn set_var(&mut self, name: &str, value: Value) {
        self.vars.insert(name.to_string(), value);
    }

    pub fn change_var(&mut self, name: &str, delta: f64) {
        let current = self.get_var(name).to_f64();
        self.vars.insert(name.to_string(), Value::Number(current + delta));
    }

    pub fn has_list(&self, name: &str) -> bool {
        self.lists.contains_key(name)
    }

    pub fn get_list(&self, name: &str) -> &[Value] {
        self.lists.get(name).map(|l| l.as_slice()).unwrap_or(&[])
    }

    pub fn get_list_mut(&mut self, name: &str) -> Option<&mut Vec<Value>> {
        self.lists.get_mut(name)
    }

    pub fn list_append(&mut self, name: &str, value: Value) {
        if let Some(list) = self.lists.get_mut(name) {
            list.push(value);
        }
    }

    pub fn list_delete(&mut self, name: &str, index: usize) {
        if let Some(list) = self.lists.get_mut(name) {
            if index < list.len() {
                list.remove(index);
            }
        }
    }

    pub fn list_delete_all(&mut self, name: &str) {
        if let Some(list) = self.lists.get_mut(name) {
            list.clear();
        }
    }

    pub fn list_insert(&mut self, name: &str, index: usize, value: Value) {
        if let Some(list) = self.lists.get_mut(name) {
            let idx = if index > list.len() { list.len() } else { index };
            list.insert(idx, value);
        }
    }

    pub fn list_replace(&mut self, name: &str, index: usize, value: Value) {
        if let Some(list) = self.lists.get_mut(name) {
            if index < list.len() {
                list[index] = value;
            }
        }
    }

    pub fn list_get_item(&self, name: &str, index: usize) -> Value {
        self.lists.get(name)
            .and_then(|list| list.get(index))
            .cloned()
            .unwrap_or(Value::String(String::new()))
    }

    pub fn list_length(&self, name: &str) -> usize {
        self.lists.get(name).map(|l| l.len()).unwrap_or(0)
    }

    pub fn list_contains(&self, name: &str, value: &Value) -> bool {
        self.lists.get(name)
            .map(|list| list.iter().any(|item| item.scratch_equals(value)))
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone)]
pub struct CostumeData {
    pub asset_id: String,
    pub name: String,
    pub data_format: String,
    pub rotation_center_x: f64,
    pub rotation_center_y: f64,
}

#[derive(Debug, Clone)]
pub struct SoundData {
    pub asset_id: String,
    pub name: String,
    pub data_format: String,
    pub rate: u32,
    pub sample_count: u32,
}

#[derive(Debug, Clone)]
pub struct SpriteInfo {
    pub name: String,
    pub is_stage: bool,
    pub is_original: bool,
    pub costumes: Vec<CostumeData>,
    pub sounds: Vec<SoundData>,
    pub volume: f64,
    pub draggable: bool,
    pub clone_source: Option<String>,
}

impl Default for SpriteInfo {
    fn default() -> Self {
        Self {
            name: String::new(),
            is_stage: false,
            is_original: true,
            costumes: Vec::new(),
            sounds: Vec::new(),
            volume: 100.0,
            draggable: false,
            clone_source: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoopState {
    pub counter: f64,
    pub index: f64,
    pub is_loop: bool,
}

#[derive(Debug, Clone)]
pub struct GlideState {
    pub start_x: f64,
    pub start_y: f64,
    pub end_x: f64,
    pub end_y: f64,
    pub duration: f64,
    pub start_time: f64,
}

#[derive(Debug, Clone)]
pub struct WaitState {
    pub end_time: f64,
}

#[derive(Debug, Clone)]
pub struct SayForSecsState {
    pub end_time: f64,
    pub usage_id: u64,
}

#[derive(Debug, Clone)]
pub struct BroadcastWaitState {
    pub started_thread_ids: Vec<u64>,
}

#[derive(Debug, Clone)]
pub struct AskState {
    pub question: String,
}

#[derive(Debug, Clone)]
pub struct ForEachState {
    pub variable_name: String,
    pub current: f64,
    pub limit: f64,
}

#[derive(Debug, Clone)]
pub struct BackdropWaitState {
    pub started_thread_ids: Vec<u64>,
}

#[derive(Debug, Clone)]
pub struct PenState {
    pub pen_down: bool,
    pub color: f64,
    pub saturation: f64,
    pub brightness: f64,
    pub transparency: f64,
    pub shade: f64,
    pub size: f64,
}

impl Default for PenState {
    fn default() -> Self {
        Self {
            pen_down: false,
            color: 66.66,
            saturation: 100.0,
            brightness: 100.0,
            transparency: 0.0,
            shade: 50.0,
            size: 1.0,
        }
    }
}

impl PenState {
    pub fn color_rgb(&self) -> (u8, u8, u8) {
        // color is stored in 0-100 range (Scratch 3.0 model)
        let h = wrap_clamp(self.color, 0.0, 100.0) / 100.0;
        let s = clamp(self.saturation, 0.0, 100.0) / 100.0;
        let v = clamp(self.brightness, 0.0, 100.0) / 100.0;
        hsv_to_rgb(h, s, v)
    }

    pub fn color_hex(&self) -> String {
        let (r, g, b) = self.color_rgb();
        format!("#{:02X}{:02X}{:02X}", r, g, b)
    }

    /// Alpha value (0-1) from transparency (0-100, where 0=opaque, 100=transparent)
    pub fn alpha(&self) -> f64 {
        1.0 - (clamp(self.transparency, 0.0, 100.0) / 100.0)
    }

    /// Legacy shade update: recompute HSV from color (hue) and shade using Scratch 2.0 model.
    pub fn legacy_update_pen_color(&mut self) {
        let h = wrap_clamp(self.color, 0.0, 100.0) * 360.0 / 100.0;
        let (mut r, mut g, mut b) = hsv_to_rgb(h, 1.0, 1.0);
        let shade = if self.shade > 100.0 { 200.0 - self.shade } else { self.shade };
        if shade < 50.0 {
            // mix black -> color, factor (10 + shade) / 60
            let f = (10.0 + shade) / 60.0;
            r = mix_u8(0, r, f);
            g = mix_u8(0, g, f);
            b = mix_u8(0, b, f);
        } else {
            // mix color -> white, factor (shade - 50) / 60
            let f = (shade - 50.0) / 60.0;
            r = mix_u8(r, 255, f);
            g = mix_u8(g, 255, f);
            b = mix_u8(b, 255, f);
        }
        let (h2, s2, v2) = rgb_to_hsv(r, g, b);
        self.color = 100.0 * h2 / 360.0;
        self.saturation = 100.0 * s2;
        self.brightness = 100.0 * v2;
    }
}

fn clamp(v: f64, min: f64, max: f64) -> f64 {
    v.max(min).min(max)
}

fn wrap_clamp(v: f64, min: f64, max: f64) -> f64 {
    let range = max - min;
    if range <= 0.0 { return min; }
    let mut result = (v - min) % range;
    if result < 0.0 { result += range; }
    result + min
}

fn mix_u8(a: u8, b: u8, t: f64) -> u8 {
    ((a as f64) * (1.0 - t) + (b as f64) * t).round() as u8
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

    let s = if max == 0.0 { 0.0 } else { delta / max };
    let v = max;

    (h, s, v)
}

fn hsv_to_rgb(h: f64, s: f64, v: f64) -> (u8, u8, u8) {
    if s <= 0.0 {
        let val = (v * 255.0).round() as u8;
        return (val, val, val);
    }
    let hh = if h >= 1.0 { 0.0 } else { h * 6.0 };
    let i = hh.floor() as i32;
    let ff = hh - hh.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * ff);
    let t = v * (1.0 - s * (1.0 - ff));
    let (r, g, b) = match i {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    ((r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}
