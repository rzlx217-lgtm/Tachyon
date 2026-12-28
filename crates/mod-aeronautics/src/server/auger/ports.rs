//! Shaft automation exposes its one slot only through the four radial faces.
//! The Cog carries the same internal slot but has no external item ports.
use super::*;
use mod_api::{BlockEntityRef, BlockSide, ItemResource, ResourceHandler, Transaction};

struct Port {
    at: BlockSide,
    holder: BlockEntityRef,
}

pub(in crate::server) fn provide(
    host: &mut dyn ServerHost,
    at: BlockSide,
) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    let holder = host.block_entity(at.level, at.pos)?;
    // A `None` answer falls through to the game's generic unsided container,
    // which exposes every declared slot. Claim closed faces with zero slots.
    Some(Box::new(Port { at, holder }))
}

impl Port {
    fn accessible(&self, host: &dyn mod_api::Host, index: usize) -> bool {
        let BlockSide { level, pos, side } = self.at;
        let Some(side) = side else { return false };
        if index != 0 || host.block_entity(level, pos) != Some(self.holder) {
            return false;
        }
        let Some(state) = level
            .block_state(host, pos)
            .and_then(|s| host.block_state_string(s))
        else {
            return false;
        };
        let state = CreateState::parse(&state);
        state.name == "simulated:auger_shaft"
            && state
                .get("axis")
                .and_then(Axis::from_name)
                .is_some_and(|axis| side.normal()[axis.index()] == 0)
    }

    fn read(&self, host: &dyn mod_api::Host, index: usize) -> Option<ItemStack> {
        self.accessible(host, index)
            .then(|| self.holder.item_slot(host, 0).ok().flatten())
            .flatten()
    }
}

impl ResourceHandler<ItemResource> for Port {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        usize::from(self.accessible(host, 0))
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.read(host, index).as_ref().map(ItemResource::of)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.read(host, index).map_or(0, |stack| stack.count())
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        if !self.accessible(host, index) {
            return 0;
        }
        host.max_stack_size(resource.item())
            .unwrap_or(0)
            .min(AUGER_SLOT_LIMIT)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        let Some(stack) = resource.to_stack(amount.min(self.capacity(host, index, resource)))
        else {
            return 0;
        };
        let Ok(current) = self.holder.item_slot(host, 0) else {
            return 0;
        };
        let Ok((combined, rest)) = insert_stack(host, current.as_ref(), &stack) else {
            return 0;
        };
        let moved = stack.count() - rest.map_or(0, |s| s.count());
        if moved > 0 && self.holder.set_item_slot(host, tx, 0, combined) == Ok(true) {
            moved
        } else {
            0
        }
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        let Some(held) = self
            .read(host, index)
            .filter(|stack| resource.matches(stack))
        else {
            return 0;
        };
        let moved = amount.min(held.count());
        if moved > 0 && self.holder.set_item_slot(host, tx, 0, held.shrink(moved)) == Ok(true) {
            moved
        } else {
            0
        }
    }
}
