//! Onboard redstone and Create kinetic shaft/gearbox propagation inside 6-DOF vessels.

use std::collections::{HashMap, VecDeque};

use crate::catalog::{self, BlockRole};
use crate::mass::BlockCell;
use crate::math::Pos;
use crate::sensors::{altitude_sensor_signal, velocity_sensor_signal};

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
    /// Absence means a legacy craft. A zero entry means an undriven actuator.
    pub drives: std::collections::BTreeMap<Pos, f32>,
    pub signals: std::collections::BTreeMap<Pos, u8>,
    /// Signed speed of each active torsion spring output after load and jams.
    pub spring_outputs: std::collections::BTreeMap<Pos, f32>,
    pub kinetic_rpm: f32,
    pub has_kinetic_drivetrain: bool,
    pub connected_propellers: usize,
    pub redstone_burner_heat: u8,
    pub powered_steam_vents: Vec<usize>,
    pub redstone_brake: bool,
    pub analog_throttle_trim: f32,
}

fn is_redstone_wire_or_gate(id: &str) -> bool {
    matches!(
        id,
        "minecraft:redstone_wire"
            | "minecraft:repeater"
            | "minecraft:comparator"
            | "simulated:redstone_inductor"
            | "simulated:redstone_accumulator"
    )
}

fn source_redstone_power(cell: &BlockCell, world_y: f64, speed_mps: f64) -> u8 {
    match cell.id.as_str() {
        "minecraft:redstone_block"
        | "minecraft:redstone_torch"
        | "minecraft:redstone_wall_torch" => 15,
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
            | "minecraft:lever"
            | "simulated:throttle_lever"
            | "create:analog_lever"
            | "simulated:altitude_sensor"
            | "simulated:velocity_sensor"
            | "simulated:linked_typewriter"
    ) || id.ends_with("_button")
}

fn mechanical(id: &str) -> bool {
    id.starts_with("create:")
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
            "simulated:directional_gearshift" | "simulated:analog_transmission"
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
        || is_redstone_wire_or_gate(&cell.id)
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

    // Leave ordinary solid blocks out of the redstone propagation graph.
    // Only the single intervening conductor is relevant to the analog query.
    let conductors: std::collections::HashSet<Pos> = if active_indices
        .iter()
        .any(|&idx| blocks[idx].id == "minecraft:comparator")
    {
        blocks
            .iter()
            .filter(|b| b.comparator_conductor)
            .map(|b| b.local)
            .collect()
    } else {
        Default::default()
    };
    // A comparator samples the previous completed machine tick.
    // Its block facing points at its input. Power leaves only the opposite face.
    // Keep a zero reading directional too, so the output wire cannot feed it back.
    let mut comparator_outputs = HashMap::new();
    for (sparse_idx, &orig_idx) in active_indices.iter().enumerate() {
        let cell = &blocks[orig_idx];
        if cell.id != "minecraft:comparator" {
            continue;
        }
        let Some(input) = Dir::from_name(cell.facing.as_str()).filter(|d| d.axis() != Axis::Y)
        else {
            continue;
        };
        let behind = [0, 1, 2].map(|i| cell.local[i] + input.normal()[i]);
        let target = if conductors.contains(&behind)
            && !index_by_pos
                .get(&behind)
                .is_some_and(|&i| blocks[active_indices[i]].id == "simulated:torsion_spring")
        {
            [0, 1, 2].map(|i| behind[i] + input.normal()[i])
        } else {
            behind
        };
        let Some(&source) = index_by_pos.get(&target) else {
            continue;
        };
        let spring = &blocks[active_indices[source]];
        if spring.id != "simulated:torsion_spring" {
            continue;
        }
        let forward = input.opposite().normal();
        let strength = spring
            .machine
            .as_ref()
            .and_then(|m| m.torsion_reading)
            .filter(|(contact, _)| *contact == forward)
            .map_or(0, |(_, n)| n);
        comparator_outputs.insert(sparse_idx, (forward, strength));
    }

    // Sample wire power before injecting comparator outputs. This keeps the
    // result independent of block order, including when both sides are wired.
    let mut signal = vec![0_u8; active_indices.len()];
    let mut rqueue = VecDeque::new();
    for (sparse_idx, &orig_idx) in active_indices.iter().enumerate() {
        let s = source_redstone_power(&blocks[orig_idx], world_y, speed_mps);
        if s > 0 {
            signal[sparse_idx] = s;
            rqueue.push_back(sparse_idx);
        }
    }
    let propagate = |signal: &mut [u8], rqueue: &mut VecDeque<usize>| {
        while let Some(sparse_idx) = rqueue.pop_front() {
            let orig_idx = active_indices[sparse_idx];
            let cur_sig = signal[sparse_idx];
            let pos = blocks[orig_idx].local;
            let output = comparator_outputs.get(&sparse_idx);
            let source_like = output.is_some()
                || source_redstone_power(&blocks[orig_idx], world_y, speed_mps) > 0;
            let conductor = source_like || is_redstone_wire_or_gate(&blocks[orig_idx].id);
            let next_sig = if source_like || blocks[orig_idx].id == "minecraft:repeater" {
                cur_sig
            } else {
                cur_sig.saturating_sub(1)
            };
            if !conductor || next_sig == 0 {
                continue;
            }
            for d in DIRS {
                if output.is_some_and(|(forward, _)| d != *forward) {
                    continue;
                }
                let np = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
                if let Some(&n_sparse) = index_by_pos.get(&np)
                    && !comparator_outputs.contains_key(&n_sparse)
                    && signal[n_sparse] < next_sig
                {
                    signal[n_sparse] = next_sig;
                    rqueue.push_back(n_sparse);
                }
            }
        }
    };
    propagate(&mut signal, &mut rqueue);

    for (&idx, &(forward, input)) in &comparator_outputs {
        if input == 0 {
            continue;
        }
        let comparator = &blocks[active_indices[idx]];
        let [x, y, z] = comparator.local;
        let [dx, _, dz] = forward;
        let side = |sign: i32| {
            let pos = [x + sign * dz, y, z - sign * dx];
            let Some(&neighbor) = index_by_pos.get(&pos) else {
                return 0;
            };
            let source = &blocks[active_indices[neighbor]];
            match source.id.as_str() {
                "minecraft:redstone_block" => 15,
                "minecraft:redstone_wire" => signal[neighbor],
                "minecraft:repeater"
                    if source.powered
                        && Dir::from_name(source.facing.as_str())
                            == Dir::from_normal([-sign * dz, 0, sign * dx]) =>
                {
                    15
                }
                _ => 0,
            }
        };
        // DiodeBlock.getAlternateSignal takes the stronger side. Compare
        // passes equality, whereas subtraction at equality leaves zero.
        let alternate = side(1).max(side(-1));
        let subtract =
            comparator.machine.as_deref().and_then(|m| m.get("mode")) == Some("subtract");
        let output = if subtract {
            input.saturating_sub(alternate)
        } else if alternate > input {
            0
        } else {
            input
        };
        if output > 0 {
            signal[idx] = output;
            rqueue.push_back(idx);
        }
    }
    if !rqueue.is_empty() {
        propagate(&mut signal, &mut rqueue);
    }

    let mut redstone_burner_heat = 0_u8;
    let mut powered_steam_vents = Vec::new();
    let mut signals = std::collections::BTreeMap::new();
    let mut redstone_brake = false;
    for (sparse_idx, &orig_idx) in active_indices.iter().enumerate() {
        let sig = signal[sparse_idx];
        if sig == 0 {
            continue;
        }
        match catalog::classify(&blocks[orig_idx].id).role {
            BlockRole::Burner => {
                redstone_burner_heat = redstone_burner_heat.max(sig.min(15));
            }
            BlockRole::SteamVent => {
                powered_steam_vents.push(orig_idx);
                signals.insert(blocks[orig_idx].local, sig.min(15));
            }
            BlockRole::WheelMount => {
                redstone_brake = true;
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
        redstone_brake,
        analog_throttle_trim,
        ..Default::default()
    };
    transmission::solve(&mut result, blocks, &active_indices, &signal, swivel);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Facing;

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
