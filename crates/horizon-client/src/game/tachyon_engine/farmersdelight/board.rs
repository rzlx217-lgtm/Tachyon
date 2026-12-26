//! The server owns the complete stack. Only the item, count and carved pose
//! need to cross the existing machine display channel.
use super::{Game, ItemStack, OWNERS, Pos, Stack, Station, restore, snapshot, tool};
use horizon_client::{
    particles::{ParticleOptions, ParticleType},
    text::Text,
};
use horizon_core::{geometry::Direction, position::BlockPos, random::RandomSource};
use horizon_world::registry::BlockStateId;
use mod_farmers_delight::board::Board;

pub(super) fn stored(board: &Board) -> Option<ItemStack> {
    let (id, count, data) = board.stored()?;
    Some(restore(id, count, data))
}

impl crate::game::GameLevel<'_> {
    pub(in crate::game) fn fd_is_board(&self, state: BlockStateId) -> bool {
        self.native_state_block(state) == Some("farmersdelight:cutting_board")
    }

    pub(in crate::game) fn fd_board_signal(&self, pos: BlockPos) -> i32 {
        let dim = self.dimension.key().id();
        OWNERS
            .with(|owners| {
                let owners = owners.try_borrow().ok()?;
                let station = owners.get(dim)?.kitchens.get(&[pos.x, pos.y, pos.z])?;
                let Station::Board(board) = station else {
                    return None;
                };
                let stack = stored(board)?;
                Some(board.signal(stack.max_stack_size(self.items)))
            })
            .unwrap_or(0)
    }

    pub(in crate::game) fn fd_board_supported(&self, pos: BlockPos) -> bool {
        let below = self.world.block(pos.x, pos.y - 1, pos.z);
        self.behaviours.is_face_sturdy_rigid(below, Direction::Up)
            || self.behaviours.is_face_sturdy_center(below, Direction::Up)
    }
}

impl Game<'_> {
    pub(in crate::game) fn fd_board_looks_empty(&self, pos: Pos) -> bool {
        self.tachyon_view(|_, shown| !shown.held.contains_key(&pos))
    }

    /// ToolCarvingEvent runs before secondary use suppresses ordinary block clicks.
    pub(in crate::game) fn fd_carving_tool(&self, pos: Pos, stack: &ItemStack) -> bool {
        let id = stack.item.as_ref();
        stack.count == 1
            && (tool(id).is_some()
                || id == "minecraft:trident"
                || id.starts_with("minecraft:") && id.ends_with("_sword"))
            && self.fd_block(pos) == "farmersdelight:cutting_board"
    }

    fn fd_board_at(&self, pos: Pos) -> Option<Board> {
        let dim = self.dim.id();
        OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dim).or_default();
            owner.load(&self.save.root, dim);
            match owner.kitchens.get(&pos) {
                None => Some(Board::default()),
                Some(Station::Board(board)) => Some(board.clone()),
                _ => None,
            }
        })
    }

    pub(in crate::game) fn fd_is_board(&self, pos: Pos) -> bool {
        self.fd_block(pos) == "farmersdelight:cutting_board"
    }

    // All faces expose the same slot. Simulate on a copy so a failed transfer
    // never dirties the world or briefly changes the comparator output.
    fn fd_board_insert(&self, pos: Pos, stack: &ItemStack) -> Option<(Board, u32)> {
        let mut board = self.fd_board_at(pos)?;
        if stored(&board).is_some_and(|old| !old.same_item_same_components(stack)) {
            return None;
        }
        let accepted = board.insert(
            &stack.item,
            stack.count,
            snapshot(stack),
            self.stack_max_size(stack),
            false,
        );
        (accepted > 0).then_some((board, accepted))
    }

    pub(in crate::game) fn fd_board_preview(
        &self,
        pos: Pos,
        mut stack: ItemStack,
    ) -> Option<ItemStack> {
        if let Some((_, n)) = self.fd_board_insert(pos, &stack) {
            stack.count -= n;
        }
        (stack.count > 0).then_some(stack)
    }

    pub(in crate::game) fn fd_board_put(
        &mut self,
        pos: Pos,
        mut stack: ItemStack,
    ) -> Option<ItemStack> {
        if let Some((board, n)) = self.fd_board_insert(pos, &stack) {
            stack.count -= n;
            self.fd_store_board(pos, board);
        }
        (stack.count > 0).then_some(stack)
    }

    pub(in crate::game) fn fd_board_split(
        &self,
        pos: Pos,
        most: u32,
        filter: Option<&str>,
    ) -> Option<(Board, ItemStack)> {
        let mut board = self.fd_board_at(pos)?;
        let mut stack = stored(&board)?;
        if most == 0 || filter.is_some_and(|id| id != stack.item.as_ref()) {
            return None;
        }
        stack.count = board.extract(most);
        Some((board, stack))
    }

    pub(in crate::game) fn fd_board_take(
        &mut self,
        pos: Pos,
        most: u32,
        filter: Option<&str>,
    ) -> Option<ItemStack> {
        let (board, stack) = self.fd_board_split(pos, most, filter)?;
        self.fd_store_board(pos, board);
        Some(stack)
    }

    /// CuttingBoardDispenserMixin tries the selected stack as a tool, even
    /// when that stack would normally be launched or placed by a dispenser.
    pub(in crate::game) fn fd_dispense_board(&mut self, pos: Pos, stack: &ItemStack) -> bool {
        let Some(board) = self.fd_board_at(pos) else {
            return false;
        };
        let Some(raw) = stored(&board) else {
            return false;
        };
        self.fd_cut_board(pos, board, raw, stack, false)
    }

    pub(in crate::game) fn fd_use_board(&mut self, pos: Pos, carve: bool) -> bool {
        let Some(mut board) = self.fd_board_at(pos) else {
            return false;
        };
        let input = stored(&board);
        let Some(held) = self.held().cloned() else {
            if carve {
                return false;
            }
            if let Some(stack) = input {
                self.fd_store_board(pos, Board::default());
                if !self.creative {
                    self.give_or_drop(stack);
                }
                self.fd_sound_at(
                    pos,
                    "farmersdelight:block.cutting_board.remove_item",
                    0.25,
                    0.5,
                );
            }
            return true;
        };
        if input
            .as_ref()
            .is_none_or(|raw| raw.same_item_same_components(&held))
        {
            let taken = board.insert(
                &held.item,
                held.count,
                snapshot(&held),
                self.stack_max_size(&held),
                carve,
            );
            if taken > 0 {
                self.fd_store_board(pos, board);
                self.tachyon_spend_held(taken);
                let sound = if carve {
                    "farmersdelight:block.cutting_board.carve_tool"
                } else {
                    "farmersdelight:block.cutting_board.place_item"
                };
                self.fd_sound_at(pos, sound, 1., 0.8);
                return true;
            }
        }
        if carve {
            return false;
        }
        if board.carved() {
            return true;
        }
        let Some(raw) = input else { return true };
        if !self.fd_cut_board(pos, board, raw, &held, true) {
            self.send_overlay_message(Text::translate(
                "block.farmersdelight.cutting_board.invalid_tool",
                &[],
            ));
        }
        true
    }

    fn fd_cut_board(
        &mut self,
        pos: Pos,
        mut board: Board,
        raw: ItemStack,
        held: &ItemStack,
        by_player: bool,
    ) -> bool {
        let fortune = held.enchantment_level("minecraft:fortune");
        let Some(change) = board.cut(&held.item, fortune, || self.world.random.next_float()) else {
            return false;
        };
        let left = board.count();
        self.fd_store_board(pos, board);
        // CuttingBoardBlockEntity uses FACING.getCounterClockWise().
        let [dx, dz] = match self.fd_property(pos, "facing") {
            Some("east") => [0., -1.],
            Some("south") => [1., 0.],
            Some("west") => [0., 1.],
            _ => [-1., 0.],
        };
        let [x, y, z] = pos.map(f64::from);
        for Stack(id, n) in change.output {
            self.spawn_item_thrown(
                ItemStack::new(&id, n),
                [x + 0.5 + dx * 0.2, y + 0.2, z + 0.5 + dz * 0.2],
                [dx * f64::from(0.2_f32), 0., dz * f64::from(0.2_f32)],
            );
        }
        if by_player {
            self.damage_held(1);
            self.award_stat("used", &held.item, 1);
        }
        if let Some(level) = self.native_level(self.native_dimension()) {
            let mut options = ParticleOptions::simple(ParticleType::Item);
            options.item_stack = Some(raw.clone());
            self.native_level_send_particles(
                level,
                &options,
                None,
                [x + 0.5, y + 0.2, z + 0.5],
                [0.1; 3],
                0.05,
                5,
            );
        }
        match (change.sound, tool(&held.item)) {
            (Some(event), _) => self.fd_sound(pos, event),
            (_, Some("shears")) => self.fd_sound(pos, "minecraft:entity.sheep.shear"),
            (_, Some("knife")) => {
                self.fd_sound_at(pos, "farmersdelight:block.cutting_board.knife_cut", 0.8, 1.)
            }
            _ => {
                let sound = self
                    .res
                    .items()
                    .get(&raw.item)
                    .and_then(|info| info.block)
                    .map(|state| {
                        self.block_sound_type(pos, state, None, mod_api::BlockSoundCause::Break)
                    });
                let event = sound
                    .as_ref()
                    .map_or("minecraft:block.wood.break", |s| s.break_sound.as_ref());
                self.fd_sound_at(pos, event, 1., 0.8);
            }
        }
        if !by_player {
            return true;
        }
        self.trigger("farmersdelight:use_cutting_board", |_, _| true);
        self.send_overlay_message(if left == 0 {
            Text::empty()
        } else {
            Text::translate(
                "block.farmersdelight.cutting_board.remaining_items",
                &[Text::literal(left.to_string())],
            )
        });
        true
    }

    pub(in crate::game) fn fd_store_board(&mut self, pos: Pos, board: Board) {
        let dim = self.dim.id();
        OWNERS.with_borrow_mut(|owners| {
            let owner = owners.entry(dim).or_default();
            if board.count() == 0 {
                owner.kitchens.remove(&pos);
            } else {
                owner.kitchens.insert(pos, Station::Board(board));
            }
            owner.save(&self.save.root, dim);
        });
        self.container_changed((pos[0], pos[1], pos[2]));
    }
}
