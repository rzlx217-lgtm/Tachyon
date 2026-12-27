//! Local block coordinates and saved entities belong to one vessel. Rebuild the
//! physics view from cargo on assembly and load, including pre-kinetics saves.
use super::{ActiveVessel, CargoBlock, CreateState, RigidContraption, Text, error};
use aeronautics_physics::math::quat_rotate_inv;
use aeronautics_physics::{BlockCell, mass::Machine};
use create_kinetics::rules::windmill;
use create_kinetics::{Axis, generators, rules::large_water_wheel};
use mod_api::{Compound, LevelRef, ServerHost, Tag};
use mod_api::{ItemStack, PlayerRef};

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
    let data = cargo.data().ok()??;
    let mut slots = std::collections::BTreeMap::new();
    if let Some(list) = data.get(&"Items".into()) {
        let Tag::List(entries) = list else {
            return None;
        };
        for entry in entries {
            let Tag::Compound(c) = entry else { return None };
            let index = u8::try_from(number(c, "Slot")?).ok()?;
            if index >= 27 || slots.insert(index, c.clone()).is_some() {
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
        let limit = host.max_stack_size(stack.item())?.min(64);
        let inputs = match id {
            "create:millstone" | "create:depot" => 1,
            "create:basin" => 9,
            _ => 27,
        };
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

pub(super) fn project(cell: &mut BlockCell, cargo: &CargoBlock) -> Result<(), Text> {
    if cell.id != "minecraft:comparator"
        && !cell.id.starts_with("create:")
        && !cell.id.starts_with("aeronautics:")
        && !cell.id.starts_with("simulated:")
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
    match cell.id.as_str() {
        "create:mechanical_press" | "create:mechanical_mixer" if int("Running") != 0 => {
            m.stroke = Some((
                int("Ticks").clamp(0, 300) as u16,
                int("Mode").clamp(0, 2) as u8,
            ));
        }
        "create:hand_crank" => {
            m.crank_ticks = int("InUse").clamp(0, create_kinetics::generators::CRANK_TICKS);
            m.backwards = int("Backwards") != 0;
        }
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

pub(super) fn restore(body: &mut RigidContraption, cargo: &mut [CargoBlock]) -> Result<(), Text> {
    if body.blocks.len() != cargo.len() {
        return Err(error("cargo"));
    }
    super::auger::reconnect(body, cargo)?;
    for (cell, saved) in body.blocks.iter_mut().zip(cargo) {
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
        ) && saved.data()?.is_none()
        {
            saved.replace_data(&super::sensors::initial(&cell.id))?;
        }
        super::tires::restore(cell, saved)?;
        project(cell, saved)?;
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
    dimension: String,
    link_level: u8,
    records: Vec<(usize, CargoBlock)>,
    recoil: super::cannon::Recoil,
}

impl Batch {
    pub(super) fn capture(v: &ActiveVessel) -> Self {
        let records = v
            .body
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(i, cell)| {
                (cell.id.starts_with("create:")
                    || super::receiver::is_receiver(&cell.id)
                    || super::sensors::handles(&cell.id)
                    || matches!(
                        cell.id.as_str(),
                        super::cannon::BLOCK
                            | super::torsion::BLOCK
                            | super::inductor::BLOCK
                            | super::inductor::ACCUMULATOR
                            | super::gearshift::BLOCK
                    ))
                .then(|| (i, v.cargo[i].clone()))
            })
            .collect();
        Self {
            dimension: v.dimension.clone(),
            link_level: super::link_level_of(&v.dimension),
            records,
            ..Self::default()
        }
    }

    pub(super) fn tick(
        self,
        host: &mut dyn ServerHost,
        body: &mut RigidContraption,
    ) -> Result<Self, Text> {
        if self.records.is_empty() {
            return Ok(self);
        }
        let mut shots = Vec::new();
        let dimension = self.dimension.clone();
        let link_level = self.link_level;
        let mut records = self.prepare(host, body, &mut shots)?;
        // Project all records before exposing even the first machine change.
        let projected = records
            .iter()
            .filter(|(index, _)| body.blocks[*index].id != super::cannon::BLOCK)
            .map(|(index, cargo)| {
                let mut cell = body.blocks[*index].clone();
                project(&mut cell, cargo)?;
                Ok((*index, cell.machine, cell.powered))
            })
            .collect::<Result<Vec<_>, Text>>()?;
        for (index, machine, powered) in projected {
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
        Ok(Self {
            dimension,
            link_level,
            records,
            recoil,
        })
    }

    fn prepare(
        self,
        host: &mut dyn ServerHost,
        body: &mut RigidContraption,
        shots: &mut Vec<super::cannon::Discharge>,
    ) -> Result<Vec<(usize, CargoBlock)>, Text> {
        let mut level = mod_create::sublevel::Sublevel::default();
        let mut records = std::collections::BTreeMap::new();
        let mut updates = Vec::new();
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

    pub(super) fn apply(self, v: &mut ActiveVessel) -> bool {
        let mut geometry_changed = false;
        v.recoil.merge(self.recoil);
        for (index, cargo) in self.records {
            geometry_changed |= v.cargo[index].state != cargo.state;
            v.cargo[index] = cargo;
        }
        geometry_changed
    }
}

pub(super) fn configure(
    cell: &mut BlockCell,
    cargo: &mut CargoBlock,
    setting: i32,
) -> Result<(), Text> {
    let mut data = cargo.data()?.ok_or_else(|| error("cargo"))?;
    match cell.id.as_str() {
        "create:hand_crank" => {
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
            let blade = body.blade_rpm(*pos);
            let cutter = body.cutter_drive(*pos);
            if blade.is_none()
                && cutter.is_none()
                && !net.drives.contains_key(pos)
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
                .or_else(|| solution.speeds.get(pos).copied())?;
            let angle = cutter.map(|c| c.1).unwrap_or_else(|| {
                body.rotor_angles
                    .binary_search_by_key(pos, |(p, _)| *p)
                    .map_or(0., |i| body.rotor_angles[i].1)
            });
            let stroke = cell.machine.as_ref().and_then(|m| m.stroke);
            Some(crate::net::DriveReading {
                index: i as u16,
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
