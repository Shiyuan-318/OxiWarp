pub type EntityId = generational_arena::Index;

#[derive(Debug, Clone)]
pub struct EntityData {
    pub generation: u64,
    pub is_alive: bool,
}

pub struct EntityManager {
    arena: generational_arena::Arena<EntityData>,
}

impl EntityManager {
    pub fn new() -> Self {
        Self {
            arena: generational_arena::Arena::new(),
        }
    }

    pub fn create(&mut self) -> EntityId {
        self.arena.insert(EntityData {
            generation: 0,
            is_alive: true,
        })
    }

    pub fn is_alive(&self, id: EntityId) -> bool {
        self.arena.get(id).map_or(false, |data| data.is_alive)
    }

    pub fn destroy(&mut self, id: EntityId) {
        if let Some(data) = self.arena.get_mut(id) {
            data.is_alive = false;
        }
    }

    pub fn iter_alive(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.arena.iter().filter_map(|(id, data)| {
            if data.is_alive {
                Some(id)
            } else {
                None
            }
        })
    }
}

impl Default for EntityManager {
    fn default() -> Self {
        Self::new()
    }
}
