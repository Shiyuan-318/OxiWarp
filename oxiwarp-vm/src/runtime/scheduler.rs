use crate::ecs::{EntityId, World};
use crate::runtime::thread::VmThread;

pub struct Scheduler {
    pub threads: Vec<VmThread>,
    thread_id_counter: u64,
}

impl Scheduler {
    pub fn new() -> Self {
        Self {
            threads: Vec::new(),
            thread_id_counter: 0,
        }
    }

    pub fn next_thread_id(&mut self) -> u64 {
        self.thread_id_counter += 1;
        self.thread_id_counter
    }

    pub fn start_hats(
        &mut self,
        opcode: &str,
        world: &World,
        match_field: Option<(&str, &str)>,
        filter_entity: Option<EntityId>,
    ) -> Vec<u64> {
        let mut started = Vec::new();

        for entity_id in world.entity_ids() {
            if let Some(filter) = filter_entity {
                if entity_id != filter {
                    continue;
                }
            }

            let scripts = match world.scripts.get(entity_id) {
                Some(s) => s,
                None => continue,
            };

            for compiled in &scripts.compiled {
                let hat = &compiled.hat;
                if hat.opcode != opcode {
                    continue;
                }

                if let Some((field_name, field_value)) = match_field {
                    let hat_value = match field_name {
                        "BROADCAST_OPTION" => hat.message.as_deref().unwrap_or(""),
                        "KEY_OPTION" => hat.key.as_deref().unwrap_or("any"),
                        "BACKDROP" => hat.backdrop.as_deref().unwrap_or(""),
                        _ => "",
                    };
                    if hat_value != field_value && field_value != "any" {
                        continue;
                    }
                }

                let restart_existing = Self::should_restart(opcode);

                if restart_existing {
                    self.threads.retain(|t| {
                        !(t.entity_id == entity_id && t.top_block_id == hat.block_id)
                    });
                } else {
                    let already_running = self.threads.iter().any(|t| {
                        t.entity_id == entity_id && t.top_block_id == hat.block_id
                            && t.status != ThreadStatus::Done
                    });
                    if already_running {
                        continue;
                    }
                }

                let thread_id = self.next_thread_id();
                let thread = VmThread::new(
                    thread_id,
                    entity_id,
                    hat.block_id.clone(),
                    compiled.instructions.clone(),
                );
                self.threads.push(thread);
                started.push(thread_id);
            }
        }

        started
    }

    pub fn green_flag(&mut self, world: &World) {
        self.stop_all();
        self.start_hats("event_whenflagclicked", world, None, None);
    }

    pub fn broadcast(&mut self, message: &str, world: &World) -> Vec<u64> {
        self.start_hats("event_whenbroadcastreceived", world, Some(("BROADCAST_OPTION", message)), None)
    }

    pub fn broadcast_and_wait(
        &mut self,
        message: &str,
        _source_thread_id: u64,
        world: &World,
    ) -> Vec<u64> {
        let started = self.broadcast(message, world);
        started
    }

    pub fn start_clone(&mut self, entity_id: EntityId, world: &World) {
        self.start_hats("control_start_as_clone", world, None, Some(entity_id));
    }

    pub fn when_key_pressed(&mut self, key: &str, world: &World) {
        self.start_hats("event_whenkeypressed", world, Some(("KEY_OPTION", key)), None);
        if key != "any" {
            self.start_hats("event_whenkeypressed", world, Some(("KEY_OPTION", "any")), None);
        }
    }

    pub fn when_backdrop_switches(&mut self, backdrop: &str, world: &World) {
        self.start_hats("event_whenbackdropswitchesto", world, Some(("BACKDROP", backdrop)), None);
    }

    pub fn when_sprite_clicked(&mut self, entity_id: EntityId, world: &World) {
        self.start_hats("event_whenthisspriteclicked", world, None, Some(entity_id));
    }

    pub fn when_stage_clicked(&mut self, world: &World) {
        self.start_hats("event_whenstageclicked", world, None, None);
    }

    pub fn stop_all(&mut self) {
        self.threads.clear();
    }

    pub fn stop_for_target(&mut self, entity_id: EntityId) {
        self.threads.retain(|t| t.entity_id != entity_id);
    }

    pub fn stop_other_threads_for_target(&mut self, entity_id: EntityId, keep_thread_id: u64) {
        self.threads.retain(|t| {
            t.entity_id != entity_id || t.id == keep_thread_id
        });
    }

    pub fn retire_thread(&mut self, thread_id: u64) {
        if let Some(thread) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            thread.status = ThreadStatus::Done;
        }
    }

    pub fn remove_done_threads(&mut self) {
        self.threads.retain(|t| t.status != ThreadStatus::Done);
    }

    pub fn has_active_threads(&self) -> bool {
        self.threads.iter().any(|t| t.status != ThreadStatus::Done)
    }

    pub fn thread_count(&self) -> usize {
        self.threads.len()
    }

    fn should_restart(opcode: &str) -> bool {
        matches!(
            opcode,
            "event_whenflagclicked"
                | "event_whenthisspriteclicked"
                | "event_whenstageclicked"
                | "event_whenbackdropswitchesto"
                | "event_whenbroadcastreceived"
        )
    }
}

use crate::runtime::thread::ThreadStatus;
