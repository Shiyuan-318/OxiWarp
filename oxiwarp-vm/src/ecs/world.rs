use crate::ecs::component::{
    Appearance, Scripts, SpriteInfo, Transform, Variables, PenState, SoundEffects,
};
use crate::ecs::entity::{EntityId, EntityManager};
use crate::ecs::sparse_set::SparseSet;

pub struct World {
    entities: EntityManager,
    pub transforms: SparseSet<Transform>,
    pub appearances: SparseSet<Appearance>,
    pub scripts: SparseSet<Scripts>,
    pub variables: SparseSet<Variables>,
    pub sprite_infos: SparseSet<SpriteInfo>,
    pub pen_states: SparseSet<PenState>,
    pub sound_effects: SparseSet<SoundEffects>,
    pending_deletions: Vec<EntityId>,
}

impl World {
    pub fn new() -> Self {
        Self {
            entities: EntityManager::new(),
            transforms: SparseSet::new(),
            appearances: SparseSet::new(),
            scripts: SparseSet::new(),
            variables: SparseSet::new(),
            sprite_infos: SparseSet::new(),
            pen_states: SparseSet::new(),
            sound_effects: SparseSet::new(),
            pending_deletions: Vec::new(),
        }
    }

    pub fn create_entity(&mut self) -> EntityId {
        self.entities.create()
    }

    pub fn destroy_entity(&mut self, id: EntityId) {
        self.pending_deletions.push(id);
    }

    pub fn destroy_entity_immediate(&mut self, id: EntityId) {
        self.entities.destroy(id);
        self.transforms.remove(id);
        self.appearances.remove(id);
        self.scripts.remove(id);
        self.variables.remove(id);
        self.sprite_infos.remove(id);
        self.pen_states.remove(id);
        self.sound_effects.remove(id);
    }

    pub fn flush_deletions(&mut self) {
        let deletions: Vec<EntityId> = self.pending_deletions.drain(..).collect();
        for id in deletions {
            self.destroy_entity_immediate(id);
        }
    }

    pub fn is_alive(&self, id: EntityId) -> bool {
        self.entities.is_alive(id)
    }

    pub fn get_transform(&self, id: EntityId) -> Option<&Transform> {
        self.transforms.get(id)
    }

    pub fn get_transform_mut(&mut self, id: EntityId) -> Option<&mut Transform> {
        self.transforms.get_mut(id)
    }

    pub fn get_appearance(&self, id: EntityId) -> Option<&Appearance> {
        self.appearances.get(id)
    }

    pub fn get_appearance_mut(&mut self, id: EntityId) -> Option<&mut Appearance> {
        self.appearances.get_mut(id)
    }

    pub fn get_scripts(&self, id: EntityId) -> Option<&Scripts> {
        self.scripts.get(id)
    }

    pub fn get_scripts_mut(&mut self, id: EntityId) -> Option<&mut Scripts> {
        self.scripts.get_mut(id)
    }

    pub fn get_variables(&self, id: EntityId) -> Option<&Variables> {
        self.variables.get(id)
    }

    pub fn get_variables_mut(&mut self, id: EntityId) -> Option<&mut Variables> {
        self.variables.get_mut(id)
    }

    pub fn get_sprite_info(&self, id: EntityId) -> Option<&SpriteInfo> {
        self.sprite_infos.get(id)
    }

    pub fn get_sprite_info_mut(&mut self, id: EntityId) -> Option<&mut SpriteInfo> {
        self.sprite_infos.get_mut(id)
    }

    pub fn get_pen_state(&self, id: EntityId) -> Option<&PenState> {
        self.pen_states.get(id)
    }

    pub fn get_pen_state_mut(&mut self, id: EntityId) -> Option<&mut PenState> {
        self.pen_states.get_mut(id)
    }

    pub fn add_pen_state(&mut self, id: EntityId, state: PenState) {
        self.pen_states.insert(id, state);
    }

    pub fn get_sound_effects(&self, id: EntityId) -> Option<&SoundEffects> {
        self.sound_effects.get(id)
    }

    pub fn get_sound_effects_mut(&mut self, id: EntityId) -> Option<&mut SoundEffects> {
        self.sound_effects.get_mut(id)
    }

    pub fn add_sound_effects(&mut self, id: EntityId, effects: SoundEffects) {
        self.sound_effects.insert(id, effects);
    }

    pub fn add_transform(&mut self, id: EntityId, transform: Transform) {
        self.transforms.insert(id, transform);
    }

    pub fn add_appearance(&mut self, id: EntityId, appearance: Appearance) {
        self.appearances.insert(id, appearance);
    }

    pub fn add_scripts(&mut self, id: EntityId, scripts: Scripts) {
        self.scripts.insert(id, scripts);
    }

    pub fn add_variables(&mut self, id: EntityId, variables: Variables) {
        self.variables.insert(id, variables);
    }

    pub fn add_sprite_info(&mut self, id: EntityId, info: SpriteInfo) {
        self.sprite_infos.insert(id, info);
    }

    pub fn iter_entities(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.entities.iter_alive()
    }

    pub fn find_entity_by_name(&self, name: &str) -> Option<EntityId> {
        for id in self.entities.iter_alive() {
            if let Some(info) = self.sprite_infos.get(id) {
                if info.name == name {
                    return Some(id);
                }
            }
        }
        None
    }

    pub fn find_stage(&self) -> Option<EntityId> {
        for id in self.entities.iter_alive() {
            if let Some(info) = self.sprite_infos.get(id) {
                if info.is_stage {
                    return Some(id);
                }
            }
        }
        None
    }

    pub fn entity_count(&self) -> usize {
        self.entities.iter_alive().count()
    }

    pub fn clone_count(&self) -> usize {
        let mut count = 0;
        for id in self.entities.iter_alive() {
            if let Some(info) = self.sprite_infos.get(id) {
                if !info.is_stage && !info.is_original {
                    count += 1;
                }
            }
        }
        count
    }

    pub fn entity_ids(&self) -> Vec<EntityId> {
        self.entities.iter_alive().collect()
    }

    pub fn queue_deletion(&mut self, id: EntityId) {
        self.pending_deletions.push(id);
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}
