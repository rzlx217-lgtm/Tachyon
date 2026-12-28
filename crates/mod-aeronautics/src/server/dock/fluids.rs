//! Simulated exposes one local tank. Pipes fill the connected tank and drain
//! the local one. A ship receives a journaled reservation at the next exchange.
use super::*;
use mod_api::{FluidResource, FluidStack, ResourceHandler, Transaction};

pub(super) const CAPACITY: i32 = 1000;
const TARGET: &str = "TachyonDockFluidTarget";

#[derive(Default, Clone, PartialEq)]
pub(super) struct Tanks {
    pub(super) slots: [Option<(String, i32)>; 2],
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
                if tank.len() != 2
                    || !(0..=CAPACITY).contains(amount)
                    || (id == "minecraft:empty") != (*amount == 0)
                {
                    return Err(error("cargo"));
                }
                if *amount > 0 {
                    buffer.slots[i] = Some((id, *amount));
                }
            }
        }
        if let Some(tag) = data.get(&TARGET.into()) {
            let Tag::Compound(tag) = tag else {
                return Err(error("cargo"));
            };
            let (Some(Tag::Long(grid)), Some(Tag::IntArray(pos))) =
                (tag.get(&"Vessel".into()), tag.get(&"Pos".into()))
            else {
                return Err(error("cargo"));
            };
            if *grid == 0 || buffer.slots[0].is_none() {
                return Err(error("cargo"));
            }
            buffer.target = Some((
                *grid as u64,
                pos.as_slice().try_into().map_err(|_| error("cargo"))?,
            ));
        }
        Ok(buffer)
    }

    pub(super) fn store(&self, data: &mut Compound) {
        if self.slots.iter().any(Option::is_some) || data.contains_key(&"fluids".into()) {
            let tanks = self
                .slots
                .iter()
                .map(|tank| {
                    let (id, amount) = tank
                        .as_ref()
                        .map_or(("minecraft:empty", 0), |(id, n)| (id.as_str(), *n));
                    Tag::Compound(Compound::from([
                        ("Fluid".into(), Tag::String(id.into())),
                        ("Amount".into(), Tag::Int(amount)),
                    ]))
                })
                .collect();
            data.insert("fluids".into(), Tag::List(tanks));
        }
        if let Some((grid, pos)) = self.target {
            data.insert(
                TARGET.into(),
                Tag::Compound(Compound::from([
                    ("Vessel".into(), Tag::Long(grid as i64)),
                    ("Pos".into(), Tag::IntArray(pos.to_vec())),
                ])),
            );
        } else {
            data.remove(&TARGET.into());
        }
    }

    pub(super) fn send(&mut self, address: Address, other: &mut Self) {
        if self.target.is_some_and(|target| target != address) {
            return;
        }
        if let Some((id, amount)) = &mut self.slots[0] {
            let (dest, stored) = other.slots[1].get_or_insert_with(|| (id.clone(), 0));
            if dest == id {
                let moved = (*amount).min(CAPACITY - *stored);
                *stored += moved;
                *amount -= moved;
                if *amount == 0 {
                    self.slots[0] = None;
                    self.target = None;
                }
            }
        }
    }

    fn space(&self, fluid: &str) -> u32 {
        match &self.slots[1] {
            None => CAPACITY as u32,
            Some((id, n)) if id == fluid => (CAPACITY - *n) as u32,
            _ => 0,
        }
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

fn fluid_id(host: &dyn ServerHost, resource: &FluidResource) -> Option<String> {
    let stack = resource.to_stack(1);
    if stack.has_components() {
        return None;
    }
    let id = stack.key()?.id(host);
    (id != "minecraft:empty").then_some(id)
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
        let id = fluid_id(&*host, resource)?;
        let (mut data, mut tanks) = self.tanks(&*host, index)?;
        let peer = self.peer(&*host)?;
        let (holder, moved) = if peer.0 == 0 {
            let holder = host.block_entity(self.at.level, peer.1)?;
            data = holder.data(&*host)?;
            tanks = Tanks::read(&data).ok()?;
            let moved = amount.min(tanks.space(&id));
            tanks.slots[1].get_or_insert((id, 0)).1 += moved as i32;
            (holder, moved)
        } else {
            let dest = Tanks::read(&storage::vessel_data(host.dimension(), peer)?).ok()?;
            let reserved = match &tanks.slots[0] {
                Some((name, n)) if name == &id && tanks.target == Some(peer) => *n as u32,
                None => 0,
                _ => return None,
            };
            let moved = amount.min(dest.space(&id).saturating_sub(reserved));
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
        let (name, n) = tanks.slots[self.drain_slot(host, &tanks)].as_ref()?;
        Some(FluidResource::of(&FluidStack::new(
            host.fluid_key(name)?,
            *n as u32,
        )))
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
        if self.tanks(host, index).is_some() && fluid_id(host, resource).is_some() {
            CAPACITY as u32
        } else {
            0
        }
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
        if fluid_id(&*host, resource).as_ref() != Some(name) {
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
