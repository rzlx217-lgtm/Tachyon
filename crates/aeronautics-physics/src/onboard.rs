//! Onboard redstone and Create kinetic shaft/gearbox propagation inside 6-DOF vessels.

use std::collections::{HashMap, VecDeque};

use crate::catalog::{self, BlockRole};
use crate::mass::BlockCell;
use crate::math::Pos;
use crate::sensors::{altitude_sensor_signal, velocity_sensor_signal};

mod diodes;
mod transmission;

use create_kinetics::{Axis, Dir};

// Simulated receives the comparator's facing (towards its input). Horizon's
// hook receives the opposite direction, the face of the source touching it.
pub fn torsion_reading(facing: Dir, degrees: f32, limit: i32) -> Option<(Dir, u8)> {
    if facing.axis() == Axis::Y || f64::from(degrees.abs()) < 0.99 {
        return None;
    }
    let scaled = (degrees / limit as f32).clamp(-1., 1.) * 15.;
    let clockwise = facing.clockwise_about(Axis::Y);
    let contact = if scaled * facing.sign() as f32 > 0. {
        clockwise
    } else {
        clockwise.opposite()
    };
    Some((contact, scaled.abs().ceil() as u8))
}

const DIRS: [Pos; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Evaluated onboard mechanical & redstone signals driving actuators and propulsion.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnboardNetworkState {
    pub solution: create_kinetics::Solution,
    /// Rotor membership shared between the shaft stress and aerodynamic passes.
    pub rotor_sails: std::collections::BTreeMap<Pos, usize>,
    pub rotating_canvas: std::collections::HashSet<Pos>,
    /// Absence means a legacy craft. A zero entry means an undriven actuator.
    pub drives: std::collections::BTreeMap<Pos, f32>,
    pub signals: std::collections::BTreeMap<Pos, u8>,
    /// Side cogs disengaged by the solver during the current tick.
    pub oversaturated: std::collections::BTreeSet<Pos>,
    /// Rear input sampled by each onboard inductor or accumulator.
    pub redstone_inputs: std::collections::BTreeMap<Pos, u8>,
    /// Accumulators receiving discharge power from either lateral face.
    pub discharging: std::collections::HashSet<Pos>,
    /// Signed speed of each active torsion spring output after load and jams.
    pub spring_outputs: std::collections::BTreeMap<Pos, f32>,
    pub kinetic_rpm: f32,
    pub has_kinetic_drivetrain: bool,
    pub connected_propellers: usize,
    pub redstone_burner_heat: u8,
    /// Effective valve signals from the vessel's tank groups, including closed valves.
    /// The unmodified lamp inputs remain in `signals`.
    pub steam_signals: std::collections::BTreeMap<Pos, u8>,
    /// Cubic metres supplied after boiler sharing, valve power and the local
    /// volume setting. Zero means a dry tank even if the valve is open.
    pub gas_volumes: std::collections::BTreeMap<Pos, f64>,
    pub powered_steam_vents: Vec<usize>,
    /// Directional gearshift terminals after wire and diode propagation.
    pub gearshift_inputs: std::collections::BTreeMap<Pos, (bool, bool)>,
    /// Per-mount redstone inputs, (clockwise minus counterclockwise, top).
    pub wheel_inputs: std::collections::BTreeMap<Pos, (i8, u8)>,
    pub redstone_brake: bool,
    pub analog_throttle_trim: f32,
}

fn is_redstone_wire(id: &str) -> bool {
    id == "minecraft:redstone_wire"
}

fn is_linked_receiver(id: &str) -> bool {
    matches!(
        id,
        "simulated:directional_linked_receiver" | "simulated:modulating_linked_receiver"
    )
}

fn is_face_source(id: &str) -> bool {
    matches!(
        id,
        "simulated:gimbal_sensor"
            | "simulated:navigation_table"
            | "simulated:optical_sensor"
            | "simulated:laser_sensor"
    )
}

/// Index of an outward face in a projected machine's power array.
pub const fn face_index(face: Dir) -> usize {
    face as usize
}

fn outgoing(cell: &BlockCell, face: Dir, scalar: u8) -> u8 {
    cell.machine
        .as_deref()
        .and_then(|m| m.face_power)
        .map_or(scalar, |power| power[face_index(face)])
        .min(15)
}

fn source_redstone_power(cell: &BlockCell, world_y: f64, speed_mps: f64) -> u8 {
    // A sensor's maximum only seeds the queue. Consumers always sample a single face.
    if let Some(power) = cell.machine.as_deref().and_then(|m| m.face_power) {
        return power.into_iter().max().unwrap_or(0).min(15);
    }
    match cell.id.as_str() {
        "minecraft:redstone_block"
        | "minecraft:redstone_torch"
        | "minecraft:redstone_wall_torch" => 15,
        id if is_linked_receiver(id) => cell.machine.as_deref().map_or(0, |m| m.signal.min(15)),
        id if crate::handle::is_handle(id) => cell
            .machine
            .as_deref()
            .map_or(0, |machine| machine.signal.min(15)),
        "create:analog_lever" => cell
            .machine
            .as_ref()
            .map_or(u8::from(cell.powered) * 15, |m| m.signal),
        "minecraft:lever" | "simulated:throttle_lever" if cell.powered => 15,
        id if id.ends_with("_button") && cell.powered => 15,
        "simulated:altitude_sensor" => {
            let min_y = if cell.altitude_min_set || cell.altitude_min != 0.0 {
                f64::from(cell.altitude_min).clamp(-64.0, 376.0)
            } else {
                64.0
            };
            let max_y = if cell.altitude_max_set || cell.altitude_max != 0.0 {
                f64::from(cell.altitude_max).clamp(-64.0, 384.0)
            } else {
                256.0
            }
            .max(min_y + 8.0);
            altitude_sensor_signal(world_y, min_y, max_y)
        }
        "simulated:velocity_sensor" => {
            let max_speed = if cell.velocity_max > 0.0 {
                f64::from(cell.velocity_max).clamp(2.0, 64.0)
            } else {
                30.0
            };
            velocity_sensor_signal(speed_mps, max_speed)
        }
        // A held typewriter key drives the block itself at full strength; the
        // per-key frequency pairs additionally reach world Redstone Links.
        "simulated:linked_typewriter" if !cell.typewriter_pressed.is_empty() => 15,
        _ => 0,
    }
}

fn is_potential_redstone_source(id: &str) -> bool {
    matches!(
        id,
        "minecraft:redstone_block"
            | "minecraft:redstone_torch"
            | "minecraft:redstone_wall_torch"
            | "minecraft:repeater"
            | "simulated:redstone_inductor"
            | "simulated:redstone_accumulator"
            | "minecraft:lever"
            | "simulated:throttle_lever"
            | "create:analog_lever"
            | "simulated:altitude_sensor"
            | "simulated:velocity_sensor"
            | "simulated:linked_typewriter"
    ) || id.ends_with("_button")
        || is_linked_receiver(id)
        || crate::handle::is_handle(id)
        || is_face_source(id)
}

fn mechanical(id: &str) -> bool {
    id.starts_with("create:")
        || id.starts_with(create_kinetics::rules::connected::NAMESPACE)
        || id == crate::aviate::MOTOR
        || crate::aviate::cylinders(id).is_some()
        || crate::aviate::hub_limit(id).is_some()
        || crate::aero::propeller_bearing(id)
        || catalog::is_engine(id)
        || id.ends_with("_encased_shaft")
        || matches!(
            id,
            "simulated:rope_winch"
                | "simulated:torsion_spring"
                | "offroad:borehead_bearing"
                | "aeronautics:mounted_potato_cannon"
        )
        || matches!(
            id,
            "simulated:directional_gearshift"
                | "simulated:analog_transmission"
                | "simulated:auger_shaft"
                | "simulated:auger_cog"
        )
}

/// Fast static structure check (independent of toggle state) for caching in `RigidContraption`.
pub fn has_onboard_sources(blocks: &[BlockCell]) -> bool {
    blocks
        .iter()
        .any(|b| is_potential_redstone_source(&b.id) || mechanical(&b.id))
}

fn is_onboard_active_cell(cell: &BlockCell) -> bool {
    if is_potential_redstone_source(&cell.id)
        || mechanical(&cell.id)
        || cell.id == crate::docking::CONNECTOR
        || cell.id == crate::redstone_magnet::BLOCK_ID
        || cell.id == "minecraft:comparator"
        || is_redstone_wire(&cell.id)
    {
        return true;
    }
    let role = catalog::classify(&cell.id).role;
    if matches!(
        role,
        BlockRole::Burner
            | BlockRole::SteamVent
            | BlockRole::Propeller
            | BlockRole::GyroPropeller
            | BlockRole::WheelMount
    ) {
        return true;
    }
    false
}

/// Propagates onboard redstone (15-block Manhattan/conductor BFS) and Create shafts/engines.
pub fn evaluate_onboard(blocks: &[BlockCell], world_y: f64, speed_mps: f64) -> OnboardNetworkState {
    evaluate_with_bearing(blocks, world_y, speed_mps, None)
}

pub(crate) fn evaluate_with_bearing(
    blocks: &[BlockCell],
    world_y: f64,
    speed_mps: f64,
    swivel: Option<crate::SwivelDrive>,
) -> OnboardNetworkState {
    if blocks.is_empty() || (swivel.is_none() && !has_onboard_sources(blocks)) {
        return OnboardNetworkState::default();
    }

    let active_indices: Vec<usize> = blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| is_onboard_active_cell(b).then_some(i))
        .collect();
    if active_indices.is_empty() {
        return OnboardNetworkState::default();
    }

    let mut index_by_pos: HashMap<Pos, usize> = HashMap::with_capacity(active_indices.len());
    for (sparse_idx, &orig_idx) in active_indices.iter().enumerate() {
        index_by_pos.insert(blocks[orig_idx].local, sparse_idx);
    }

    // Sample passive wires first. Diodes receive input through named faces only.
    let diodes = diodes::collect(blocks, &active_indices);
    let mut signal = vec![0_u8; active_indices.len()];
    let mut rqueue = VecDeque::new();
    let mut supports = HashMap::<Pos, u8>::new();
    for (sparse_idx, &orig_idx) in active_indices.iter().enumerate() {
        let cell = &blocks[orig_idx];
        let s = source_redstone_power(cell, world_y, speed_mps);
        if is_linked_receiver(&cell.id) {
            // Only the mounting face emits direct power. Keep even zero here
            // so an unpowered receiver clears an old captured repeater input.
            let step = cell.facing.unit();
            let pos = [0, 1, 2].map(|k| cell.local[k] - step[k] as i32);
            let power = supports.entry(pos).or_default();
            *power = (*power).max(s);
        }
        if cell.id == "simulated:navigation_table"
            && !matches!(cell.facing, crate::Facing::Up | crate::Facing::Down)
        {
            // Only the top block receives strong power from a horizontal table.
            let [x, y, z] = cell.local;
            let power = supports.entry([x, y + 1, z]).or_default();
            *power = (*power).max(outgoing(cell, Dir::Up, 0));
        }
        if s > 0 {
            signal[sparse_idx] = s;
            rqueue.push_back(sparse_idx);
        }
    }
    if !supports.is_empty() {
        let conductors: std::collections::HashSet<_> = blocks
            .iter()
            .filter(|cell| cell.comparator_conductor)
            .map(|cell| cell.local)
            .collect();
        supports.retain(|pos, _| conductors.contains(pos));
        // Strongly powered blocks feed their immediate neighbours, never a
        // second conductor. Diodes sample the same supports by input face.
        for (pos, &power) in &supports {
            for dir in DIRS {
                let target = [0, 1, 2].map(|k| pos[k] + dir[k]);
                if let Some(&i) = index_by_pos.get(&target)
                    && !diodes.contains_key(&i)
                    && !is_potential_redstone_source(&blocks[active_indices[i]].id)
                    && signal[i] < power
                {
                    signal[i] = power;
                    rqueue.push_back(i);
                }
            }
        }
    }
    let propagate = |signal: &mut [u8], rqueue: &mut VecDeque<usize>| {
        while let Some(sparse_idx) = rqueue.pop_front() {
            let orig_idx = active_indices[sparse_idx];
            let cur_sig = signal[sparse_idx];
            let pos = blocks[orig_idx].local;
            let output = diodes.get(&sparse_idx);
            let source_like = output.is_some()
                || source_redstone_power(&blocks[orig_idx], world_y, speed_mps) > 0;
            let conductor = source_like || is_redstone_wire(&blocks[orig_idx].id);
            let next_sig = if source_like {
                cur_sig
            } else {
                cur_sig.saturating_sub(1)
            };
            if !conductor || next_sig == 0 {
                continue;
            }
            for face in Dir::ALL {
                let d = face.normal();
                let next_sig = outgoing(&blocks[orig_idx], face, next_sig);
                if next_sig == 0 || output.is_some_and(|input| face != input.opposite()) {
                    continue;
                }
                let np = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
                if let Some(&n_sparse) = index_by_pos.get(&np)
                    && !diodes.contains_key(&n_sparse)
                    // Sensor and receiver outputs cannot be raised by a nearby source.
                    && !is_linked_receiver(&blocks[active_indices[n_sparse]].id)
                    && !is_face_source(&blocks[active_indices[n_sparse]].id)
                    && signal[n_sparse] < next_sig
                {
                    signal[n_sparse] = next_sig;
                    rqueue.push_back(n_sparse);
                }
            }
        }
    };
    propagate(&mut signal, &mut rqueue);

    if !diodes.is_empty() {
        diodes::solve(
            &diodes,
            blocks,
            &active_indices,
            &index_by_pos,
            &supports,
            &mut signal,
            &mut rqueue,
        );
    }
    if !rqueue.is_empty() {
        propagate(&mut signal, &mut rqueue);
    }

    let mut redstone_burner_heat = 0_u8;
    let mut powered_steam_vents = Vec::new();
    let mut signals = std::collections::BTreeMap::new();
    let read = |local: Pos, dir: Dir| {
        let pos = [0, 1, 2].map(|k| local[k] + dir.normal()[k]);
        if let Some(&power) = supports.get(&pos) {
            return power;
        }
        let Some(&j) = index_by_pos.get(&pos) else {
            return 0;
        };
        let source = &blocks[active_indices[j]];
        if let Some(&input) = diodes.get(&j) {
            if dir != input {
                return 0;
            }
        } else if !is_redstone_wire(&source.id) && !is_potential_redstone_source(&source.id) {
            return 0;
        }
        outgoing(source, dir.opposite(), signal[j])
    };
    let mut gearshift_inputs = std::collections::BTreeMap::new();
    let mut wheel_inputs = std::collections::BTreeMap::new();
    let mut redstone_brake = false;
    for (sparse_idx, &orig_idx) in active_indices.iter().enumerate() {
        let cell = &blocks[orig_idx];
        if cell.id == "simulated:directional_gearshift"
            && let Some(face) = Dir::from_name(cell.facing.as_str())
        {
            gearshift_inputs.insert(
                cell.local,
                (
                    read(cell.local, face) > 0,
                    read(cell.local, face.opposite()) > 0,
                ),
            );
            continue;
        }
        let sig = signal[sparse_idx];
        if cell.id == crate::redstone_magnet::BLOCK_ID {
            signals.insert(cell.local, sig.min(15));
        }
        if sig == 0 {
            continue;
        }
        match catalog::classify(&blocks[orig_idx].id).role {
            BlockRole::Burner => {
                redstone_burner_heat = redstone_burner_heat.max(sig.min(15));
                signals.insert(cell.local, sig.min(15));
            }
            BlockRole::SteamVent => {
                powered_steam_vents.push(orig_idx);
                signals.insert(blocks[orig_idx].local, sig.min(15));
            }
            BlockRole::WheelMount => {
                let cell = &blocks[orig_idx];
                let Some(face) =
                    Dir::from_name(cell.facing.as_str()).filter(|f| f.axis() != Axis::Y)
                else {
                    continue;
                };
                let cw = face.clockwise_about(Axis::Y);
                let steer = read(cell.local, cw) as i8 - read(cell.local, cw.opposite()) as i8;
                let brake = read(cell.local, Dir::Up);
                wheel_inputs.insert(cell.local, (steer, brake));
                // A legacy empty mount can act as the global emergency stop.
                redstone_brake |= cell.tire.is_none() && brake == 15;
            }
            _ => {}
        }
    }

    let mut analog_throttle_trim = 0.0_f32;
    for &orig_idx in &active_indices {
        let cell = &blocks[orig_idx];
        if cell.id == "simulated:throttle_lever" && cell.throttle_level.abs() > 1e-3 {
            let trimmed = cell.throttle_level.clamp(-1.0, 1.0);
            if trimmed.abs() > analog_throttle_trim.abs() {
                analog_throttle_trim = trimmed;
            }
        }
    }

    let mut result = OnboardNetworkState {
        redstone_burner_heat,
        powered_steam_vents,
        signals,
        gearshift_inputs,
        wheel_inputs,
        redstone_brake,
        analog_throttle_trim,
        ..Default::default()
    };
    // Timed diodes expose the stored level throughout this tick. Sample their
    // inputs only after wires and instantaneous diodes have settled.
    for (&i, &back) in &diodes {
        let cell = &blocks[active_indices[i]];
        if !diodes::timed(cell) {
            continue;
        }
        result
            .redstone_inputs
            .insert(cell.local, read(cell.local, back));
        if cell.id == "simulated:redstone_accumulator" {
            let side = back.clockwise_about(Axis::Y);
            if read(cell.local, side) != 0 || read(cell.local, side.opposite()) != 0 {
                result.discharging.insert(cell.local);
            }
        }
    }
    let grid = blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (i, b.local, b.id.as_str(), b.facing));
    for (index, members) in crate::aero::sail_rotors(grid) {
        result
            .rotor_sails
            .insert(blocks[index].local, members.len());
        result
            .rotating_canvas
            .extend(members.into_iter().map(|i| blocks[i].local));
    }
    transmission::solve(&mut result, blocks, &active_indices, &signal, swivel);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Facing;

    fn sensor(id: &str, power: [u8; 6]) -> BlockCell {
        let mut cell = BlockCell::new([0; 3], id, Facing::North);
        cell.machine = Some(Box::new(crate::mass::Machine {
            face_power: Some(power),
            ..Default::default()
        }));
        cell
    }

    #[test]
    fn directional_sources_feed_six_independent_weak_outputs() {
        let powers = [0, 1, 5, 7, 9, 20];
        for id in [
            "simulated:optical_sensor",
            "simulated:laser_sensor",
            "simulated:gimbal_sensor",
        ] {
            let mut cells = vec![sensor(id, powers)];
            cells.extend(
                Dir::ALL.map(|face| {
                    BlockCell::new(face.normal(), "aeronautics:steam_vent", Facing::Up)
                }),
            );
            for _ in 0..2 {
                let net = evaluate_onboard(&cells, 64., 0.);
                for (face, expected) in Dir::ALL.into_iter().zip(powers) {
                    assert_eq!(
                        net.signals.get(&face.normal()).copied().unwrap_or_default(),
                        expected.min(15)
                    );
                }
                cells.reverse();
            }
        }
    }

    #[test]
    fn outgoing_face_drives_machines_diodes_and_wire_without_backfeed() {
        for powers in [[0, 0, 3, 6, 0, 11], [0; 6]] {
            let mut cells = [
                sensor("simulated:gimbal_sensor", powers),
                BlockCell::new([-1, 0, 0], "minecraft:redstone_block", Facing::Up),
                BlockCell::new([1, 0, 0], "minecraft:redstone_wire", Facing::Up),
                BlockCell::new([2, 0, 0], "create:clutch", Facing::Up),
                BlockCell::new([0, 0, -1], "simulated:redstone_inductor", Facing::South),
                BlockCell::new([0, 0, 1], "minecraft:comparator", Facing::North),
                BlockCell::new([0, 0, 2], "create:clutch", Facing::Up),
                BlockCell::new([0, 1, 0], "aeronautics:steam_vent", Facing::Up),
            ];
            for _ in 0..2 {
                let net = evaluate_onboard(&cells, 64., 0.);
                let at = |pos| net.signals.get(&pos).copied().unwrap_or_default();
                assert_eq!(at([2, 0, 0]), powers[5].saturating_sub(1));
                assert_eq!(net.redstone_inputs[&[0, 0, -1]], powers[2]);
                assert_eq!(at([0, 0, 2]), powers[3]);
                assert_eq!(at([0, 1, 0]), 0);
                cells.reverse();
            }
        }
    }

    #[test]
    fn only_horizontal_navigation_table_conducts_upward() {
        let mut cells = [
            sensor("simulated:navigation_table", [3, 9, 0, 0, 5, 5]),
            BlockCell::new([0, 1, 0], "minecraft:stone", Facing::Up),
            BlockCell::new([0, 2, 0], "aeronautics:steam_vent", Facing::Up),
            BlockCell::new([0, -1, 0], "minecraft:stone", Facing::Up),
            BlockCell::new([0, -2, 0], "aeronautics:steam_vent", Facing::Up),
        ];
        cells[1].comparator_conductor = true;
        cells[3].comparator_conductor = true;
        for (id, facing, expected) in [
            ("simulated:navigation_table", Facing::North, 9),
            ("simulated:navigation_table", Facing::Up, 0),
            ("simulated:optical_sensor", Facing::North, 0),
        ] {
            cells[0].id = id.into();
            cells[0].facing = facing;
            let net = evaluate_onboard(&cells, 64., 0.);
            assert_eq!(
                net.signals.get(&[0, 2, 0]).copied().unwrap_or_default(),
                expected
            );
            assert!(!net.signals.contains_key(&[0, -2, 0]));
        }
    }

    #[test]
    fn redstone_lever_powers_burner_and_steam_vent_over_wire() {
        let mut lever = BlockCell::new([0, 0, 0], "minecraft:lever", Facing::North);
        lever.powered = true;
        let wire = BlockCell::new([1, 0, 0], "minecraft:redstone_wire", Facing::North);
        let burner = BlockCell::new([2, 0, 0], "aeronautics:adjustable_burner", Facing::North);
        let vent = BlockCell::new([1, 1, 0], "aeronautics:steam_vent", Facing::North);

        let net = evaluate_onboard(&[lever, wire, burner, vent], 64.0, 0.0);
        assert_eq!(net.redstone_burner_heat, 14);
        assert_eq!(net.powered_steam_vents, vec![3]);
    }

    #[test]
    fn kinetic_shaft_connects_engine_to_propeller_and_clutch_cuts_flow() {
        let engine = BlockCell::new([0, 0, 0], "simulated:black_portable_engine", Facing::North);
        let shaft = BlockCell::new([0, 0, -1], "create:shaft", Facing::North);
        let prop = BlockCell::new([0, 0, -2], "aeronautics:wooden_propeller", Facing::North);
        let linked = evaluate_onboard(&[engine.clone(), shaft, prop.clone()], 64.0, 0.0);
        assert!(linked.has_kinetic_drivetrain);
        assert!((linked.kinetic_rpm - 64.0).abs() < 1e-4);
        assert_eq!(linked.connected_propellers, 1);

        let clutch = BlockCell::new([0, 0, -1], "create:clutch", Facing::North);
        let mut lever = BlockCell::new([1, 0, -1], "minecraft:lever", Facing::North);
        lever.powered = true;
        let cut = evaluate_onboard(&[engine, clutch, prop, lever], 64.0, 0.0);
        assert!(!cut.has_kinetic_drivetrain);
        assert_eq!(cut.kinetic_rpm, 0.0);
    }

    #[test]
    fn altitude_sensor_drives_redstone_at_elevation() {
        let sensor = BlockCell::new([0, 0, 0], "simulated:altitude_sensor", Facing::North);
        let vent = BlockCell::new([1, 0, 0], "aeronautics:steam_vent", Facing::North);
        let low = evaluate_onboard(&[sensor.clone(), vent.clone()], 64.0, 0.0);
        assert!(low.powered_steam_vents.is_empty());

        let high = evaluate_onboard(&[sensor, vent], 192.0, 0.0);
        assert_eq!(high.powered_steam_vents, vec![1]);
    }

    #[test]
    fn throttle_lever_analog_trim_sets_onboard_source_and_trim() {
        let mut lever = BlockCell::new([0, 0, 0], "simulated:throttle_lever", Facing::North);
        lever.throttle_level = 0.65;
        let net = evaluate_onboard(&[lever], 64.0, 0.0);
        assert!((net.analog_throttle_trim - 0.65).abs() < 1e-5);
    }

    #[test]
    fn every_handle_variant_feeds_onboard_redstone_only_while_occupied() {
        for name in crate::handle::VARIANTS {
            let mut handle = BlockCell::new([0, 0, 0], format!("simulated:{name}"), Facing::North);
            handle.machine = Some(Box::new(crate::mass::Machine {
                signal: crate::handle::signal(true),
                ..Default::default()
            }));
            let vent = BlockCell::new([1, 0, 0], "aeronautics:steam_vent", Facing::North);
            let powered = evaluate_onboard(&[handle.clone(), vent.clone()], 64.0, 0.0);
            assert_eq!(powered.powered_steam_vents, vec![1], "{name}");

            handle.machine.as_deref_mut().unwrap().signal = crate::handle::signal(false);
            let idle = evaluate_onboard(&[handle, vent], 64.0, 0.0);
            assert!(idle.powered_steam_vents.is_empty(), "{name}");
        }
    }

    #[test]
    fn redstone_magnet_receives_analog_onboard_power() {
        let mut lever = BlockCell::new([0, 0, 0], "create:analog_lever", Facing::East);
        lever.machine = Some(Box::new(crate::mass::Machine {
            signal: 7,
            ..Default::default()
        }));
        let magnet = BlockCell::new([1, 0, 0], crate::redstone_magnet::BLOCK_ID, Facing::East);
        let network = evaluate_onboard(&[lever, magnet], 64.0, 0.0);
        assert_eq!(network.signals.get(&[1, 0, 0]), Some(&7));
    }

    #[test]
    fn configured_altitude_and_velocity_sensors_scale_redstone_power() {
        let mut alt = BlockCell::new([0, 0, 0], "simulated:altitude_sensor", Facing::North);
        alt.altitude_min = 100.0;
        alt.altitude_max = 120.0;
        let vent = BlockCell::new([1, 0, 0], "aeronautics:steam_vent", Facing::North);
        let below = evaluate_onboard(&[alt.clone(), vent.clone()], 96.0, 0.0);
        assert!(below.powered_steam_vents.is_empty());
        let mid = evaluate_onboard(&[alt, vent.clone()], 110.0, 0.0);
        assert_eq!(mid.powered_steam_vents, vec![1]);

        let mut vel = BlockCell::new([0, 0, 0], "simulated:velocity_sensor", Facing::North);
        vel.velocity_max = 10.0;
        let slow = evaluate_onboard(&[vel.clone(), vent.clone()], 64.0, 0.1);
        assert!(slow.powered_steam_vents.is_empty());
        let fast = evaluate_onboard(&[vel, vent], 64.0, 8.0);
        assert_eq!(fast.powered_steam_vents, vec![1]);
    }

    #[test]
    fn held_typewriter_key_powers_the_block_until_released() {
        let mut typewriter =
            BlockCell::new([0, 0, 0], "simulated:linked_typewriter", Facing::North);
        let vent = BlockCell::new([1, 0, 0], "aeronautics:steam_vent", Facing::North);
        assert!(has_onboard_sources(&[typewriter.clone()]));
        assert_eq!(source_redstone_power(&typewriter, 64.0, 0.0), 0);

        typewriter.typewriter_pressed = vec![12];
        assert_eq!(source_redstone_power(&typewriter, 64.0, 0.0), 15);
        let net = evaluate_onboard(&[typewriter, vent], 64.0, 0.0);
        assert_eq!(net.powered_steam_vents, vec![1]);
    }

    #[test]
    fn configured_zero_altitude_threshold_is_not_treated_as_the_default() {
        let mut sensor = BlockCell::new([0, 0, 0], "simulated:altitude_sensor", Facing::North);
        sensor.altitude_min = 0.0;
        sensor.altitude_min_set = true;
        sensor.altitude_max = 8.0;
        sensor.altitude_max_set = true;
        assert_eq!(source_redstone_power(&sensor, 4.0, 0.0), 8);
        assert_eq!(
            source_redstone_power(
                &BlockCell::new([0, 0, 0], "simulated:altitude_sensor", Facing::North),
                4.0,
                0.0
            ),
            0
        );
    }
}
