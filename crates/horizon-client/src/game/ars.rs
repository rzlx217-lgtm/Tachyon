//! Server-side Ars Nouveau state. Content remains data-driven and optional.
use super::Game;
use mod_ars_nouveau::source::{Recipes, SourceWorld};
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

    /// Advances Source automation on the authoritative server thread. The state
    /// is kept per dimension and survives a save/reload without a JVM.
    pub(super) fn ars_tick_blocks(&mut self) {
        if self.remote.is_some() || !self.ars_active() {
            return;
        }
        let dimension = self.dim.id();
        let root = self.save.root.clone();
        let now = self.world.game_time.max(0) as u64;
        let recipes = self
            .world_tables
            .as_ref()
            .map(|tables| Arc::new(Recipes::from_resolved_files(&tables.files)));
        WORLDS.with_borrow_mut(|worlds| {
            let state = worlds.entry(dimension.to_owned()).or_insert_with(|| State {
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
                if let Some(recipes) = recipes {
                    state.world.set_recipes(recipes);
                }
            }
            state.world.tick(now);
            if now % 20 == 0 {
                let path = file(&root, dimension);
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Ok(text) = serde_json::to_vec_pretty(&state.world) {
                    let _ = std::fs::write(path, text);
                }
            }
        });
    }
}
