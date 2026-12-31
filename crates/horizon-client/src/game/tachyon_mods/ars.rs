//! Server-side Ars Nouveau state. Content remains data-driven and optional.
use super::{Game, Mapping};
use horizon_client::items::ItemStack;
use mod_ars_nouveau::source::{Interaction, Recipes, SourceWorld, handles};
use std::{cell::RefCell, collections::HashMap, sync::Arc};

struct State {
    world: SourceWorld,
    loaded: bool,
}
thread_local! { static WORLDS: RefCell<HashMap<String, State>> = RefCell::new(HashMap::new()); }

fn file(root: &std::path::Path, dimension: &str) -> std::path::PathBuf {
    root.join("tachyon").join(format!(
        "ars-nouveau-{}.json",
        dimension.replace([':', '/'], "_")
    ))
}

impl Game<'_> {
    pub(super) fn ars_active(&self) -> bool {
        self.mods
            .selected
            .iter()
            .any(|p| p.package.manifest.id == "ars_nouveau")
    }

    fn with_ars_world<R>(&self, f: impl FnOnce(&mut SourceWorld) -> R) -> Option<R> {
        if self.remote.is_some() || !self.ars_active() {
            return None;
        }
        let dimension = self.dim.id();
        let root = self.save.root.clone();
        let key = format!("{}::{dimension}", root.to_string_lossy());
        let recipes = self
            .world_tables
            .as_ref()
            .map(|tables| Arc::new(Recipes::from_resolved_files(&tables.files)));
        Some(WORLDS.with_borrow_mut(|worlds| {
            let state = worlds.entry(key).or_insert_with(|| State {
                world: SourceWorld::default(),
                loaded: false,
            });
            if !state.loaded {
                state.loaded = true;
                if let Ok(text) = std::fs::read_to_string(file(&root, dimension)) {
                    if let Ok(world) = serde_json::from_str(&text) {
                        state.world = world;
                    }
                }
            }
            if let Some(recipes) = recipes {
                state.world.set_recipes(recipes);
            }
            f(&mut state.world)
        }))
    }

    fn save_ars_world(&self) {
        let dimension = self.dim.id();
        let root = self.save.root.clone();
        let key = format!("{}::{dimension}", root.to_string_lossy());
        WORLDS.with_borrow(|worlds| {
            let Some(state) = worlds.get(&key) else {
                return;
            };
            let path = file(&root, dimension);
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(text) = serde_json::to_vec_pretty(&state.world) {
                let _ = std::fs::write(path, text);
            }
        });
    }

    /// Advances Source automation on the authoritative server thread. The state
    /// is kept per dimension and survives a save/reload without a JVM.
    pub(super) fn ars_tick_blocks(&mut self) {
        let now = self.world.game_time.max(0) as u64;
        if self.with_ars_world(|world| world.tick(now)).is_some() && now % 20 == 0 {
            self.save_ars_world();
        }
    }

    /// Applies the data-driven interaction surface that can run without a JVM
    /// block entity implementation. Returning true consumes the block-use phase.
    pub(super) fn ars_use_block(&mut self, pos: [i32; 3], block: &str, held: Option<&str>) -> bool {
        if !handles(block) {
            return false;
        }
        let sneaking = self.keys.held(Mapping::Sneak);
        let interaction = self.with_ars_world(|world| {
            if block == "ars_nouveau:creative_source_jar" && held.is_none() {
                world.creative_jar(pos, sneaking);
                return Some(Interaction {
                    consume: false,
                    give: Vec::new(),
                    message: "tachyon.ars.source",
                    source: world.amount(pos),
                    capacity: 1_000_000,
                });
            }
            world.interact(pos, block, held)
        });
        let Some(Some(interaction)) = interaction else {
            return false;
        };
        if interaction.consume {
            self.consume_held();
        }
        for item in interaction.give {
            let stack = ItemStack::new(&item, 1);
            if let Some(rest) = self.add_stack_to_inventory(stack) {
                self.pop_resource(pos, rest);
            }
        }
        self.swing_arm();
        self.save_ars_world();
        true
    }
}
