//! Server-side Ars Nouveau state. Content remains data-driven and optional.
use super::{Game, Mapping};
use horizon_client::items::ItemStack;
use mod_ars_nouveau::source::{Interaction, Recipes, SourceWorld, handles};
use std::{cell::RefCell, collections::HashMap, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq)]
struct BlockChange {
    dimension: String,
    pos: [i32; 3],
    old: String,
    new: String,
}

thread_local! {
    static BLOCK_CHANGES: RefCell<Vec<BlockChange>> = RefCell::new(Vec::new());
}

/// Queues authoritative block writes for the Ars state bridge. The write hook
/// runs on `GameLevel`, while the Ars state is owned by `Game`, so dispatch is
/// completed at the next server tick on the same thread.
#[inline]
pub(crate) fn queue_block_change(dimension: &str, pos: [i32; 3], old: &str, new: &str) {
    if !old.starts_with("ars_nouveau:") && !new.starts_with("ars_nouveau:") {
        return;
    }
    BLOCK_CHANGES.with_borrow_mut(|changes| {
        changes.push(BlockChange {
            dimension: dimension.to_owned(),
            pos,
            old: old.to_owned(),
            new: new.to_owned(),
        });
    });
}

fn take_block_changes(dimension: &str) -> Vec<BlockChange> {
    BLOCK_CHANGES.with_borrow_mut(|changes| {
        let mut matching = Vec::new();
        let mut pending = Vec::with_capacity(changes.len());
        for change in changes.drain(..) {
            if change.dimension == dimension {
                matching.push(change);
            } else {
                pending.push(change);
            }
        }
        *changes = pending;
        matching
    })
}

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
        if !self.ars_active() {
            BLOCK_CHANGES.with_borrow_mut(Vec::clear);
            return;
        }
        let dimension = self.dim.id().to_owned();
        let mut changed = false;
        for change in take_block_changes(&dimension) {
            if handles(&change.old) && change.old != change.new {
                let drops = self
                    .with_ars_world(|world| world.remove(change.pos))
                    .unwrap_or_default();
                for item in drops {
                    let stack = ItemStack::new(&item, 1);
                    if let Some(rest) = self.add_stack_to_inventory(stack) {
                        self.pop_resource(change.pos, rest);
                    }
                }
                changed = true;
            }
            if handles(&change.new)
                && (!handles(&change.old) || change.old != change.new)
                && self
                    .with_ars_world(|world| world.place(change.pos, &change.new))
                    .unwrap_or(false)
            {
                changed = true;
            }
        }
        let now = self.world.game_time.max(0) as u64;
        if self.with_ars_world(|world| world.tick(now)).is_some() && (changed || now % 20 == 0) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_change_bridge_filters_and_routes_by_dimension() {
        BLOCK_CHANGES.with_borrow_mut(Vec::clear);
        queue_block_change(
            "minecraft:overworld",
            [1, 64, 2],
            "minecraft:air",
            "minecraft:stone",
        );
        queue_block_change(
            "minecraft:overworld",
            [1, 64, 2],
            "minecraft:air",
            "ars_nouveau:source_jar",
        );
        queue_block_change(
            "minecraft:the_nether",
            [3, 64, 4],
            "ars_nouveau:source_jar",
            "minecraft:air",
        );
        assert_eq!(take_block_changes("minecraft:overworld").len(), 1);
        assert_eq!(take_block_changes("minecraft:the_nether").len(), 1);
        BLOCK_CHANGES.with_borrow_mut(Vec::clear);
    }
}
