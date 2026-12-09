use crate::ecs::{EntityId, World};
use crate::error::{VmError, VmResult};
use crate::value::Value;

pub struct Context<'a> {
    pub entity_id: EntityId,
    pub world: &'a mut World,
    pub call_depth: u32,
    pub max_call_depth: u32,
}

impl<'a> Context<'a> {
    pub fn new(entity_id: EntityId, world: &'a mut World) -> Self {
        Self {
            entity_id,
            world,
            call_depth: 0,
            max_call_depth: 256,
        }
    }

    pub fn get_variable(&self, name: &str) -> Option<&Value> {
        self.world.get_variables(self.entity_id)
            .and_then(|v| v.vars.get(name))
    }

    pub fn set_variable(&mut self, name: &str, value: Value) -> VmResult<()> {
        if let Some(vars) = self.world.get_variables_mut(self.entity_id) {
            vars.vars.insert(name.to_string(), value);
            Ok(())
        } else {
            Err(VmError::EntityNotFound)
        }
    }

    pub fn change_variable(&mut self, name: &str, delta: f64) -> VmResult<()> {
        if let Some(vars) = self.world.get_variables_mut(self.entity_id) {
            let current = vars.vars.get(name)
                .map(|v| v.to_f64())
                .unwrap_or(0.0);
            vars.vars.insert(name.to_string(), Value::Number(current + delta));
            Ok(())
        } else {
            Err(VmError::EntityNotFound)
        }
    }

    pub fn push_call(&mut self) -> VmResult<()> {
        self.call_depth += 1;
        if self.call_depth > self.max_call_depth {
            return Err(VmError::StackOverflow { depth: self.call_depth });
        }
        Ok(())
    }

    pub fn pop_call(&mut self) {
        if self.call_depth > 0 {
            self.call_depth -= 1;
        }
    }

    pub fn get_transform(&self) -> Option<&crate::ecs::component::Transform> {
        self.world.get_transform(self.entity_id)
    }

    pub fn get_transform_mut(&mut self) -> Option<&mut crate::ecs::component::Transform> {
        self.world.get_transform_mut(self.entity_id)
    }

    pub fn get_appearance(&self) -> Option<&crate::ecs::component::Appearance> {
        self.world.get_appearance(self.entity_id)
    }

    pub fn get_appearance_mut(&mut self) -> Option<&mut crate::ecs::component::Appearance> {
        self.world.get_appearance_mut(self.entity_id)
    }

    pub fn get_sprite_info(&self) -> Option<&crate::ecs::component::SpriteInfo> {
        self.world.get_sprite_info(self.entity_id)
    }

    pub fn get_sprite_info_mut(&mut self) -> Option<&mut crate::ecs::component::SpriteInfo> {
        self.world.get_sprite_info_mut(self.entity_id)
    }
}
