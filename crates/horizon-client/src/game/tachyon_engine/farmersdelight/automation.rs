//! Sided item-handler behavior for the cooking pot.
use super::{Game, ItemStack, OWNERS, Pos, Stack, Station, restore, snapshot};
use horizon_core::{geometry::Direction, position::BlockPos};
use horizon_world::registry::BlockStateId;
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
            self.fd_store_pot(pos, pot, 0.);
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
        self.fd_store_pot(pos, pot, 0.);
        Some(stack)
    }
}
