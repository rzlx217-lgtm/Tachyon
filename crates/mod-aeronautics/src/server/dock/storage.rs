//! A pair of independent mailboxes per connector. Slot/tank 0 is outgoing,
//! 1 is incoming. Only a locked pair exchanges cargo. Received contents stay
//! available after release and can never be sent back by an idle connector.
use super::*;
use aeronautics_physics::docking::Address;
use mod_api::{BlockEntityPart, Compound, ModContainer, ModFluidTanks, Tag};

const CAPACITY: i32 = 1000;

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("docking_connector")
        .blocks(&[BASE])
        .build();
    let key = r.block_key(BASE);
    crate::fx::burner::register_dock(key);
    let faces = std::array::from_fn(|_| vec![0, 1]);
    r.block_container(
        &key,
        ModContainer {
            slots: 2,
            faces: faces.clone(),
            inputs: vec![0],
            outputs: vec![1],
            menu: None,
        },
    );
    let mut fluids = ModFluidTanks::default();
    fluids.tanks = vec![CAPACITY; 2];
    fluids.faces = faces;
    fluids.inputs = vec![0];
    fluids.outputs = vec![1];
    r.block_fluids(&key, fluids);
    r.block_entity_capability_before_game(&mod_api::ENERGY, &kind, energy::provide);
    r.block_entity_part(&kind, Storage)
        .expect("docking connector storage");
}
struct Storage;
#[mod_api::horizon_part]
impl BlockPart for Storage {}
#[mod_api::horizon_part]
impl BlockEntityPart for Storage {
    fn block_entity_on_load(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::BlockEntityOnLoadEvent,
    ) {
        if let mod_api::HostSide::Server(host) = host {
            loaded(host, event.entity);
        }
    }

    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }
}

#[derive(Default, Clone, PartialEq)]
struct Buffer {
    battery: energy::Battery,
    items: [Option<ItemStack>; 2],
    tanks: [Option<(String, i32)>; 2],
}
impl Buffer {
    fn read(host: &dyn ServerHost, data: &Compound) -> Result<Self, Text> {
        let mut buffer = Self {
            battery: energy::Battery::read(data).ok_or_else(|| error("cargo"))?,
            ..Self::default()
        };
        if let Some(tag) = data.get(&"Items".into()) {
            let Tag::List(items) = tag else {
                return Err(error("cargo"));
            };
            for tag in items {
                let Tag::Compound(item) = tag else {
                    return Err(error("cargo"));
                };
                let i = sublevel::saved_slot(item).ok_or_else(|| error("cargo"))? as usize;
                if i >= 2 || buffer.items[i].is_some() {
                    return Err(error("cargo"));
                }
                buffer.items[i] = Some(sublevel::decode_stack(host, item)?);
            }
        }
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
                    buffer.tanks[i] = Some((id, *amount));
                }
            }
        }
        Ok(buffer)
    }
    fn send(&mut self, host: &dyn ServerHost, other: &mut Self) -> Result<(), Text> {
        if let Some(stack) = &self.items[0] {
            let (combined, remainder) = auger::insert_stack(host, other.items[1].as_ref(), stack)?;
            self.items[0] = remainder;
            other.items[1] = combined;
        }
        if let Some((id, amount)) = &mut self.tanks[0] {
            let (dest, stored) = other.tanks[1].get_or_insert_with(|| (id.clone(), 0));
            if dest == id {
                let moved = (*amount).min(CAPACITY - *stored);
                *stored += moved;
                *amount -= moved;
                if *amount == 0 {
                    self.tanks[0] = None;
                }
            }
        }
        Ok(())
    }
    fn store(&self, host: &dyn ServerHost, data: &mut Compound) -> Result<(), Text> {
        self.battery.store(data);
        let mut items = Vec::new();
        for (i, item) in self.items.iter().enumerate() {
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
        if self.tanks.iter().any(Option::is_some) || data.contains_key(&"fluids".into()) {
            let tanks = self
                .tanks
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
        Ok(())
    }
}

// The Java solo inventory and tank hold received cargo. Move them once into
// native slot 1, leaving slot 0 (outgoing) and unrelated metadata untouched.
// Never consume a second copy when both saves already describe the same item.
pub(super) fn migrate(host: &dyn ServerHost, data: &Compound) -> Option<Compound> {
    let item = match data.get(&"Inventory".into()) {
        Some(Tag::Compound(inv)) if inv.contains_key(&"item".into()) => {
            if inv.get(&"index".into()) != Some(&Tag::Int(0)) {
                return None;
            }
            let Tag::Compound(item) = inv.get(&"item".into())? else {
                return None;
            };
            let stack = sublevel::decode_stack(host, item).ok()?;
            if stack.count() == 0
                || stack.count() > host.max_stack_size(stack.item())?.min(64)
                || item.contains_key(&"Slot".into())
            {
                return None;
            }
            Some((item, stack))
        }
        _ => None,
    };
    let fluid = match data.get(&"Tank".into()) {
        Some(Tag::Compound(tank)) if tank.contains_key(&"Amount".into()) => {
            let n = match tank.get(&"Amount".into())? {
                Tag::Long(n) => i32::try_from(*n).ok()?,
                Tag::Int(n) => *n,
                _ => return None,
            };
            if n == 0 {
                None
            } else {
                let Tag::Compound(variant) = tank.get(&"Variant".into())? else {
                    return None;
                };
                let Tag::String(name) = variant.get(&"Fluid".into())? else {
                    return None;
                };
                let id = name.to_string_lossy();
                if !(1..=CAPACITY).contains(&n)
                    || id == "minecraft:empty"
                    || host.fluid_key(&id).is_none()
                {
                    return None;
                }
                // A native tank cannot round-trip a non-empty data component patch.
                if let Some(value) = variant.get(&"data".into())
                    && !matches!(value, Tag::Compound(patch) if patch.is_empty())
                {
                    return None;
                }
                Some((id, n))
            }
        }
        _ => None,
    };
    if item.is_none() && fluid.is_none() {
        return None;
    }
    let native = Buffer::read(host, data).ok()?;
    let mut output = data.clone();
    if let Some((raw, stack)) = item {
        match &native.items[1] {
            Some(other) if *other != stack => return None,
            Some(_) => {}
            None => {
                let mut tag = raw.clone();
                tag.insert("Slot".into(), Tag::Byte(1));
                let Tag::List(list) = output
                    .entry("Items".into())
                    .or_insert_with(|| Tag::List(Vec::new()))
                else {
                    return None;
                };
                list.push(Tag::Compound(tag));
            }
        }
        let Tag::Compound(inv) = output.get_mut(&"Inventory".into())? else {
            return None;
        };
        inv.remove(&"item".into());
    }
    if let Some((id, n)) = fluid {
        match &native.tanks[1] {
            Some((other, count)) if *other != id || *count != n => return None,
            Some(_) => {}
            None => {
                let Tag::List(list) = output
                    .entry("fluids".into())
                    .or_insert_with(|| Tag::List(Vec::new()))
                else {
                    return None;
                };
                let tank = |name: &str, amount| {
                    Tag::Compound(Compound::from([
                        ("Fluid".into(), Tag::String(name.into())),
                        ("Amount".into(), Tag::Int(amount)),
                    ]))
                };
                if list.is_empty() {
                    list.push(tank("minecraft:empty", 0));
                }
                list.truncate(1);
                list.push(tank(&id, n));
            }
        }
        let Tag::Compound(tank) = output.get_mut(&"Tank".into())? else {
            return None;
        };
        tank.insert("Amount".into(), Tag::Long(0));
        let Tag::Compound(variant) = tank.get_mut(&"Variant".into())? else {
            return None;
        };
        variant.insert("Fluid".into(), Tag::String("minecraft:empty".into()));
    }
    Some(output)
}

struct Endpoint {
    address: Address,
    before: Option<Cell>,
    index: usize,
    data: Compound,
    revision: u64,
}
impl Endpoint {
    fn capture(
        host: &dyn ServerHost,
        level: LevelRef,
        dim: &str,
        address: Address,
    ) -> Result<Self, Text> {
        let (grid, pos) = address;
        if grid == 0 {
            if !read(host, level, pos)
                .is_some_and(|s| s.name == BASE && s.flag("extended") && s.flag("powered"))
            {
                return Err(error("missing"));
            }
            let before = Cell::capture(host, level, pos)?;
            let data = before.pack(host)?.data()?.ok_or_else(|| error("cargo"))?;
            return Ok(Self {
                address,
                before: Some(before),
                index: 0,
                data,
                revision: 0,
            });
        }
        let state = lock();
        let vessel = state
            .vessels
            .get(&grid)
            .filter(|v| v.dimension == dim)
            .ok_or_else(|| error("missing"))?;
        let index = vessel
            .body
            .blocks
            .iter()
            .position(|b| b.local == pos && b.id == BASE)
            .ok_or_else(|| error("missing"))?;
        let cargo = &vessel.cargo[index];
        Ok(Self {
            address,
            before: None,
            index,
            data: cargo.data()?.unwrap_or_default(),
            revision: cargo.revision,
        })
    }
}

pub(super) fn vessel_battery(dim: &str, (grid, pos): Address) -> Option<energy::Battery> {
    let state = lock();
    let vessel = state.vessels.get(&grid).filter(|v| v.dimension == dim)?;
    let i = vessel
        .body
        .blocks
        .iter()
        .position(|b| b.local == pos && b.id == BASE)?;
    let cargo = vessel.cargo.get(i)?;
    let state = CreateState::parse(&cargo.state);
    if state.name != BASE || !state.flag("extended") || !state.flag("powered") {
        return None;
    }
    energy::Battery::read(&cargo.data().ok()?.unwrap_or_default())
}

pub(super) fn exchange(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pair: [Address; 2],
) -> Result<(), Text> {
    let a = Endpoint::capture(host, level, dim, pair[0])?;
    let b = Endpoint::capture(host, level, dim, pair[1])?;
    let mut left = Buffer::read(host, &a.data)?;
    let mut right = Buffer::read(host, &b.data)?;
    let original = left.clone();
    left.send(host, &mut right)?;
    right.send(host, &mut left)?;
    // A sender can lift between a successful FE insert and the next exchange.
    // Only its reservation for the exact locked peer may cross the joint.
    left.battery.send(b.address, &mut right.battery);
    right.battery.send(a.address, &mut left.battery);
    if original == left {
        return Ok(());
    }
    let mut edits = Vec::new();
    let mut updates = Vec::new();
    for (endpoint, buffer) in [(a, left), (b, right)] {
        let mut data = endpoint.data;
        buffer.store(host, &mut data)?;
        if let Some(before) = endpoint.before {
            let after = Cell::empty_with_data(before.state, data);
            edits.push(Edit {
                pos: endpoint.address.1,
                before,
                after,
            });
        } else {
            updates.push((endpoint.address, endpoint.index, endpoint.revision, data));
        }
    }
    // Do not hold the vessel mutex during world callbacks. Refusal to write a
    // block entity, a stale cargo revision or disk failure restores both ends.
    transfer::apply(host, level, &edits, |host| {
        if updates.is_empty() {
            return Ok(());
        }
        let mut state = lock();
        let mut next = state.clone();
        for ((grid, pos), i, revision, data) in updates {
            let vessel = next
                .vessels
                .get_mut(&grid)
                .filter(|v| v.dimension == dim)
                .ok_or_else(|| error("missing"))?;
            let cargo = vessel
                .cargo
                .get_mut(i)
                .filter(|c| {
                    c.revision == revision
                        && c.state.split('[').next() == Some(BASE)
                        && vessel.body.blocks[i].local == pos
                })
                .ok_or_else(|| error("cargo"))?;
            cargo.replace_data(&data)?;
            cargo.revision = cargo.revision.wrapping_add(1);
        }
        persist(host, &next)?;
        *state = next;
        Ok(())
    })
}
