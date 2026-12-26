//! The enchanting power around an enchanting table (`EnchantmentMenu.slotsChanged`): the
//! bookshelves and the blocks whose parts answer `enchant_power_bonus`.
use super::Game;
use horizon_client::{containers::BlockEntity, stations::bookshelf_offsets};
use horizon_core::position::BlockPos;
use horizon_world::registry::BlockStateId;
use tachyon_mod_support::easy_magic::{Rules, Shelf};

impl Game<'_> {
    /// The power around the table at `pos`: the sum, over `EnchantingTableBlock.BOOKSHELF_OFFSETS`
    /// whose block between it and the table is in `#minecraft:enchantment_power_transmitter`, of
    /// each block's `getEnchantPowerBonus`, truncated as NeoForge's `(int) power`. The offers cap
    /// it at 15.
    pub(super) fn count_bookshelves(&self, pos: [i32; 3]) -> i32 {
        self.shelf_power(pos, None)
    }

    pub(super) fn table_power(&self, pos: [i32; 3], rules: Option<&Rules>) -> i32 {
        match rules {
            Some(rules) => self
                .shelf_power(pos, Some(rules))
                .min(rules.max_power() as i32),
            None => self.count_bookshelves(pos),
        }
    }

    fn shelf_power(&self, pos: [i32; 3], rules: Option<&Rules>) -> i32 {
        let table = BlockPos::new(pos[0], pos[1], pos[2]);
        let power: f32 = bookshelf_offsets()
            .into_iter()
            .filter(|o| {
                let gap = self
                    .world
                    .block(pos[0] + o[0] / 2, pos[1] + o[1], pos[2] + o[2] / 2);
                let open = self.enchant_transmits(gap);
                rules.map_or(open, |r| {
                    r.clear_path(open, self.res.facts().get(gap).full_collision)
                })
            })
            .map(|o| {
                let at = BlockPos::new(pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]);
                let state = self.world.block(at.x, at.y, at.z);
                let power = self.enchant_power(state, at, table);
                if let Some(rules) = rules
                    && &*self.res.facts().get(state).name == "minecraft:chiseled_bookshelf"
                    && let Some(BlockEntity::ChiseledBookshelf(shelf)) =
                        self.world.block_entities.get(&(at.x, at.y, at.z))
                {
                    let facing = self
                        .pack
                        .assets
                        .registry
                        .state(state)
                        .and_then(|s| s.properties.get("facing"))
                        .map(String::as_str);
                    let books = shelf.items.iter().flatten().count() as u8;
                    // A custom block part may already supply power for this shelf.
                    return power.max(chiseled_power(rules, o, facing, books) as f32);
                }
                power
            })
            .sum();
        // A negative sum would make vanilla's `nextInt(bookcases + 1)` throw.
        (power as i32).max(0)
    }

    fn enchant_transmits(&self, state: BlockStateId) -> bool {
        self.items()
            .block_tags
            .get("minecraft:enchantment_power_transmitter")
            .is_some_and(|tag| tag.contains(&*self.res.facts().get(state).name))
    }

    /// Shared enchant-power answer: block parts may override the provider-tag default;
    /// both offers and the client particle-table rebuild use this answer.
    pub(in crate::game) fn enchant_power(
        &self,
        state: BlockStateId,
        pos: BlockPos,
        table: BlockPos,
    ) -> f32 {
        let own = self
            .items()
            .default_enchant_power(&self.res.facts().get(state).name);
        if !super::api_values::block_state::block_listens(mod_api::HookId::EnchantPowerBonus, state)
        {
            return own;
        }
        let mut power = own;
        self.native_enchant_power_bonus(state, pos, table, &mut power);
        if power.is_finite() { power } else { own }
    }

    /// Snapshot at world entry/parts reload, or after received tags and tag-update listeners
    /// are published. Particle workers receive state answers, never a host or mod callback.
    pub(in crate::game) fn resolve_enchant_particles(&self) {
        if self.is_logical_server() {
            return;
        }
        self.ambience.enchant_power.rebuild(
            self.pack.assets.registry.len(),
            |state| {
                let origin = BlockPos::new(0, 0, 0);
                self.enchant_power(state, origin, origin)
            },
            |state| self.enchant_transmits(state),
        );
    }
}

/// A shelf faces the table if its front points inwards from its side of
/// the outer ring. At a corner either inward-facing direction is valid.
fn chiseled_power(rules: &Rules, [x, _, z]: [i32; 3], facing: Option<&str>, books: u8) -> u32 {
    let faces_table = matches!(
        (x, z, facing),
        (2, _, Some("west"))
            | (-2, _, Some("east"))
            | (_, 2, Some("north"))
            | (_, -2, Some("south"))
    );
    rules.power([Shelf::Chiseled { books, faces_table }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tachyon_reroll_shelves_count_only_inward_groups_of_three() {
        let rules = Rules::default();
        for (offset, front, back) in [
            ([2, 0, 1], "west", "east"),
            ([-2, 1, 0], "east", "west"),
            ([0, 1, 2], "north", "south"),
            ([1, 0, -2], "south", "north"),
        ] {
            for books in 0..=6 {
                assert_eq!(
                    chiseled_power(&rules, offset, Some(front), books),
                    u32::from(books / 3)
                );
                assert_eq!(chiseled_power(&rules, offset, Some(back), books), 0);
            }
        }
        for side in ["south", "west"] {
            assert_eq!(chiseled_power(&rules, [2, 0, -2], Some(side), 6), 2);
        }
        let all = Rules::from_toml("chiseled_bookshelf_enchanting_power='ALL'").unwrap();
        assert_eq!(chiseled_power(&all, [2, 0, 1], Some("east"), 6), 2);
        let none = Rules::from_toml("chiseled_bookshelf_enchanting_power='NONE'").unwrap();
        assert_eq!(chiseled_power(&none, [2, 0, 1], Some("west"), 6), 0);
    }
}
