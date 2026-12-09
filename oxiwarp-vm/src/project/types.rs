// sb3 project.json uses camelCase field names that match the JSON keys
// directly. Allow them to differ from Rust's snake_case convention.
#![allow(non_snake_case)]

use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct Sb3Project {
    pub targets: Vec<Sb3Target>,
    #[serde(default)]
    pub monitors: Vec<Sb3Monitor>,
    #[serde(default)]
    pub extensions: Vec<String>,
    pub meta: Sb3Meta,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sb3Target {
    pub isStage: bool,
    pub name: String,
    #[serde(default)]
    pub variables: HashMap<String, Sb3VariableValue>,
    #[serde(default)]
    pub lists: HashMap<String, Sb3ListValue>,
    #[serde(default)]
    pub broadcasts: HashMap<String, String>,
    #[serde(default)]
    pub blocks: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub comments: HashMap<String, Sb3Comment>,
    #[serde(default)]
    pub currentCostume: usize,
    #[serde(default)]
    pub costumes: Vec<Sb3Costume>,
    #[serde(default)]
    pub sounds: Vec<Sb3Sound>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default = "default_size")]
    pub size: f64,
    #[serde(default = "default_direction")]
    pub direction: f64,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub layerOrder: u32,
    #[serde(default = "default_volume")]
    pub volume: f64,
    #[serde(default)]
    pub rotationStyle: Option<String>,
    #[serde(default)]
    pub draggable: Option<bool>,
    #[serde(default)]
    pub tempo: Option<f64>,
    #[serde(default)]
    pub videoTransparency: Option<f64>,
    #[serde(default)]
    pub videoState: Option<String>,
    #[serde(default)]
    pub textToSpeechLanguage: Option<String>,
}

fn default_size() -> f64 { 100.0 }
fn default_direction() -> f64 { 90.0 }
fn default_true() -> bool { true }
fn default_volume() -> f64 { 100.0 }

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Sb3VariableValue {
    Tuple(String, serde_json::Value),
    Simple(serde_json::Value),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Sb3ListValue {
    Tuple(String, Vec<serde_json::Value>),
    Simple(Vec<serde_json::Value>),
}

#[derive(Debug, Clone)]
pub struct Sb3Block {
    pub opcode: String,
    pub next: Option<String>,
    pub parent: Option<String>,
    pub inputs: HashMap<String, Sb3Input>,
    pub fields: HashMap<String, Sb3Field>,
    pub topLevel: bool,
    pub shadow: bool,
    pub mutation: Option<Sb3Mutation>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Sb3Input {
    pub shadow_type: u8,
    pub block_id: Option<String>,
    pub shadow_id: Option<String>,
    pub primitive: Option<Sb3Primitive>,
}

#[derive(Debug, Clone)]
pub struct Sb3Primitive {
    pub prim_type: u8,
    pub value: serde_json::Value,
    pub id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Sb3Field {
    pub value: serde_json::Value,
    pub id: Option<String>,
}

impl Sb3Block {
    pub fn from_json_value(value: &serde_json::Value) -> Option<Self> {
        if value.is_array() {
            return None;
        }
        let obj = value.as_object()?;

        let opcode = obj.get("opcode")?.as_str()?.to_string();
        let next = obj.get("next").and_then(|v| {
            if v.is_null() { None } else { v.as_str().map(|s| s.to_string()) }
        });
        let parent = obj.get("parent").and_then(|v| {
            if v.is_null() { None } else { v.as_str().map(|s| s.to_string()) }
        });
        let topLevel = obj.get("topLevel").and_then(|v| v.as_bool()).unwrap_or(false);
        let shadow = obj.get("shadow").and_then(|v| v.as_bool()).unwrap_or(false);
        let comment = obj.get("comment").and_then(|v| {
            if v.is_null() { None } else { v.as_str().map(|s| s.to_string()) }
        });

        let mutation = obj.get("mutation").and_then(|m| {
            Some(Sb3Mutation {
                proccode: m.get("proccode").and_then(|v| v.as_str().map(|s| s.to_string())),
                argumentdefaults: m.get("argumentdefaults").and_then(|v| v.as_str().map(|s| s.to_string())),
                argumentnames: m.get("argumentnames").and_then(|v| v.as_str().map(|s| s.to_string())),
                argumentvars: m.get("argumentvars").and_then(|v| v.as_str().map(|s| s.to_string())),
                warp: m.get("warp").and_then(|v| parse_warp(v)),
                returns: m.get("returns").and_then(|v| v.as_str().map(|s| s.to_string())),
                tag_name: m.get("tagName").and_then(|v| v.as_str().map(|s| s.to_string())),
                children: m.get("children").and_then(|v| v.as_str().map(|s| s.to_string())),
            })
        });

        let inputs = obj.get("inputs")
            .and_then(|v| v.as_object())
            .map(|obj| {
                let mut map = HashMap::new();
                for (key, val) in obj {
                    if let Some(input) = Sb3Input::from_json_value(val) {
                        map.insert(key.clone(), input);
                    }
                }
                map
            })
            .unwrap_or_default();

        let fields = obj.get("fields")
            .and_then(|v| v.as_object())
            .map(|obj| {
                let mut map = HashMap::new();
                for (key, val) in obj {
                    if let Some(field) = Sb3Field::from_json_value(val) {
                        map.insert(key.clone(), field);
                    }
                }
                map
            })
            .unwrap_or_default();

        Some(Sb3Block {
            opcode,
            next,
            parent,
            inputs,
            fields,
            topLevel,
            shadow,
            mutation,
            comment,
        })
    }
}

impl Sb3Input {
    pub fn from_json_value(value: &serde_json::Value) -> Option<Self> {
        let arr = value.as_array()?;
        if arr.len() < 2 {
            return None;
        }

        let shadow_type = arr[0].as_u64()? as u8;

        let second = &arr[1];
        let (block_id, primitive) = if second.is_string() {
            (Some(second.as_str()?.to_string()), None)
        } else if second.is_array() {
            let prim_arr = second.as_array()?;
            if prim_arr.len() >= 2 {
                let prim_type = prim_arr[0].as_u64()? as u8;
                let prim_value = prim_arr[1].clone();
                let prim_id = prim_arr.get(2).and_then(|v| v.as_str().map(|s| s.to_string()));
                (None, Some(Sb3Primitive { prim_type, value: prim_value, id: prim_id }))
            } else {
                (None, None)
            }
        } else if second.is_number() {
            (None, None)
        } else {
            (None, None)
        };

        let shadow_id = if arr.len() >= 3 {
            arr[2].as_str().map(|s| s.to_string())
        } else {
            None
        };

        Some(Sb3Input {
            shadow_type,
            block_id,
            shadow_id,
            primitive,
        })
    }

    pub fn get_block_id(&self) -> Option<&str> {
        self.block_id.as_deref()
    }

    pub fn get_shadow_id(&self) -> Option<&str> {
        self.shadow_id.as_deref()
    }
}

impl Sb3Field {
    pub fn from_json_value(value: &serde_json::Value) -> Option<Self> {
        let arr = value.as_array()?;
        if arr.is_empty() {
            return None;
        }
        let field_value = arr[0].clone();
        let field_id = arr.get(1).and_then(|v| {
            if v.is_null() { None } else { v.as_str().map(|s| s.to_string()) }
        });
        Some(Sb3Field {
            value: field_value,
            id: field_id,
        })
    }
}

fn parse_warp(v: &serde_json::Value) -> Option<bool> {
    match v {
        serde_json::Value::Bool(b) => Some(*b),
        serde_json::Value::String(s) => Some(s == "true"),
        serde_json::Value::Number(n) => Some(n.as_f64().map_or(false, |f| f != 0.0)),
        _ => None,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sb3Mutation {
    #[serde(default)]
    pub proccode: Option<String>,
    #[serde(default)]
    pub argumentdefaults: Option<String>,
    #[serde(default)]
    pub argumentnames: Option<String>,
    #[serde(default)]
    pub argumentvars: Option<String>,
    #[serde(default)]
    pub warp: Option<bool>,
    #[serde(default)]
    pub returns: Option<String>,
    #[serde(rename = "tagName")]
    #[serde(default)]
    pub tag_name: Option<String>,
    #[serde(default)]
    pub children: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sb3Comment {
    #[serde(default)]
    pub blockId: Option<String>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub minimized: bool,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sb3Costume {
    #[serde(default)]
    pub assetId: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub dataFormat: String,
    #[serde(default)]
    pub rotationCenterX: f64,
    #[serde(default)]
    pub rotationCenterY: f64,
    #[serde(default)]
    pub md5ext: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sb3Sound {
    #[serde(default)]
    pub assetId: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub dataFormat: String,
    #[serde(default)]
    pub rate: u32,
    #[serde(default)]
    pub sampleCount: u32,
    #[serde(default)]
    pub md5ext: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sb3Monitor {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub opcode: String,
    #[serde(default)]
    pub params: HashMap<String, String>,
    #[serde(default)]
    pub spriteName: Option<String>,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub sliderMin: f64,
    #[serde(default)]
    pub sliderMax: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sb3Meta {
    #[serde(default)]
    pub semver: String,
    #[serde(default)]
    pub vm: String,
    #[serde(default)]
    pub agent: String,
}

impl Default for Sb3Meta {
    fn default() -> Self {
        Self {
            semver: "3.0.0".to_string(),
            vm: "0.2.0".to_string(),
            agent: String::new(),
        }
    }
}
