//! Local block coordinates and saved entities belong to one vessel. Rebuild the
//! physics view from cargo on assembly and load, including pre-kinetics saves.
use super::{ActiveVessel, CargoBlock, CreateState, RigidContraption, Text, error};
use super::{HashMap, Pos};
use aeronautics_physics::math::quat_rotate_inv;
use aeronautics_physics::{BlockCell, mass::Machine};
use create_kinetics::rules::windmill;
use create_kinetics::{Axis, generators, rules::large_water_wheel};
use mod_api::{Compound, LevelRef, ServerHost, Tag};
use mod_api::{ItemStack, PlayerRef};

pub(super) fn decode_stack(host: &dyn ServerHost, item: &Compound) -> Result<ItemStack, Text> {
    if let Some(count) = item.get(&"Count".into()) {
        if item.contains_key(&"count".into()) || item.contains_key(&"tag".into()) {
            return Err(error("cargo"));
        }
        let mut normalized = item.clone();
        normalized.insert("count".into(), count.clone());
        return ItemStack::from_nbt(host, &normalized).ok_or_else(|| error("cargo"));
    }
    ItemStack::from_nbt(host, item).ok_or_else(|| error("cargo"))
}

pub(super) fn read_single(
    host: &dyn ServerHost,
    data: &Compound,
) -> Result<Option<ItemStack>, Text> {
    let Some(Tag::List(items)) = data.get(&"Items".into()) else {
        return if data.contains_key(&"Items".into()) {
            Err(error("cargo"))
        } else {
            Ok(None)
        };
    };
    match items.as_slice() {
        [] => Ok(None),
        [Tag::Compound(item)] if saved_slot(item) == Some(0) => decode_stack(host, item).map(Some),
        _ => Err(error("cargo")),
    }
}

pub(super) fn write_single(
    host: &dyn ServerHost,
    data: &mut Compound,
    stack: Option<&ItemStack>,
) -> Result<(), Text> {
    if let Some(stack) = stack {
        let mut item = stack.to_nbt(host).ok_or_else(|| error("cargo"))?;
        item.insert("Slot".into(), Tag::Byte(0));
        data.insert("Items".into(), Tag::List(vec![Tag::Compound(item)]));
    } else {
        data.remove(&"Items".into());
    }
    Ok(())
}

pub(super) fn saved_slot(tag: &Compound) -> Option<u8> {
    match tag.get(&"Slot".into())? {
        Tag::Byte(value) if *value >= 0 => u8::try_from(*value).ok(),
        Tag::Int(value) => u8::try_from(*value).ok(),
        _ => None,
    }
}

pub(super) enum Move {
    Set(Option<ItemStack>),
    Give(ItemStack),
}

/// Plan both halves before writing the player's slot. Keep stack components
/// and arbitrary machine tags intact, even if the same item has another name.
pub(super) fn move_stack(
    host: &dyn ServerHost,
    player: PlayerRef,
    cargo: &mut CargoBlock,
    id: &str,
    from_player: bool,
    slot: u8,
    half: bool,
) -> Option<Move> {
    let mut data = cargo.data().ok()??;
    // A pipe reservation may have lifted with its sender. The target and
    // outgoing slot must survive together until delivery or ground recovery.
    if id == super::dock::BASE
        && (from_player || slot == 0)
        && data.contains_key(&super::dock::items::TARGET.into())
    {
        return None;
    }
    let single = crate::placement::auger::is_auger(id)
        || super::optics::handles(id)
        || super::portable_engine::handles(id);
    let inputs = match id {
        _ if single => 1,
        "create:millstone" | "create:depot" | super::dock::BASE => 1,
        "create:basin" => 9,
        _ => 27,
    };
    let mut slots = std::collections::BTreeMap::new();
    if let Some(list) = data.get(&"Items".into()) {
        let Tag::List(entries) = list else {
            return None;
        };
        for entry in entries {
            let Tag::Compound(c) = entry else { return None };
            let index = u8::try_from(number(c, "Slot")?).ok()?;
            if index >= 27
                || (single && index != 0)
                || (id == super::dock::BASE && index >= 2)
                || slots.insert(index, c.clone()).is_some()
            {
                return None;
            }
        }
    }
    let amount = |n: u32| if half { n.div_ceil(2) } else { n };
    let change = if from_player {
        if slot >= 36 {
            return None;
        }
        let (_, stack) = player
            .inventory_slots(host)?
            .into_iter()
            .find(|(i, _)| *i == u32::from(slot))?;
        if super::portable_engine::handles(id)
            && super::portable_engine::fuel_time(host, &stack) <= 0
        {
            return None;
        }
        let limit = host.max_stack_size(stack.item())?.min(64);
        let mut remaining = amount(stack.count());
        for (_, tag) in slots.range_mut(..inputs) {
            let other = ItemStack::from_nbt(host, tag)?;
            if stack.is_stackable_with(&other) {
                let add = remaining.min(limit.saturating_sub(other.count()));
                tag.insert("count".into(), Tag::Int((other.count() + add) as i32));
                remaining -= add;
            }
        }
        for i in 0..inputs {
            if remaining == 0 {
                break;
            }
            if slots.contains_key(&i) {
                continue;
            }
            let mut tag = stack.to_nbt(host)?;
            let add = remaining.min(limit);
            tag.insert("count".into(), Tag::Int(add as i32));
            tag.insert("Slot".into(), Tag::Byte(i as i8));
            slots.insert(i, tag);
            remaining -= add;
        }
        let moved = amount(stack.count()) - remaining;
        if moved == 0 {
            return None;
        }
        Move::Set(stack.shrink(moved))
    } else {
        let entry = slots.get_mut(&slot)?;
        let stack = ItemStack::from_nbt(host, entry)?;
        let room =
            super::player_room_for_item(host, player, &stack, host.max_stack_size(stack.item())?);
        let count = amount(stack.count()).min(room);
        let split = stack.split(count);
        if let Some(rest) = split.remainder {
            entry.insert("count".into(), Tag::Int(rest.count() as i32));
        } else {
            slots.remove(&slot);
        }
        Move::Give(split.taken?)
    };
    if crate::placement::auger::is_auger(id) {
        data.remove(&super::auger::AUGER_PROGRESS.into());
    }
    cargo.store_slots(data, slots).ok()?;
    Some(change)
}

pub(super) fn number(data: &Compound, key: &str) -> Option<i32> {
    match data.get(&key.into())? {
        Tag::Int(n) => Some(*n),
        Tag::Byte(n) => Some(i32::from(*n)),
        Tag::Float(bits) => {
            let n = f32::from_bits(*bits);
            n.is_finite().then_some(n as i32)
        }
        _ => None,
    }
}

fn ballast_fill(data: &Compound) -> f64 {
    let amount = super::ballast::water_amount(data).unwrap_or_default();
    f64::from(amount.clamp(0, super::ballast::CAPACITY)) / f64::from(super::ballast::CAPACITY)
}

pub(super) fn project(cell: &mut BlockCell, cargo: &CargoBlock) -> Result<(), Text> {
    if cell.id != "minecraft:comparator"
        && !cell.id.starts_with("create:")
        && !cell.id.starts_with("create_connected:")
        && !cell.id.starts_with("aeronautics:")
        && !cell.id.starts_with("simulated:")
        && !cell.id.starts_with("create_submarine:")
        && !cell.id.starts_with("create_aviate:")
        && !cell.id.starts_with("offroad:")
    {
        return Ok(());
    }
    let state = CreateState::parse(&cargo.state);
    if state.name != cell.id {
        return Err(error("cargo"));
    }
    if cell.id == "minecraft:comparator" {
        // Mode travels in the block state, including for pre-existing vessels.
        cell.machine = Some(Box::new(Machine {
            properties: state.props,
            ..Default::default()
        }));
        return Ok(());
    }
    // Older saves captured full cubes. Use the same oriented shape table as
    // the ground importer, keeping outline-only pieces out of Rapier.
    if let Some(boxes) = crate::shapes::block_boxes(&cell.id, &cargo.state, true) {
        cell.shape = Some(boxes);
    }
    let outline = crate::shapes::vessel_outline(&cell.id, &cargo.state)
        .filter(|boxes| Some(boxes) != cell.shape.as_ref());
    let data = cargo.data()?.unwrap_or_default();
    let powered = state.flag("powered");
    let mut m = Machine {
        outline,
        properties: state.props,
        target: number(&data, "ScrollValue").or_else(|| number(&data, "GeneratedSpeed")),
        ..Default::default()
    };
    let int = |key| number(&data, key).unwrap_or_default();
    if cell.id.starts_with("create_aviate:") {
        super::aviate::project(cell, &mut m, &data)?;
    }
    match cell.id.as_str() {
        "create:mechanical_press" | "create:mechanical_mixer" if int("Running") != 0 => {
            m.stroke = Some((
                int("Ticks").clamp(0, 300) as u16,
                int("Mode").clamp(0, 2) as u8,
            ));
        }
        "create:hand_crank"
        | "create_connected:crank_wheel"
        | "create_connected:large_crank_wheel" => {
            m.crank_ticks = int("InUse").clamp(0, create_kinetics::generators::CRANK_TICKS);
            m.backwards = int("Backwards") != 0;
        }
        id if super::portable_engine::handles(id) => {
            m.generated = super::portable_engine::rpm(&data) as f32;
        }
        super::ballast::TANK => {
            m.ballast_fill = ballast_fill(&data);
        }
        id if super::optics::handles(id) => super::optics::project(id, powered, &data, &mut m),
        id if aeronautics_physics::handle::is_handle(id) => {
            aeronautics_physics::handle::project(&mut m);
        }
        super::steam_vent::BLOCK => {
            cell.powered = powered;
            m.signal = super::steam_vent::strength(&data, super::steam_vent::EFFECTIVE);
            m.target = Some(super::steam_vent::volume(&data));
        }
        super::burner::BLOCK => {
            cell.powered = powered;
            m.target = Some(super::burner::volume(crate::interact::VALUE_HOT_AIR, &data));
        }
        super::magnet::BLOCK | super::analog::BLOCK => cell.powered = powered,
        super::gimbal::BLOCK => super::gimbal::project(&mut m, &data),
        super::navigation::BLOCK => super::navigation::project(&mut m, &data),
        id if super::receiver::is_receiver(id) => {
            cell.powered = powered;
            m.signal = super::receiver::output(&data);
        }
        super::inductor::BLOCK | super::inductor::ACCUMULATOR => {
            cell.powered = powered;
            m.target = Some(super::inductor::delay(&cell.id, &data));
            m.signal = int("OutputSignal").clamp(0, 15) as u8;
        }
        super::torsion::BLOCK => {
            (m.generated, m.turn_angle) = super::torsion::drive(&data);
            m.target = Some(super::torsion::limit(&data));
            m.torsion_reading = create_kinetics::Dir::from_name(cell.facing.as_str())
                .and_then(|face| super::torsion::comparator(face, &data))
                .map(|(side, power)| (side.normal(), power));
        }
        "create:analog_lever" => m.signal = int("State").clamp(0, 15) as u8,
        "create:sequenced_gearshift" => {
            (m.modifier, m.turn_angle) = mod_create::sublevel::sequenced_output(&data);
        }
        "create:windmill_bearing" if int("Running") != 0 => {
            if let Some(Tag::Compound(moving)) = data.get(&"Contraption".into()) {
                let sails = number(moving, "Sails").unwrap_or_default();
                m.generated = windmill::generated_speed(
                    windmill::check_sails(sails).is_ok(),
                    sails,
                    windmill::Rotation::from_value(int("ScrollValue")),
                );
            }
        }
        "create:chain_conveyor" => {
            if let Some(Tag::List(offsets)) = data.get(&"Connections".into()) {
                for offset in offsets {
                    if let Tag::IntArray(v) = offset
                        && v.len() == 3
                        && v.iter()
                            .all(|n| n.unsigned_abs() <= super::MAX_BLOCKS as u32)
                    {
                        m.links.push([0, 1, 2].map(|i| cell.local[i] + v[i]));
                    }
                }
            }
        }
        _ => {}
    }
    cell.machine = Some(Box::new(m));
    Ok(())
}

pub(super) fn project_with_inventory(
    host: &dyn ServerHost,
    cell: &mut BlockCell,
    cargo: &CargoBlock,
) -> Result<(), Text> {
    project(cell, cargo)?;
    if super::portable_engine::handles(&cell.id)
        && let Some(m) = &mut cell.machine
    {
        let data = cargo.data()?.unwrap_or_default();
        let stack = read_single(host, &data)?;
        m.signal = super::portable_engine::comparator(host, &data, stack.as_ref());
    }
    Ok(())
}

pub(super) fn restore(
    host: &dyn ServerHost,
    body: &mut RigidContraption,
    cargo: &mut [CargoBlock],
) -> Result<(), Text> {
    if body.blocks.len() != cargo.len() {
        return Err(error("cargo"));
    }
    super::auger::reconnect(body, cargo)?;
    for (cell, saved) in body.blocks.iter_mut().zip(cargo) {
        // Older vessels may carry the Java chaser or just the settled block state.
        if cell.id == super::dock::BASE {
            super::dock::restore_cargo(host, cell, saved)?;
        }
        if (crate::placement::auger::is_auger(&cell.id)
            || aeronautics_physics::aviate::hub_limit(&cell.id).is_some()
            || cell.id == aeronautics_physics::aviate::MOTOR
            || aeronautics_physics::aviate::cylinders(&cell.id).is_some()
            || super::aviate::hose_host(&cell.id)
            || super::portable_engine::handles(&cell.id)
            || cell.id == super::ballast::TANK)
            && saved.data()?.is_none()
        {
            saved.replace_data(&Compound::new())?;
        }
        // Upgrade vessels carrying these as plain blocks before their first landing.
        if matches!(
            cell.id.as_str(),
            super::cannon::BLOCK
                | super::torsion::BLOCK
                | super::inductor::BLOCK
                | super::inductor::ACCUMULATOR
                | super::gearshift::BLOCK
                | super::navigation::BLOCK
                | super::gimbal::BLOCK
                | super::magnet::BLOCK
                | super::analog::BLOCK
                | super::steam_vent::BLOCK
                | super::burner::BLOCK
                | super::optics::OPTICAL
                | super::optics::LASER
                | super::optics::POINTER
        ) && saved.data()?.is_none()
        {
            let data = if super::optics::handles(&cell.id) {
                super::optics::initial(&cell.id)
            } else if cell.id == super::steam_vent::BLOCK {
                super::steam_vent::initial()
            } else if cell.id == super::burner::BLOCK {
                super::burner::initial()
            } else if cell.id == super::analog::BLOCK {
                super::analog::initial()
            } else if cell.id == super::magnet::BLOCK {
                super::magnet::initial()
            } else {
                super::sensors::initial(&cell.id)
            };
            saved.replace_data(&data)?;
        }
        if cell.id == super::typewriter::BLOCK {
            super::typewriter::restore(cell, saved)?;
        }
        super::tires::restore(cell, saved)?;
        project_with_inventory(host, cell, saved)?;
    }
    super::borehead::connect(body);
    Ok(())
}

/// Sample the moving rim at world positions, then rotate the current into the axle frame.
pub(super) fn sample_water(body: &mut RigidContraption, host: &dyn ServerHost, level: LevelRef) {
    for i in 0..body.blocks.len() {
        let cell = &body.blocks[i];
        let large = cell.id == "create:large_water_wheel";
        if !large && cell.id != "create:water_wheel" {
            continue;
        }
        let Some(m) = &cell.machine else { continue };
        let Some(axis) = m.get("axis").and_then(Axis::from_name) else {
            continue;
        };
        let flow = |offset: [i32; 3]| {
            let local = [0, 1, 2].map(|a| f64::from(cell.local[a] + offset[a]) + 0.5);
            let at = body.local_to_world(local).map(|p| p.floor() as i32);
            let current = level
                .fluid_flow(host, at)
                .map_or([0.; 3], |v| [v.x, v.y, v.z]);
            quat_rotate_inv(body.orientation, current)
        };
        let rpm = if large {
            large_water_wheel::speed(large_water_wheel::score(axis, flow))
        } else {
            generators::wheel_speed(generators::wheel_score(axis, flow))
        };
        if let Some(m) = &mut body.blocks[i].machine {
            m.generated = rpm;
        }
    }
}

/// Stage just the machine cargo outside the live vessel. A failure to encode
/// any record discards the entire tick, including both sides of item transfers.
#[derive(Default)]
pub(super) struct Batch {
    pub(super) hose_pulses: Vec<(u16, u16, u8)>,
    hoses: HashMap<Pos, (super::aviate::hose::Kind, CargoBlock)>,
    dimension: String,
    link_level: u8,
    records: Vec<(usize, CargoBlock)>,
    recoil: super::cannon::Recoil,
    cakes: super::portable_engine::Cakes,
}

impl Batch {
    pub(super) fn capture(v: &ActiveVessel) -> Self {
        let mut hoses = HashMap::new();
        let mut cakes = super::portable_engine::Cakes::default();
        let records = v
            .body
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(i, cell)| {
                use super::aviate::hose::{self, Kind};
                if let Some(kind @ (Kind::Hook | Kind::Radiator)) = hose::kind(&cell.id) {
                    hoses.insert(cell.local, (kind, v.cargo[i].clone()));
                    return None;
                }
                if cell.id == "minecraft:cake" {
                    cakes.capture(v, i);
                }
                (cell.id.starts_with("create:")
                    || cell.id.starts_with("create_connected:")
                    || aeronautics_physics::aviate::cylinders(&cell.id).is_some()
                    || super::receiver::is_receiver(&cell.id)
                    || super::sensors::handles(&cell.id)
                    || super::optics::handles(&cell.id)
                    || super::portable_engine::handles(&cell.id)
                    || cell.id.starts_with("create_submarine:")
                    || matches!(
                        cell.id.as_str(),
                        super::cannon::BLOCK
                            | super::torsion::BLOCK
                            | super::inductor::BLOCK
                            | super::inductor::ACCUMULATOR
                            | super::gearshift::BLOCK
                            | super::steam_vent::BLOCK
                            | super::burner::BLOCK
                            | super::magnet::BLOCK
                            | super::analog::BLOCK
                    ))
                .then(|| (i, v.cargo[i].clone()))
            })
            .collect();
        Self {
            hoses,
            dimension: v.dimension.clone(),
            link_level: super::link_level_of(&v.dimension),
            records,
            cakes,
            ..Self::default()
        }
    }

    pub(super) fn sample_steam(&self, body: &mut RigidContraption) {
        super::steam_vent::sample(body, &self.records);
    }

    pub(super) fn sample_optics(
        &self,
        host: &dyn ServerHost,
        level: LevelRef,
        body: &RigidContraption,
        vessels: &[(u64, &RigidContraption)],
    ) -> super::optics::VesselRays {
        super::optics::VesselRays::sample(host, level, body, &self.records, vessels)
    }

    #[cfg(test)]
    pub(super) fn tick(
        self,
        host: &mut dyn ServerHost,
        body: &mut RigidContraption,
    ) -> Result<Self, Text> {
        let rays = host
            .level(&self.dimension)
            .map(|level| self.sample_optics(host, level, body, &[(body.id, body)]))
            .unwrap_or_default();
        let pointers: Vec<_> = rays.readings().collect();
        self.tick_with_optics(host, body, &rays, &pointers)
    }

    pub(super) fn tick_with_optics(
        mut self,
        host: &mut dyn ServerHost,
        body: &mut RigidContraption,
        rays: &super::optics::VesselRays,
        pointers: &[super::optics::PointerReading],
    ) -> Result<Self, Text> {
        if self.records.is_empty() && self.hoses.is_empty() {
            return Ok(self);
        }
        let mut shots = Vec::new();
        let dimension = self.dimension.clone();
        let link_level = self.link_level;
        let mut cakes = std::mem::take(&mut self.cakes);
        if !cakes.is_empty()
            && host
                .level(&dimension)
                .and_then(|level| level.game_time(host))
                .is_none_or(|t| t.rem_euclid(60) != 0)
        {
            cakes = Default::default();
        }
        let mut exhaust = Vec::new();
        let mut hose_pulses = Vec::new();
        let mut records = self.prepare(
            host,
            body,
            &mut shots,
            rays,
            pointers,
            &mut cakes,
            &mut exhaust,
            &mut hose_pulses,
        )?;
        // Project all records before exposing even the first machine change.
        let projected = records
            .iter()
            .filter(|(index, _)| body.blocks[*index].id != super::cannon::BLOCK)
            .map(|(index, cargo)| {
                let mut cell = body.blocks[*index].clone();
                project_with_inventory(host, &mut cell, cargo)?;
                Ok((*index, cell.machine, cell.powered))
            })
            .collect::<Result<Vec<_>, Text>>()?;
        // A rejected cargo batch must not fire any of its staged exhaust.
        if !exhaust.is_empty()
            && let Some(level) = host.level(&dimension)
        {
            for (index, burst) in exhaust {
                let block = &body.blocks[index];
                burst.emit(
                    host,
                    level,
                    body.local_to_world(block.local.map(|i| f64::from(i) + 0.5)),
                    block.facing.unit(),
                    |v| aeronautics_physics::quat_rotate(body.orientation, v),
                );
            }
        }
        // A change between two positive levels does not change the block
        // state. Keep the analog reading for landing independently of NBT.
        for block in &mut body.blocks {
            if block.id == super::burner::BLOCK {
                block.heat = body.onboard.signals.get(&block.local).copied().unwrap_or(0);
            }
        }
        for (index, machine, powered) in projected {
            let block = &body.blocks[index];
            if block.id == super::steam_vent::BLOCK
                && let Some(level) = host.level(&dimension)
            {
                super::steam_vent::transition(
                    host,
                    level,
                    body.local_to_world(block.local.map(|n| f64::from(n) + 0.5)),
                    block.machine.as_ref().map_or(0, |m| m.signal),
                    machine.as_ref().map_or(0, |m| m.signal),
                );
            }
            if super::portable_engine::handles(&block.id) {
                let lit = |m: &Machine| {
                    m.properties
                        .iter()
                        .any(|(key, value)| key == "lit" && value == "true")
                };
                if machine.as_deref().is_some_and(lit)
                    && !block.machine.as_deref().is_some_and(lit)
                    && let Some(level) = host.level(&dimension)
                {
                    crate::fx::engine::activate(
                        host,
                        level,
                        body.local_to_world(block.local.map(|n| f64::from(n) + 0.5)),
                        aeronautics_physics::quat_rotate(body.orientation, block.facing.unit()),
                        aeronautics_physics::quat_rotate(body.orientation, [0., 1., 0.]),
                    );
                }
            }
            body.blocks[index].powered = powered;
            body.blocks[index].machine = machine;
        }
        // All machine data is now encodable. A failed summon leaves that
        // cannon's original ammo and timer in place for a later tick.
        let mut recoil = super::cannon::Recoil::default();
        records.extend(
            shots
                .into_iter()
                .filter_map(|shot| shot.fire(host, &mut recoil)),
        );
        for (index, cargo) in &records {
            let cell = &mut body.blocks[*index];
            if matches!(
                cell.id.as_str(),
                super::cannon::BLOCK | super::torsion::BLOCK
            ) {
                let state = CreateState::parse(&cargo.state);
                cell.powered = state.flag("powered");
                if let Some(machine) = &mut cell.machine {
                    machine.properties = state.props;
                }
            }
        }
        cakes.play(host, &dimension);
        Ok(Self {
            hoses: HashMap::new(),
            hose_pulses,
            dimension,
            cakes,
            link_level,
            records,
            recoil,
        })
    }

    fn prepare(
        mut self,
        host: &mut dyn ServerHost,
        body: &mut RigidContraption,
        shots: &mut Vec<super::cannon::Discharge>,
        rays: &super::optics::VesselRays,
        pointers: &[super::optics::PointerReading],
        cakes: &mut super::portable_engine::Cakes,
        exhaust: &mut Vec<(usize, super::aviate::Burst)>,
        hose_pulses: &mut Vec<(u16, u16, u8)>,
    ) -> Result<Vec<(usize, CargoBlock)>, Text> {
        let mut level = mod_create::sublevel::Sublevel::default();
        let mut cooling_grid: Option<super::aviate::CoolingGrid> = None;
        let mut records = std::collections::BTreeMap::new();
        let mut updates = Vec::new();
        let filled = super::aviate::hose_flow::vessel(
            host,
            body,
            &self.hoses,
            &mut self.records,
            &mut updates,
            hose_pulses,
        )?;
        for (index, cargo) in self.records {
            let cell = &body.blocks[index];
            if cell.id == super::cannon::BLOCK {
                if let Some(cargo) = super::cannon::tick(host, body, index, cargo, shots)? {
                    updates.push((index, cargo));
                }
                continue;
            }
            if cell.id == super::torsion::BLOCK {
                if let Some(cargo) = super::torsion::tick(body, index, cargo)? {
                    updates.push((index, cargo));
                }
                continue;
            }
            if cell.id == super::burner::BLOCK {
                let signal = body.onboard.signals.get(&cell.local).copied().unwrap_or(0);
                if let Some(update) = super::burner::tick_vessel(cargo, signal) {
                    updates.push((index, update));
                }
                continue;
            }
            if cell.id == super::steam_vent::BLOCK {
                let raw = body.onboard.signals.get(&cell.local).copied().unwrap_or(0);
                let effective = body
                    .onboard
                    .steam_signals
                    .get(&cell.local)
                    .copied()
                    .unwrap_or(0);
                if let Some(update) = super::steam_vent::tick_vessel(cargo, raw, effective)? {
                    updates.push((index, update));
                }
                continue;
            }
            if cell.id == super::magnet::BLOCK {
                let signal = body.onboard.signals.get(&cell.local).copied().unwrap_or(0);
                if let Some(update) = super::magnet::tick_vessel(cargo, signal)? {
                    updates.push((index, update));
                }
                continue;
            }
            if cell.id == super::analog::BLOCK {
                let signal = body.onboard.signals.get(&cell.local).copied().unwrap_or(0);
                let oversaturated = body.onboard.oversaturated.contains(&cell.local);
                if let Some(update) = super::analog::tick_vessel(cargo, signal, oversaturated)? {
                    updates.push((index, update));
                }
                continue;
            }
            if cell.id == super::gearshift::BLOCK {
                let inputs = body
                    .onboard
                    .gearshift_inputs
                    .get(&cell.local)
                    .copied()
                    .unwrap_or_default();
                if let Some(update) = super::gearshift::tick(cargo, inputs) {
                    updates.push((index, update));
                }
                continue;
            }
            if aeronautics_physics::aviate::cylinders(&cell.id).is_some() {
                let mut cargo = cargo;
                let (update, burst) = super::aviate::tick_vessel(
                    host,
                    host.level(&self.dimension),
                    &mut cooling_grid,
                    &self.hoses,
                    body,
                    cell,
                    &mut cargo,
                )?;
                if burst.active() {
                    exhaust.push((index, burst));
                }
                if update || filled.contains(&index) {
                    updates.push((index, cargo));
                }
                continue;
            }
            if super::portable_engine::handles(&cell.id) {
                let mut next = cargo;
                let changed = super::portable_engine::tick(host, &mut next)?;
                if cakes.feed(body, index, &mut next)? || changed {
                    updates.push((index, next));
                }
                continue;
            }
            if super::optics::handles(&cell.id) {
                if let Some(update) =
                    super::optics::tick_vessel(&self.dimension, body, index, rays, pointers, cargo)?
                {
                    updates.push((index, update));
                }
                continue;
            }

            if super::sensors::handles(&cell.id) {
                let update = match cell.id.as_str() {
                    super::gimbal::BLOCK => super::gimbal::tick(body, cargo)?,
                    super::navigation::BLOCK => {
                        super::navigation::sample(host, &self.dimension, body, index, cargo)?
                    }
                    _ => None,
                };
                if let Some(update) = update {
                    updates.push((index, update));
                }
                continue;
            }
            if super::receiver::is_receiver(&cell.id) {
                if let Some(update) = super::receiver::tick(body, index, cargo, self.link_level)? {
                    updates.push((index, update));
                }
                continue;
            }
            if super::inductor::timed(&cell.id) {
                if let Some(cargo) = super::inductor::tick(body, index, cargo)? {
                    updates.push((index, cargo));
                }
                continue;
            }
            if !body.onboard.solution.speeds.contains_key(&cell.local)
                && !mod_create::sublevel::processes(&cell.id)
            {
                continue;
            }
            let Some(data) = cargo.data()? else { continue };
            if !level.insert(
                cell.local,
                CreateState::parse(&cargo.state),
                Some(data.clone()),
            ) {
                return Err(error("cargo"));
            }
            records.insert(cell.local, (index, cargo, data));
        }
        if records.is_empty() {
            return Ok(updates);
        }
        for cell in &body.blocks {
            if !records.contains_key(&cell.local) {
                let mut state = CreateState::new(&cell.id);
                if let Some(m) = &cell.machine {
                    state.props.clone_from(&m.properties);
                }
                level.insert(cell.local, state, None);
            }
        }
        if !level.tick(host, &body.onboard.solution, &body.onboard.signals) {
            return Ok(updates);
        }
        for (pos, state, data) in level.into_entities() {
            let (index, mut cargo, before) = records.remove(&pos).ok_or_else(|| error("cargo"))?;
            let text = state.text();
            if data == before && text == cargo.state {
                continue;
            }
            if data.get(&"Items".into()) != before.get(&"Items".into()) {
                cargo.revision += 1;
            }
            cargo.state = text;
            cargo.replace_data(&data)?;
            updates.push((index, cargo));
        }
        Ok(updates)
    }

    /// Timer and inventory changes need a pose packet even when the hull is at rest.
    pub(super) fn updates_cannon(&self, body: &RigidContraption) -> bool {
        self.records
            .iter()
            .any(|(i, _)| body.blocks[*i].id == super::cannon::BLOCK)
    }

    pub(super) fn first_removal(&self) -> Option<usize> {
        self.cakes.removal()
    }

    pub(super) fn apply(self, v: &mut ActiveVessel) -> bool {
        let mut geometry_changed = false;
        v.recoil.merge(self.recoil);
        for (index, cargo) in self.records {
            geometry_changed |= v.cargo[index].state != cargo.state;
            v.cargo[index] = cargo;
        }
        self.cakes.apply(v) || geometry_changed
    }
}

pub(super) fn configure(
    cell: &mut BlockCell,
    cargo: &mut CargoBlock,
    setting: i32,
) -> Result<(), Text> {
    let mut data = cargo.data()?.ok_or_else(|| error("cargo"))?;
    match cell.id.as_str() {
        "create:hand_crank"
        | "create_connected:crank_wheel"
        | "create_connected:large_crank_wheel" => {
            data.insert("InUse".into(), Tag::Int(generators::CRANK_TICKS));
            data.insert("Backwards".into(), Tag::Byte(i8::from(setting < 0)));
        }
        super::torsion::BLOCK if (1..=360).contains(&setting) => {
            data.insert("ScrollValue".into(), Tag::Int(setting));
        }
        "create:analog_lever" if (0..=15).contains(&setting) => {
            data.insert("State".into(), Tag::Int(setting));
        }
        "create:creative_motor" | "create:rotation_speed_controller"
            if (-256..=256).contains(&setting) =>
        {
            data.insert("ScrollValue".into(), Tag::Int(setting));
        }
        _ => return Err(error("state")),
    }
    cargo.replace_data(&data)?;
    project(cell, cargo)
}

pub(super) fn instruments(body: &RigidContraption) -> super::ServerMsg {
    let net = &body.onboard;
    let solution = &net.solution;
    let jammed: std::collections::HashSet<_> = solution
        .breaks
        .iter()
        .filter_map(|p| solution.network_of.get(p).copied())
        .collect();
    let readings = body
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(i, cell)| {
            let pos = &cell.local;
            let layout = cell
                .machine
                .as_ref()
                .and_then(|m| m.rotor)
                .map(|r| r.layout)
                .filter(|l| l.sizes[0] != 0);
            let blade = body.blade_rpm(*pos);
            let cutter = body.cutter_drive(*pos);
            if blade.is_none()
                && cutter.is_none()
                && !net.drives.contains_key(pos)
                && layout.is_none()
                && crate::rotor_id(&cell.id)
            {
                return None;
            }
            let network = solution.network_of.get(pos);
            let stats = network.map(|&id| solution.networks[id]);
            let rpm = cutter
                .map(|c| c.0)
                .or(blade)
                .or_else(|| net.drives.get(pos).copied())
                .or_else(|| solution.speeds.get(pos).copied())
                .or(layout.map(|_| 0.))?;
            let angle = cutter.map(|c| c.1).unwrap_or_else(|| {
                body.rotor_angles
                    .binary_search_by_key(pos, |(p, _)| *p)
                    .map_or(0., |i| body.rotor_angles[i].1)
            });
            let stroke = cell.machine.as_ref().and_then(|m| m.stroke);
            Some(crate::net::DriveReading {
                index: i as u16,
                layout,
                gyro: body.gyro_axis(*pos).map(|v| v.map(|n| n as f32)),
                rpm,
                angle,
                stroke,
                stress: stats.map_or(0., |s| s.stress),
                capacity: stats.map_or(0., |s| s.capacity),
                stalled: cutter.is_some_and(|c| c.2)
                    || stats.is_some_and(|s| s.overstressed)
                    || network.is_some_and(|id| jammed.contains(id)),
            })
        })
        .collect();
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(1);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    super::ServerMsg::Drives {
        vessel_id: body.id,
        sequence,
        readings,
    }
}

#[cfg(test)]
mod ballast_tests {
    use super::*;

    fn imported(fluid_id: &str, amount: i32) -> Compound {
        let fluid = Compound::from([
            ("id".into(), Tag::String(fluid_id.into())),
            ("amount".into(), Tag::Int(amount)),
        ]);
        let tank = Compound::from([("Fluid".into(), Tag::Compound(fluid))]);
        Compound::from([("Tank".into(), Tag::Compound(tank))])
    }

    #[test]
    fn ballast_fill_reads_imported_and_native_tank_shapes_and_clamps_amount() {
        assert_eq!(ballast_fill(&imported("minecraft:water", 4_000)), 0.5);
        assert_eq!(ballast_fill(&imported("minecraft:lava", 8_000)), 0.0);

        let tank = Compound::from([
            ("Fluid".into(), Tag::String("minecraft:water".into())),
            ("Amount".into(), Tag::Int(12_000)),
        ]);
        let native = Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(tank)]))]);
        assert_eq!(ballast_fill(&native), 1.0);
    }
}
