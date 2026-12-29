//! Simulated exposes one local tank. Pipes fill the connected tank and drain
//! the local one. A ship receives a journaled reservation at the next exchange.
use super::*;
use mod_api::{ComponentId, FluidResource, FluidStack, ResourceHandler, Transaction};

pub(super) const CAPACITY: i32 = 1000;
const TARGET: &str = "TachyonDockFluidTarget";

// CFluidType compares both the fluid and its component patch. Keep the saved
// id even when a previous world's registry is unavailable during an exchange.
#[derive(Clone, PartialEq)]
pub(super) struct Variant {
    id: String,
    patch: Compound,
}

impl Variant {
    fn new(id: String, patch: Compound) -> Option<Self> {
        for (key, value) in &patch {
            let key = key.to_string_lossy();
            if let Some(removed) = key.strip_prefix('!') {
                ComponentId::new(removed)?;
                if !matches!(value, Tag::Compound(empty) if empty.is_empty())
                    || patch.contains_key(&removed.into())
                {
                    return None;
                }
            } else {
                ComponentId::new(&key)?;
                if key == "minecraft:custom_data" && !matches!(value, Tag::Compound(_)) {
                    return None;
                }
            }
        }
        (id != "minecraft:empty").then_some(Self { id, patch })
    }

    pub(super) fn read(data: &Compound, key: &str) -> Option<Self> {
        let Tag::String(id) = data.get(&"Fluid".into())? else {
            return None;
        };
        let patch = match data.get(&key.into()) {
            None => Compound::new(),
            Some(Tag::Compound(patch)) => patch.clone(),
            _ => return None,
        };
        Self::new(id.to_string_lossy(), patch)
    }

    // SingleTank accepts source and flowing variants of the same fluid.
    // Identical saved IDs also work for tank-only and unavailable fluids.
    pub(super) fn matches(&self, host: &dyn ServerHost, other: &Self) -> bool {
        self.patch == other.patch
            && (self.id == other.id || host.fluid_is_same(&self.id, &other.id))
    }

    fn from_resource(host: &dyn ServerHost, resource: &FluidResource) -> Option<Self> {
        let stack = resource.to_stack(1);
        let id = stack.key()?.id(host);
        let patch = stack
            .components
            .as_deref()
            .map(Compound::from)
            .unwrap_or_default();
        Self::new(id, patch)
    }

    pub(super) fn resource(&self, host: &dyn ServerHost) -> Option<FluidResource> {
        let mut stack = FluidStack::new(host.fluid_key(&self.id)?, 1);
        if !self.patch.is_empty() {
            stack.components = Some(Box::new(self.patch.clone().into()));
        }
        Some(FluidResource::of(&stack))
    }
}

#[derive(Default, Clone, PartialEq)]
pub(super) struct Tanks {
    pub(super) slots: [Option<(Variant, i32)>; 2],
    target: Option<Address>,
}

impl Tanks {
    pub(super) fn read(data: &Compound) -> Result<Self, Text> {
        let mut buffer = Self::default();
        if let Some(tag) = data.get(&"fluids".into()) {
            let Tag::List(tanks) = tag else {
                return Err(error("cargo"));
            };
            if tanks.len() > 2 {
                return Err(error("cargo"));
            }
            for (i, tag) in tanks.iter().enumerate() {
                let Tag::Compound(tank) = tag else {
                    return Err(error("cargo"));
                };
                let (Some(Tag::String(id)), Some(Tag::Int(amount))) =
                    (tank.get(&"Fluid".into()), tank.get(&"Amount".into()))
                else {
                    return Err(error("cargo"));
                };
                let id = id.to_string_lossy();
                if tank.len() != 2 + usize::from(tank.contains_key(&"components".into()))
                    || (*amount == 0 && tank.len() != 2)
                    || !(0..=CAPACITY).contains(amount)
                    || (id == "minecraft:empty") != (*amount == 0)
                {
                    return Err(error("cargo"));
                }
                if *amount > 0 {
                    let variant =
                        Variant::read(tank, "components").ok_or_else(|| error("cargo"))?;
                    buffer.slots[i] = Some((variant, *amount));
                }
            }
        }
        buffer.target = read_target(data, TARGET)?;
        if buffer.target.is_some() && buffer.slots[0].is_none() {
            return Err(error("cargo"));
        }
        Ok(buffer)
    }

    pub(super) fn store(&self, data: &mut Compound) {
        if self.slots.iter().any(Option::is_some) || data.contains_key(&"fluids".into()) {
            let tanks = self
                .slots
                .iter()
                .map(|tank| {
                    let mut tag = Compound::new();
                    let (id, amount) = if let Some((fluid, n)) = tank {
                        if !fluid.patch.is_empty() {
                            tag.insert("components".into(), Tag::Compound(fluid.patch.clone()));
                        }
                        (fluid.id.as_str(), *n)
                    } else {
                        ("minecraft:empty", 0)
                    };
                    tag.insert("Fluid".into(), Tag::String(id.into()));
                    tag.insert("Amount".into(), Tag::Int(amount));
                    Tag::Compound(tag)
                })
                .collect();
            data.insert("fluids".into(), Tag::List(tanks));
        }
        write_target(data, TARGET, self.target);
    }

    pub(super) fn send(&mut self, host: &dyn ServerHost, address: Address, other: &mut Self) {
        if self.target.is_some_and(|target| target != address) {
            return;
        }
        if let Some((fluid, amount)) = &mut self.slots[0] {
            *amount -= other.receive(host, fluid, *amount as u32) as i32;
            if *amount == 0 {
                self.slots[0] = None;
                self.target = None;
            }
        }
    }

    fn space(&self, host: &dyn ServerHost, fluid: &Variant) -> u32 {
        match &self.slots[1] {
            None => CAPACITY as u32,
            Some((id, n)) if id.matches(host, fluid) => (CAPACITY - *n) as u32,
            _ => 0,
        }
    }

    // A successful fill sets the tank's concrete type to the incoming one.
    fn receive(&mut self, host: &dyn ServerHost, fluid: &Variant, amount: u32) -> u32 {
        let space = self.space(host, fluid);
        let moved = space.min(amount);
        if moved > 0 {
            self.slots[1] = Some((fluid.clone(), CAPACITY - (space - moved) as i32));
        }
        moved
    }
}

pub(in crate::server) fn provide(
    host: &mut dyn ServerHost,
    at: BlockSide,
) -> Option<Box<dyn ResourceHandler<FluidResource>>> {
    Some(Box::new(Port {
        at,
        holder: host.block_entity(at.level, at.pos)?,
    }))
}

impl Port {
    fn tanks(&self, host: &dyn ServerHost, index: usize) -> Option<(Compound, Tanks)> {
        if index != 0 {
            return None;
        }
        let data = self.local_data(host)?;
        let tanks = Tanks::read(&data).ok()?;
        Some((data, tanks))
    }

    // The receive tank drains first. A reservation whose peer left can then
    // be reclaimed, even when it contains a different fluid.
    fn drain_slot(&self, host: &dyn ServerHost, tanks: &Tanks) -> usize {
        if tanks.slots[1].is_none() && tanks.target.is_some() && tanks.target != self.peer(host) {
            0
        } else {
            1
        }
    }

    fn fill(
        &self,
        host: &mut dyn ServerHost,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> Option<u32> {
        let id = Variant::from_resource(&*host, resource)?;
        let (mut data, mut tanks) = self.tanks(&*host, index)?;
        let peer = self.peer(&*host)?;
        let (holder, moved) = if peer.0 == 0 {
            let holder = host.block_entity(self.at.level, peer.1)?;
            data = holder.data(&*host)?;
            tanks = Tanks::read(&data).ok()?;
            let moved = tanks.receive(host, &id, amount);
            (holder, moved)
        } else {
            let dest = Tanks::read(&storage::vessel_data(host.dimension(), peer)?).ok()?;
            let reserved = match &tanks.slots[0] {
                Some((name, n)) if name.matches(host, &id) && tanks.target == Some(peer) => {
                    *n as u32
                }
                None => 0,
                _ => return None,
            };
            let moved = amount.min(dest.space(host, &id).saturating_sub(reserved));
            tanks.slots[0] = Some((id, (reserved + moved) as i32));
            tanks.target = Some(peer);
            (self.holder, moved)
        };
        if moved == 0 {
            return None;
        }
        tanks.store(&mut data);
        (holder.replace_data(host, data) == Ok(true)).then_some(moved)
    }
}

impl ResourceHandler<FluidResource> for Port {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        usize::from(self.tanks(host, 0).is_some())
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        let (_, tanks) = self.tanks(host, index)?;
        let (fluid, _) = tanks.slots[self.drain_slot(host, &tanks)].as_ref()?;
        fluid.resource(host)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        let Some((_, tanks)) = self.tanks(host, index) else {
            return 0;
        };
        tanks.slots[self.drain_slot(host, &tanks)]
            .as_ref()
            .map_or(0, |(_, n)| *n as u32)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> u32 {
        if self.tanks(host, index).is_some() && Variant::from_resource(host, resource).is_some() {
            CAPACITY as u32
        } else {
            0
        }
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> bool {
        self.peer(host).is_some() && self.capacity(host, index, resource) > 0
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if amount == 0 || host.transaction_current().as_ref() != Some(tx) {
            return 0;
        }
        self.fill(host, index, resource, amount).unwrap_or(0)
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if amount == 0 || host.transaction_current().as_ref() != Some(tx) {
            return 0;
        }
        let Some((mut data, mut tanks)) = self.tanks(host, index) else {
            return 0;
        };
        let slot = self.drain_slot(host, &tanks);
        let Some((name, n)) = &mut tanks.slots[slot] else {
            return 0;
        };
        if !Variant::from_resource(&*host, resource).is_some_and(|id| name.matches(host, &id)) {
            return 0;
        }
        let moved = amount.min(*n as u32);
        *n -= moved as i32;
        if *n == 0 {
            tanks.slots[slot] = None;
            if slot == 0 {
                tanks.target = None;
            }
        }
        tanks.store(&mut data);
        if self.holder.replace_data(host, data) == Ok(true) {
            moved
        } else {
            0
        }
    }
}
