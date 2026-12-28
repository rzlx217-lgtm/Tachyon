//! DockingConnectorDuoInventory exposes the peer for insertion at 0 and
//! local receipts for extraction at 1. A solo connector has only local slot 0.
use super::*;
use mod_api::{ItemResource, ResourceHandler, Transaction};

pub(in crate::server) const TARGET: &str = "TachyonDockItemTarget";

#[derive(Default, Clone, PartialEq)]
pub(super) struct Inventory {
    pub(super) slots: [Option<ItemStack>; 2],
    target: Option<Address>,
}

impl Inventory {
    pub(super) fn read(host: &dyn ServerHost, data: &Compound) -> Result<Self, Text> {
        let mut buffer = Self::default();
        if let Some(tag) = data.get(&"Items".into()) {
            let Tag::List(items) = tag else {
                return Err(error("cargo"));
            };
            for tag in items {
                let Tag::Compound(item) = tag else {
                    return Err(error("cargo"));
                };
                let i = sublevel::saved_slot(item).ok_or_else(|| error("cargo"))? as usize;
                if i >= 2 || buffer.slots[i].is_some() {
                    return Err(error("cargo"));
                }
                buffer.slots[i] = Some(sublevel::decode_stack(host, item)?);
            }
        }
        buffer.target = read_target(data, TARGET)?;
        if buffer.target.is_some() && buffer.slots[0].is_none() {
            return Err(error("cargo"));
        }
        Ok(buffer)
    }

    pub(super) fn store(&self, host: &dyn ServerHost, data: &mut Compound) -> Result<(), Text> {
        let mut items = Vec::new();
        for (i, item) in self.slots.iter().enumerate() {
            if let Some(stack) = item {
                let mut nbt = stack.to_nbt(host).ok_or_else(|| error("cargo"))?;
                nbt.insert("Slot".into(), Tag::Byte(i as i8));
                items.push(Tag::Compound(nbt));
            }
        }
        if items.is_empty() {
            data.remove(&"Items".into());
        } else {
            data.insert("Items".into(), Tag::List(items));
        }
        write_target(data, TARGET, self.target);
        Ok(())
    }

    pub(super) fn send(
        &mut self,
        host: &dyn ServerHost,
        address: Address,
        other: &mut Self,
    ) -> Result<(), Text> {
        if self.target.is_some_and(|target| target != address) {
            return Ok(());
        }
        if let Some(stack) = &self.slots[0] {
            let (combined, remainder) = auger::insert_stack(host, other.slots[1].as_ref(), stack)?;
            self.slots[0] = remainder;
            if self.slots[0].is_none() {
                self.target = None;
            }
            other.slots[1] = combined;
        }
        Ok(())
    }

    fn drain_slot(&self, peer: Option<Address>) -> usize {
        if self.slots[1].is_none() && self.target.is_some() && self.target != peer {
            0
        } else {
            1
        }
    }
}

pub(in crate::server) fn provide(
    host: &mut dyn ServerHost,
    at: BlockSide,
) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    Some(Box::new(Port {
        at,
        holder: host.block_entity(at.level, at.pos)?,
    }))
}

impl Port {
    fn inventory(&self, host: &dyn ServerHost) -> Option<(Compound, Inventory)> {
        let data = self.local_data(host)?;
        let inv = Inventory::read(host, &data).ok()?;
        Some((data, inv))
    }

    fn peer_items(&self, host: &dyn ServerHost, peer: Address) -> Option<(Compound, Inventory)> {
        let data = if peer.0 == 0 {
            host.block_entity(self.at.level, peer.1)?.data(host)?
        } else {
            storage::vessel_data(host.dimension(), peer)?
        };
        let inv = Inventory::read(host, &data).ok()?;
        Some((data, inv))
    }

    fn visible_item(&self, host: &dyn ServerHost, index: usize) -> Option<ItemStack> {
        let (_, local) = self.inventory(host)?;
        let peer = self.peer(host);
        if index == usize::from(peer.is_some()) {
            return local.slots[local.drain_slot(peer)].clone();
        }
        if index != 0 {
            return None;
        }
        let (_, dest) = self.peer_items(host, peer?)?;
        let current = dest.slots[1].as_ref();
        if local.target == peer
            && let Some(queued) = &local.slots[0]
        {
            return auger::insert_stack(host, current, queued).ok()?.0;
        }
        current.cloned()
    }

    fn insert_peer_item(
        &self,
        host: &mut dyn ServerHost,
        resource: &ItemResource,
        amount: u32,
    ) -> Option<u32> {
        let (mut data, mut local) = self.inventory(&*host)?;
        let peer = self.peer(&*host)?;
        let (mut remote, mut dest) = self.peer_items(&*host, peer)?;
        let limit = host.max_stack_size(resource.item())?.min(64);
        let stored = match &dest.slots[1] {
            Some(stack) if resource.matches(stack) => stack.count(),
            Some(_) => return None,
            None => 0,
        };
        let room = limit.saturating_sub(stored);
        let (holder, moved) = if peer.0 == 0 {
            let holder = host.block_entity(self.at.level, peer.1)?;
            let moved = amount.min(room);
            dest.slots[1] = Some(resource.to_stack(stored + moved)?);
            dest.store(&*host, &mut remote).ok()?;
            data = remote;
            (holder, moved)
        } else {
            let queued = match &local.slots[0] {
                Some(stack) if local.target == Some(peer) && resource.matches(stack) => {
                    stack.count()
                }
                Some(_) => return None,
                None => 0,
            };
            let moved = amount.min(room.saturating_sub(queued));
            local.slots[0] = Some(resource.to_stack(queued + moved)?);
            local.target = Some(peer);
            local.store(&*host, &mut data).ok()?;
            (self.holder, moved)
        };
        (moved > 0 && holder.replace_data(host, data) == Ok(true)).then_some(moved)
    }
}

impl ResourceHandler<ItemResource> for Port {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        if self.inventory(host).is_none() {
            return 0;
        }
        1 + usize::from(self.peer(host).is_some())
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.visible_item(host, index)
            .as_ref()
            .map(ItemResource::of)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.visible_item(host, index).map_or(0, |s| s.count())
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        if index >= <Self as ResourceHandler<ItemResource>>::size(self, host) {
            return 0;
        }
        host.max_stack_size(resource.item()).unwrap_or(0).min(64)
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        index == 0 && self.peer(host).is_some() && self.capacity(host, index, resource) != 0
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        if index != 0 || amount == 0 || host.transaction_current().as_ref() != Some(tx) {
            return 0;
        }
        self.insert_peer_item(host, resource, amount).unwrap_or(0)
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        if amount == 0 || host.transaction_current().as_ref() != Some(tx) {
            return 0;
        }
        let Some((mut data, mut local)) = self.inventory(&*host) else {
            return 0;
        };
        let peer = self.peer(&*host);
        if index != usize::from(peer.is_some()) {
            return 0;
        }
        let slot = local.drain_slot(peer);
        let Some(stack) = local.slots[slot].take().filter(|s| resource.matches(s)) else {
            return 0;
        };
        let moved = amount.min(stack.count());
        local.slots[slot] = stack.shrink(moved);
        if slot == 0 && local.slots[slot].is_none() {
            local.target = None;
        }
        if local.store(&*host, &mut data).is_ok()
            && self.holder.replace_data(host, data) == Ok(true)
        {
            moved
        } else {
            0
        }
    }
}
