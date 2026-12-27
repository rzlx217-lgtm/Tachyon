//! Sided item-handler behavior for the cooking pot.
use super::{Game, ItemStack, OWNERS, Pos, Stack, Station, restore, snapshot};
use horizon_core::{geometry::Direction, position::BlockPos};
use horizon_world::registry::BlockStateId;
use mod_api::BlockSide;
use mod_farmers_delight::{Pot, pot::MENU};

impl crate::game::GameLevel<'_> {
    pub(in crate::game) fn fd_is_pot(&self, state: BlockStateId) -> bool {
        self.native_state_block(state) == Some(MENU)
    }

    pub(in crate::game) fn fd_pot_signal(&self, pos: BlockPos) -> i32 {
        let dim = self.dimension.key().id();
        OWNERS
            .with(|owners| {
                let owners = owners.try_borrow().ok()?;
                let station = owners.get(dim)?.kitchens.get(&[pos.x, pos.y, pos.z])?;
                let Station::Pot(pot) = station else {
                    return None;
                };
                Some(pot.signal(|id, data| restore(id, 1, data).max_stack_size(self.items)))
            })
            .unwrap_or(0)
    }
}

impl Game<'_> {
    pub(in crate::game) fn fd_has_pot_capability(&self, at: BlockSide) -> bool {
        self.level_in_place(at.level) && self.fd_is_pot(at.pos)
    }

    pub(in crate::game) fn fd_capability_pot(&self, at: BlockSide) -> Option<Pot> {
        if !self.fd_has_pot_capability(at) {
            return None;
        }
        self.pending_cooking_pot(at.pos)
            .cloned()
            .or_else(|| self.fd_read_pot(at.pos))
    }

    pub(in crate::game) fn fd_pot_stack(pot: &Pot, i: usize) -> Option<ItemStack> {
        let Stack(id, count) = pot.slot(i)?;
        Some(restore(id, *count, pot.components(i)))
    }

    /// The caller stages the modified pot only when an actual transfer succeeds.
    pub(in crate::game) fn fd_insert_pot_slot(
        &self,
        pot: &mut Pot,
        at: BlockSide,
        i: usize,
        stack: &ItemStack,
    ) -> u32 {
        pot.insert_slot(
            at.side == Some(Direction::Up),
            i,
            &Stack(stack.item.to_string(), stack.count),
            self.stack_max_size(stack),
            snapshot(stack).as_deref(),
            |old| restore(&stack.item, 1, old).same_item_same_components(stack),
        )
    }

    pub(in crate::game) fn fd_extract_pot_slot(
        pot: &mut Pot,
        at: BlockSide,
        i: usize,
        max: u32,
    ) -> Option<ItemStack> {
        let (Stack(id, count), data) = pot.extract_slot(at.side == Some(Direction::Up), i, max)?;
        Some(restore(&id, count, data.as_deref()))
    }

    fn fd_pot_at(&self, pos: Pos) -> Option<Pot> {
        self.fd_read_pot(pos)
    }

    pub(in crate::game) fn fd_is_pot(&self, pos: Pos) -> bool {
        self.fd_block(pos) == MENU
    }

    fn fd_pot_insert(&self, pos: Pos, face: Direction, stack: &ItemStack) -> Option<(Pot, u32)> {
        let mut pot = self.fd_pot_at(pos)?;
        let accepted = pot.insert(
            face == Direction::Up,
            &Stack(stack.item.to_string(), stack.count),
            self.stack_max_size(stack),
            snapshot(stack),
            |old| restore(&stack.item, 1, old).same_item_same_components(stack),
        );
        (accepted > 0).then_some((pot, accepted))
    }

    pub(in crate::game) fn fd_pot_preview(
        &self,
        pos: Pos,
        face: Direction,
        mut stack: ItemStack,
    ) -> Option<ItemStack> {
        if let Some((_, accepted)) = self.fd_pot_insert(pos, face, &stack) {
            stack.count -= accepted;
        }
        (stack.count > 0).then_some(stack)
    }

    pub(in crate::game) fn fd_pot_put(
        &mut self,
        pos: Pos,
        face: Direction,
        mut stack: ItemStack,
    ) -> Option<ItemStack> {
        if let Some((pot, accepted)) = self.fd_pot_insert(pos, face, &stack) {
            stack.count -= accepted;
            self.fd_store_pot(pos, pot);
        }
        (stack.count > 0).then_some(stack)
    }

    pub(in crate::game) fn fd_pot_split(
        &self,
        pos: Pos,
        face: Direction,
        most: u32,
        filter: Option<&str>,
    ) -> Option<(Pot, ItemStack)> {
        let mut pot = self.fd_pot_at(pos)?;
        let (Stack(id, count), data) = pot.extract(face == Direction::Up, most, filter)?;
        Some((pot, restore(&id, count, data.as_deref())))
    }

    pub(in crate::game) fn fd_pot_take(
        &mut self,
        pos: Pos,
        face: Direction,
        most: u32,
        filter: Option<&str>,
    ) -> Option<ItemStack> {
        let (pot, stack) = self.fd_pot_split(pos, face, most, filter)?;
        self.fd_store_pot(pos, pot);
        Some(stack)
    }
}
