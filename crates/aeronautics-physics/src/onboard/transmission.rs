//! Map one vessel's local blocks to Create's pure solver. Never register the
//! moving coordinates in the world network, even for a parked vessel.
use super::{BlockCell, BlockRole, OnboardNetworkState, catalog};
use crate::mass::Machine;
use create_kinetics::{Axis, Dir, Kind, Node, belt, generators, rules, state, stress};
use std::collections::BTreeMap;

// Tachyon balance values per RPM for parts outside Create's stress table.
const PORTABLE_CAPACITY: f32 = 32.0;
const PROPELLER_LOAD: f32 = 8.0;
const BOREHEAD_BEARING_LOAD: f32 = 8.0;
const MOUNTED_POTATO_CANNON_LOAD: f32 = 2.0;
const TORSION_SPRING_INPUT_LOAD: f32 = 16.0;
const TORSION_SPRING_OUTPUT_CAPACITY: f32 = 8.0;

fn node(cell: &BlockCell, signal: u8, machine: &Machine, terminals: (bool, bool)) -> Option<Node> {
    let id = cell.id.as_str();
    let facing = Dir::from_name(cell.facing.as_str())?;
    let axis = machine
        .get("axis")
        .and_then(Axis::from_name)
        .unwrap_or(facing.axis());
    let along = machine.get("axis_along_first") == Some("true");
    let powered = signal > 0;
    let prop = |key: &str| match key {
        "powered" => Some(if powered { "true" } else { "false" }),
        "axis" => Some(axis.name()),
        "facing" => Some(facing.name()),
        _ => machine.get(key),
    };
    let entity = state::Entity {
        target: machine.target.unwrap_or(16).clamp(-256, 256),
        signal,
        sequence_modifier: machine.modifier,
        turn_angle: machine.turn_angle,
    };
    let role = catalog::classify(id).role;
    if let Some(variants) = crate::aviate::cylinders(id) {
        let cylinders = machine
            .target
            .and_then(|n| u8::try_from(n).ok())
            .filter(|n| variants.contains(n))
            .unwrap_or(variants[0]);
        return Some(crate::aviate::engine_node(
            facing,
            machine.generated as i32,
            cylinders,
            machine.engine_power.unwrap_or(1.),
        ));
    }
    if id == crate::aviate::MOTOR {
        let rpm = machine.motor_curve.map_or(signal.min(15) * 8, |curve| {
            curve[usize::from(signal.min(15))].min(128)
        });
        return Some(Node {
            generated: generators::motor_speed(i32::from(rpm), facing),
            capacity: 256.,
            ..Node::passive(Kind::Motor(facing))
        });
    }
    let actuator = match role {
        BlockRole::Propeller if crate::aviate::hub_limit(id).is_some() => {
            Some(machine.rotor.unwrap_or_default().stress)
        }
        BlockRole::Propeller | BlockRole::GyroPropeller => Some(PROPELLER_LOAD),
        BlockRole::WheelMount => return Some(crate::wheels::mount_node(facing)),
        _ => None,
    };
    if let Some(impact) = actuator {
        let kind = if id == "aeronautics:smart_propeller" && facing.axis() == Axis::Y {
            Kind::Shaft(axis)
        } else {
            Kind::shafts(&[facing.opposite()])
        };
        return Some(Node {
            impact,
            ..Node::passive(kind)
        });
    }
    if role == BlockRole::Engine && id != "create:creative_motor" {
        // Old physics-only hulls have no serialized machine. Live vessels
        // project the fuel timer to generated RPM on assembly and every tick.
        let rpm = if cell.machine.is_some() {
            machine.generated as i32
        } else {
            64
        };
        return Some(Node {
            generated: generators::motor_speed(rpm, facing),
            capacity: PORTABLE_CAPACITY,
            ..Node::passive(Kind::Motor(facing))
        });
    }
    let kind = match id {
        "simulated:auger_shaft" => Kind::Shaft(axis),
        "simulated:auger_cog" => Kind::Cogwheel(axis),
        "create:vertical_gearbox" => Kind::Gearbox(axis),
        "create:flywheel" | "create:crushing_wheel" | "create:powered_shaft" => Kind::Shaft(axis),
        "create:mechanical_press" => Kind::Shaft(facing.axis()),
        "create:large_water_wheel" => Kind::WaterWheel(axis),
        "create:windmill_bearing"
        | "create:mechanical_bearing"
        | "create:encased_fan"
        | "create:clockwork_bearing" => Kind::shafts(&[facing.opposite()]),
        "create:chain_conveyor" => Kind::chain_conveyor(),
        "create:belt" => Kind::Belt(
            facing,
            belt::Part::from_name(prop("part")?)?,
            belt::Slope::from_name(prop("slope")?)?,
        ),
        "create:millstone" => Kind::encased_cog(Axis::Y, false, false, true),
        "create:mechanical_mixer" => Kind::encased_cog(Axis::Y, false, false, false),
        "create:mechanical_pump" => Kind::encased_cog(facing.axis(), false, false, false),
        "create:mechanical_saw" => Kind::shafts(&rules::saw::shaft_faces(facing, along)),
        "create:mechanical_piston" | "create:sticky_mechanical_piston" => {
            Kind::shafts(&rules::piston::shaft_faces(facing, along))
        }
        "create:fluid_valve" => Kind::shafts(&rules::fluid_valve::shaft_faces(facing, along)),
        "create:gantry_shaft" if powered => Kind::gantry_shaft(facing),
        "create:gantry_shaft" => Kind::Shaft(facing.axis()),
        "create:gantry_carriage" => {
            Kind::pinion(rules::piston::rotation_axis(facing, along), facing)
        }
        "create:turntable" => Kind::shafts(&[Dir::Down]),
        // The front is a separate kinetic source in Simulated. Keep the rear
        // input isolated from the output even while the spring is winding.
        "simulated:torsion_spring" => {
            return Some(Node {
                impact: TORSION_SPRING_INPUT_LOAD,
                ..Node::passive(Kind::shafts(&[facing.opposite()]))
            });
        }
        "offroad:borehead_bearing"
        | "simulated:rope_winch"
        | "aeronautics:mounted_potato_cannon" => {
            Kind::Shaft(rules::gauges::rotation_axis(facing, along))
        }
        "create:speedometer" | "create:stressometer" => {
            Kind::Shaft(rules::gauges::rotation_axis(facing, along))
        }
        rules::backtank::COPPER | rules::backtank::NETHERITE => Kind::shafts(&[Dir::Up]),
        "simulated:directional_gearshift" => {
            rules::gearshift::directional(facing, along, terminals)
        }
        "simulated:analog_transmission" => Kind::Cogwheel(axis),
        // Create: Connected's blocks, before the encased shafts' suffix.
        _ if id.starts_with(rules::connected::NAMESPACE) => rules::connected::kind(id, prop)?,
        _ if id.ends_with("_encased_shaft") => Kind::Shaft(axis),
        _ => state::kind(id, prop, &entity)?,
    };
    if rules::connected::is_crank_wheel(id) {
        return Some(Node {
            generated: generators::crank_speed(machine.crank_ticks, machine.backwards, facing),
            capacity: rules::connected::CRANK_WHEEL_CAPACITY,
            ..Node::passive(kind)
        });
    }
    let generated = match kind {
        Kind::Motor(dir) => generators::motor_speed(entity.target, dir),
        Kind::Crank(dir) => generators::crank_speed(machine.crank_ticks, machine.backwards, dir),
        _ => machine.generated,
    };
    let impact = if id == rules::backtank::NETHERITE {
        rules::backtank::IMPACT
    } else if id == "offroad:borehead_bearing" {
        BOREHEAD_BEARING_LOAD * machine.cutters.len().max(1) as f32
    } else if id == "aeronautics:mounted_potato_cannon" {
        MOUNTED_POTATO_CANNON_LOAD
    } else if id == "create_connected:brake" && powered {
        rules::connected::BRAKE_STRESS
    } else {
        stress::default_impact(id)
    };
    Some(Node {
        kind,
        generated,
        impact,
        capacity: stress::default_capacity(id),
    })
}

pub(super) fn solve(
    net: &mut OnboardNetworkState,
    blocks: &[BlockCell],
    indices: &[usize],
    signal: &[u8],
    swivel: Option<crate::SwivelDrive>,
) {
    let mut nodes = BTreeMap::new();
    let mut links = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut cog_ratios = BTreeMap::new();
    let mut actuators = Vec::new();
    let mut wired = false;
    let defaults = Machine::default();
    for (&index, &power) in indices.iter().zip(signal) {
        let cell = &blocks[index];
        let m = cell.machine.as_deref().unwrap_or(&defaults);
        // A docking magnet consumes redstone but has no shaft or stress node.
        if cell.id == crate::docking::CONNECTOR {
            if power > 0 {
                net.signals.insert(cell.local, power);
            }
            continue;
        }
        let terminals = net
            .gearshift_inputs
            .get(&cell.local)
            .copied()
            .unwrap_or_default();
        let Some(mut part) = node(cell, power, m, terminals) else {
            continue;
        };
        let pos = cell.local;
        if crate::aero::propeller_bearing(&cell.id) {
            // PropellerBearingBlockEntity.calculateStressApplied applies a
            // minimum two-sail load only to an assembled rotor.
            part.impact = net
                .rotor_sails
                .get(&pos)
                .map_or(0., |&n| PROPELLER_LOAD * n.max(2) as f32);
        }
        if cell.id == "simulated:torsion_spring" && m.generated != 0.0 {
            sources.insert(
                pos,
                create_kinetics::ShaftSource {
                    face: Dir::from_name(cell.facing.as_str()).unwrap(),
                    rpm: m.generated,
                    turn_angle: m.turn_angle,
                    capacity: TORSION_SPRING_OUTPUT_CAPACITY,
                },
            );
        }
        if cell.id == "simulated:analog_transmission" {
            // Its straight shaft never changes speed. Only the side cog is
            // reduced by the redstone input, or disengaged at full power.
            cog_ratios.insert(pos, create_kinetics::analog_cog_ratio(power));
        }
        if !m.links.is_empty() {
            links.insert(pos, m.links.clone());
        }
        if power > 0 {
            net.signals.insert(pos, power);
        }
        match catalog::classify(&cell.id).role {
            BlockRole::Propeller | BlockRole::GyroPropeller | BlockRole::WheelMount => {
                actuators.push(cell)
            }
            // Old portable-only builds had no wiring. Direct coupling still
            // opts in, as does any actual Create transmission or source.
            BlockRole::Engine if cell.id.starts_with("simulated:") && cell.machine.is_none() => {}
            _ => wired = true,
        }
        nodes.insert(pos, part);
    }
    if nodes.is_empty() {
        return;
    }
    // Only one port enters cargo. Never add the virtual source to the list of
    // blocks used for inventory transfer, collision, or rendering.
    if let Some(pin) = swivel
        && let Some((speed, spare)) = pin.shaft
    {
        let pos = pin.facing.unit().map(|v| -v as i32);
        nodes.insert(
            pos,
            Node {
                kind: Kind::Motor(Dir::from_name(pin.facing.as_str()).unwrap()),
                generated: speed,
                impact: 0.0,
                capacity: if speed != 0.0 {
                    spare.max(0.0) / speed.abs()
                } else {
                    0.0
                },
            },
        );
        wired = true;
    }
    let (solution, disconnected) =
        create_kinetics::solve_with_analog_transmissions(&nodes, &links, &sources, &cog_ratios);
    net.oversaturated = disconnected;
    for (pos, source) in sources {
        let rpm = source.solved_speed(pos, &nodes, &solution);
        net.spring_outputs.insert(pos, rpm);
    }
    if !wired {
        wired = actuators.iter().any(|c| {
            let behind = c.facing.unit();
            let pos = [0, 1, 2].map(|i| c.local[i] - behind[i] as i32);
            nodes
                .get(&pos)
                .is_some_and(|n| matches!(n.kind, Kind::Motor(_)))
        });
    }
    if wired {
        for cell in actuators {
            let mut rpm = solution.speeds[&cell.local];
            let wheel = catalog::classify(&cell.id).role == BlockRole::WheelMount;
            // Shafts use the positive axis as their reference. Propellers use
            // their outward face. A common axle must drive both wheels alike.
            if !wheel
                && (cell.id != "aeronautics:smart_propeller"
                    || !matches!(cell.facing, crate::Facing::Up | crate::Facing::Down))
            {
                rpm *= Dir::from_name(cell.facing.as_str()).unwrap().sign() as f32;
            }
            if cell.machine.as_ref().and_then(|m| m.get("reversed")) == Some("true") {
                rpm = -rpm;
            }
            net.drives.insert(cell.local, rpm);
            if rpm != 0.0 {
                net.has_kinetic_drivetrain = true;
                net.connected_propellers += usize::from(!wheel);
                if rpm.abs() > net.kinetic_rpm.abs() {
                    net.kinetic_rpm = rpm;
                }
            }
        }
    }
    net.solution = solution;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Facing::*, onboard::evaluate_onboard};

    #[test]
    fn piston_heat_limits_capacity_without_changing_governed_speed() {
        let cell = BlockCell::new([0; 3], "create_aviate:inline_engine", East);
        let mut machine = Machine {
            generated: 96.,
            target: Some(4),
            ..Default::default()
        };
        let cold = node(&cell, 15, &machine, (false, false)).unwrap();
        machine.engine_power = Some(0.5);
        let hot = node(&cell, 15, &machine, (false, false)).unwrap();
        assert_eq!(cold.capacity, 600.);
        assert_eq!(hot.capacity, 300.);
        assert_eq!(cold.generated, hot.generated);
    }

    #[test]
    fn connected_blocks_turn_a_vessels_shafts() {
        let line = |middle: &str, powered: bool| {
            let mut cell = BlockCell::new([1, 0, 0], middle, East);
            cell.machine = Some(Box::new(Machine {
                properties: vec![("axis".into(), "x".into())],
                ..Default::default()
            }));
            let mut blocks = vec![
                BlockCell::new([0; 3], "create:creative_motor", East),
                cell,
                BlockCell::new([2, 0, 0], "create:shaft", East),
            ];
            if powered {
                blocks.push(BlockCell::new([1, 1, 0], "minecraft:redstone_block", Up));
            }
            let net = evaluate_onboard(&blocks, 64., 0.);
            net.solution.speeds.get(&[2, 0, 0]).copied().unwrap_or(0.)
        };
        assert_eq!(line("create_connected:inverted_clutch", false), 0.);
        assert_eq!(line("create_connected:inverted_clutch", true), 16.);
        assert_eq!(line("create_connected:brake", false), 16.);
    }

    #[test]
    fn borehead_transmits_perpendicular_to_the_drill_and_never_drives_a_tire() {
        let mut head = BlockCell::new([1, 0, 0], "offroad:borehead_bearing", South);
        let machine = Machine {
            properties: vec![("axis_along_first".into(), "true".into())],
            ..Default::default()
        };
        head.machine = Some(Box::new(machine));
        let mut blocks = [
            BlockCell::new([0; 3], "create:creative_motor", East),
            head,
            BlockCell::new([2, 0, 0], "create:shaft", East),
        ];
        let net = evaluate_onboard(&blocks, 64., 0.);
        assert_eq!(net.solution.speeds.get(&[2, 0, 0]), Some(&16.));
        assert!(!net.drives.contains_key(&[1, 0, 0]));
        blocks[1].machine.as_mut().unwrap().properties[0].1 = "false".into();
        let net = evaluate_onboard(&blocks, 64., 0.);
        assert_eq!(
            net.solution.speeds.get(&[2, 0, 0]).copied().unwrap_or(0.),
            0.
        );
    }

    #[test]
    fn analog_transmission_keeps_its_shaft_and_varies_only_the_side_gear() {
        for (signal, side) in [(0, -16.), (1, -14.), (7, -8.), (14, -1.), (15, 0.)] {
            let mut lever = BlockCell::new([1, 0, 1], "create:analog_lever", East);
            lever.machine = Some(Box::new(Machine {
                signal,
                ..Default::default()
            }));
            let blocks = [
                BlockCell::new([0; 3], "create:creative_motor", East),
                BlockCell::new([1, 0, 0], "simulated:analog_transmission", East),
                BlockCell::new([2, 0, 0], "create:shaft", East),
                BlockCell::new([1, 1, 0], "create:cogwheel", East),
                BlockCell::new([2, 1, 0], "aeronautics:wooden_propeller", East),
                lever,
            ];
            let net = evaluate_onboard(&blocks, 64., 0.);
            assert_eq!(net.solution.speeds[&[2, 0, 0]], 16.);
            assert_eq!(net.drives[&[2, 1, 0]], side);
        }
    }

    #[test]
    fn analog_transmission_is_reciprocal_and_isolates_an_overspeed() {
        for (power, target, out) in [(7, 16, -32.), (14, 32, 0.)] {
            let mut lever = BlockCell::new([1, 0, 1], "create:analog_lever", East);
            lever.machine = Some(Box::new(Machine {
                signal: power,
                ..Default::default()
            }));
            let mut motor = BlockCell::new([0, 1, 0], "create:creative_motor", East);
            motor.machine = Some(Box::new(Machine {
                target: Some(target),
                ..Default::default()
            }));
            let blocks = [
                motor,
                BlockCell::new([1, 1, 0], "create:cogwheel", East),
                BlockCell::new([1, 0, 0], "simulated:analog_transmission", East),
                BlockCell::new([2, 0, 0], "create:shaft", East),
                lever,
            ];
            let net = evaluate_onboard(&blocks, 64., 0.);
            assert_eq!(net.solution.speeds[&[1, 1, 0]], target as f32);
            assert_eq!(net.solution.speeds[&[2, 0, 0]], out);
            assert_eq!(net.oversaturated.contains(&[1, 0, 0]), power == 14);
            assert!(net.solution.breaks.is_empty());
        }
    }

    #[test]
    fn auger_parts_use_shaft_and_small_cog_kinetics() {
        let defaults = Machine::default();
        let auger_shaft = BlockCell::new([1, 0, 0], "simulated:auger_shaft", East);
        let auger_cog = BlockCell::new([0; 3], "simulated:auger_cog", East);
        assert_eq!(
            node(&auger_shaft, 0, &defaults, (false, false))
                .unwrap()
                .kind,
            Kind::Shaft(Axis::X)
        );
        assert_eq!(
            node(&auger_cog, 0, &defaults, (false, false)).unwrap().kind,
            Kind::Cogwheel(Axis::X)
        );

        let shaft_line = [
            BlockCell::new([0; 3], "create:creative_motor", East),
            auger_shaft,
            BlockCell::new([2, 0, 0], "create:shaft", East),
        ];
        let ordinary_shaft_line = [
            BlockCell::new([0; 3], "create:creative_motor", East),
            BlockCell::new([1, 0, 0], "create:shaft", East),
            BlockCell::new([2, 0, 0], "create:shaft", East),
        ];
        assert_eq!(
            evaluate_onboard(&shaft_line, 64., 0.).solution.speeds,
            evaluate_onboard(&ordinary_shaft_line, 64., 0.)
                .solution
                .speeds
        );

        let cog_drive = [
            BlockCell::new([0, 0, 0], "create:creative_motor", East),
            BlockCell::new([1, 0, 0], "create:large_cogwheel", East),
            BlockCell::new([1, 1, 1], "simulated:auger_cog", East),
            BlockCell::new([2, 1, 1], "aeronautics:wooden_propeller", East),
        ];
        let net = evaluate_onboard(&cog_drive, 64., 0.);
        assert_eq!(net.drives.get(&[2, 1, 1]), Some(&-32.));
    }

    #[test]
    fn torsion_spring_draws_stress_from_the_rear_without_coupling_the_front() {
        for (face, reverse, front, rpm) in [
            (East, West, [1, 0, 0], 16.0),
            (West, East, [-1, 0, 0], -16.0),
            (Up, Down, [0, 1, 0], 16.0),
            (Down, Up, [0, -1, 0], -16.0),
            (South, North, [0, 0, 1], 16.0),
            (North, South, [0, 0, -1], -16.0),
        ] {
            let back = front.map(|n| -n);
            let mut blocks = [
                BlockCell::new(back, "create:creative_motor", face),
                BlockCell::new([0; 3], "simulated:torsion_spring", face),
                BlockCell::new(front, "create:shaft", face),
            ];
            let net = evaluate_onboard(&blocks, 64.0, 0.0);
            assert_eq!(net.solution.speeds[&[0; 3]], rpm, "{face:?}");
            assert_eq!(net.solution.speeds[&front], 0.0, "{face:?}");
            let input = net.solution.network_of[&[0; 3]];
            assert_eq!(net.solution.networks[input].stress, 256.0, "{face:?}");

            blocks[0].id = "create:shaft".into();
            blocks[2].id = "create:creative_motor".into();
            blocks[2].facing = reverse;
            let driven_from_front = evaluate_onboard(&blocks, 64.0, 0.0);
            assert_eq!(driven_from_front.solution.speeds[&front], -rpm, "{face:?}");
            assert_eq!(driven_from_front.solution.speeds[&[0; 3]], 0.0, "{face:?}");
        }
    }

    #[test]
    fn a_hand_crank_stalls_only_when_driving_the_torsion_spring_input() {
        let mut crank = BlockCell::new([-1, 0, 0], "create:hand_crank", West);
        crank.machine = Some(Box::new(Machine {
            crank_ticks: 2,
            ..Default::default()
        }));
        let mut blocks = [
            crank,
            BlockCell::new([0; 3], "simulated:torsion_spring", East),
        ];
        let stalled = evaluate_onboard(&blocks, 64., 0.).solution;
        let input = stalled.networks[stalled.network_of[&[0; 3]]];
        assert_eq!((input.capacity, input.stress), (256., 512.));
        assert!(input.overstressed);
        assert_eq!(stalled.speeds[&[-1, 0, 0]], 0.);
        blocks[1].facing = North;
        let free = evaluate_onboard(&blocks, 64., 0.).solution;
        assert_eq!(free.speeds[&[-1, 0, 0]], -32.);
    }

    #[test]
    fn torsion_spring_return_drives_only_its_front_network_and_stalls_under_load() {
        let mut spring = BlockCell::new([0; 3], "simulated:torsion_spring", East);
        spring.machine = Some(Box::new(Machine {
            generated: -32.,
            ..Default::default()
        }));
        let mut blocks = [
            BlockCell::new([-1, 0, 0], "create:creative_motor", East),
            spring,
            BlockCell::new([1, 0, 0], "create:shaft", East),
            BlockCell::new([2, 0, 0], "aeronautics:wooden_propeller", East),
        ];
        let active = evaluate_onboard(&blocks, 64., 0.);
        assert_eq!(active.solution.speeds[&[0; 3]], 16.);
        assert_eq!(active.drives[&[2, 0, 0]], -32.);
        let front = active.solution.networks[active.solution.network_of[&[1, 0, 0]]];
        assert_eq!((front.stress, front.capacity), (256., 256.));
        blocks[2].id = "create:mechanical_press".into();
        let stalled = evaluate_onboard(&blocks, 64., 0.);
        assert_eq!(stalled.spring_outputs[&[0; 3]], 0.);
        assert_eq!(stalled.drives[&[2, 0, 0]], 0.);
        assert_eq!(stalled.solution.speeds[&[0; 3]], 16.);
        blocks[2].id = "create:creative_motor".into();
        blocks[2].facing = West;
        blocks[2].machine = Some(Box::new(Machine {
            target: Some(-16),
            ..Default::default()
        }));
        let jammed = evaluate_onboard(&blocks, 64., 0.);
        assert_eq!(jammed.solution.breaks, vec![[1, 0, 0]]);
        assert_eq!(jammed.spring_outputs[&[0; 3]], 0.);
    }

    #[test]
    fn a_disengaged_clutch_keeps_the_returning_spring_free_of_the_far_motor() {
        let mut spring = BlockCell::new([0; 3], "simulated:torsion_spring", East);
        spring.machine = Some(Box::new(Machine {
            generated: 32.,
            ..Default::default()
        }));
        let parts = [
            spring,
            BlockCell::new([1, 0, 0], "create:clutch", East),
            BlockCell::new([1, 1, 0], "minecraft:redstone_block", Up),
            BlockCell::new([2, 0, 0], "create:creative_motor", West),
        ];
        let net = evaluate_onboard(&parts, 64., 0.);
        assert_eq!(net.spring_outputs[&[0; 3]], 32.);
        assert_eq!(net.solution.speeds[&[2, 0, 0]], -16.);
        assert!(net.solution.breaks.is_empty());
    }

    #[test]
    fn mounted_potato_cannon_transmits_signed_speed_with_reference_impact() {
        let mut motor = BlockCell::new([0, 0, 0], "create:creative_motor", East);
        motor.machine = Some(Box::new(Machine {
            target: Some(-32),
            ..Default::default()
        }));
        let mut cannon = BlockCell::new([1, 0, 0], "aeronautics:mounted_potato_cannon", South);
        cannon.machine = Some(Box::new(Machine {
            properties: vec![
                ("axis_along_first".into(), "true".into()),
                ("blocked".into(), "true".into()),
                ("powered".into(), "true".into()),
            ],
            ..Default::default()
        }));
        let mut lever = BlockCell::new([1, 0, 1], "minecraft:lever", North);
        lever.powered = true;
        let mut blocks = [
            motor,
            cannon,
            BlockCell::new([2, 0, 0], "create:shaft", East),
            lever,
        ];

        let net = evaluate_onboard(&blocks, 64.0, 0.0);
        assert_eq!(net.solution.speeds.get(&[2, 0, 0]), Some(&-32.0));
        assert_eq!(net.signals.get(&[1, 0, 0]), Some(&15));
        assert!(!net.drives.contains_key(&[1, 0, 0]));
        let network = net.solution.network_of[&[1, 0, 0]];
        assert_eq!(net.solution.networks[network].stress, 64.0);

        blocks[1].machine.as_mut().unwrap().properties[0].1 = "false".into();
        let disconnected = evaluate_onboard(&blocks, 64.0, 0.0);
        assert_eq!(
            disconnected
                .solution
                .speeds
                .get(&[2, 0, 0])
                .copied()
                .unwrap_or(0.0),
            0.0
        );
    }

    #[test]
    fn smart_nose_takes_power_only_from_behind_and_reverses_thrust() {
        for face in [North, South, East, West] {
            let d = Dir::from_name(face.as_str()).unwrap();
            let loc = d.normal();
            let mut parts = [
                BlockCell::new([0; 3], "create:creative_motor", face),
                BlockCell::new(loc, "aeronautics:smart_propeller", face),
            ];
            let rpm = |parts: &[BlockCell]| {
                evaluate_onboard(parts, 64., 0.)
                    .drives
                    .get(&loc)
                    .copied()
                    .unwrap_or_default()
            };
            assert!(rpm(&parts) > 0.);
            parts[1].machine = Some(Box::new(Machine {
                properties: vec![("reversed".into(), "true".into())],
                ..Default::default()
            }));
            assert!(rpm(&parts) < 0.);
            parts[1].facing = crate::Facing::from_name(d.opposite().name()).unwrap();
            assert_eq!(rpm(&parts), 0.);
        }
    }

    #[test]
    fn propulsion_follows_each_shaft_even_at_full_pilot_input() {
        use crate::{PilotInput, RigidContraption};
        let craft = |part: &str, power| {
            let mut lever = BlockCell::new([1, 0, -1], "minecraft:lever", East);
            lever.powered = power;
            let mut ship = RigidContraption::from_blocks(
                1,
                [0., 80., 0.],
                vec![
                    BlockCell::new([0, 0, 0], "create:creative_motor", North),
                    BlockCell::new([0, 0, -1], part, North),
                    BlockCell::new([0, 0, -2], "aeronautics:wooden_propeller", North),
                    BlockCell::new([3, 0, -2], "aeronautics:wooden_propeller", North),
                    lever,
                ],
            );
            ship.step(
                0.05,
                PilotInput {
                    throttle: 1.,
                    ..Default::default()
                },
                |_| false,
            );
            ship
        };
        let forward = craft("create:clutch", false);
        assert!(forward.velocity[2] < 0.);
        let angles: BTreeMap<_, _> = forward.rotor_angles.iter().copied().collect();
        assert!(angles[&[0, 0, -2]] > 0.);
        assert_eq!(angles[&[3, 0, -2]], 0.);
        assert!(craft("create:gearshift", true).velocity[2] > 0.);
        for stopped in [
            craft("create:clutch", true),
            craft("minecraft:stone", false),
        ] {
            assert_eq!(stopped.engine_rpm, 0.);
            assert!(stopped.velocity[2].abs() < 1e-7);
        }
    }

    #[test]
    fn axle_traction_requires_power_and_overload_halts_it() {
        use crate::{
            TireKind, mass::compute_mass_properties, math::IDENTITY_QUAT, wheels::step_with_raycast,
        };
        let mut wheel = BlockCell::new([2, 0, 0], "offroad:wheel_mount", East);
        wheel.tire = Some(TireKind::Standard);
        let mut parts = [
            BlockCell::new([0, 0, 0], "create:hand_crank", West),
            BlockCell::new([1, 0, 0], "create:shaft", East),
            wheel,
        ];
        parts[0].machine = Some(Box::new(Machine {
            crank_ticks: 2,
            ..Default::default()
        }));
        let drive = |parts: &[BlockCell]| {
            step_with_raycast(
                [0.; 3],
                [0.; 3],
                IDENTITY_QUAT,
                [0.; 3],
                &compute_mass_properties(parts),
                parts,
                Default::default(),
                0.05,
                &[],
                &[],
                &evaluate_onboard(parts, 64., 0.),
                |_, _, _| Some(0.1),
            )
        };
        // The west-facing crank supplies -32 RPM along X. The Offroad
        // mount drives along Z with the same sign, irrespective of facing.
        assert_eq!(drive(&parts).force_world[2], -4480.);
        parts[0].machine.as_mut().unwrap().backwards = true;
        assert_eq!(drive(&parts).force_world[2], 4480.);
        parts[0].machine.as_mut().unwrap().backwards = false;
        parts[1].id = "create:mechanical_press".into();
        assert_eq!(drive(&parts).force_world[2], 0.);
        assert_eq!(drive(&parts).wheel_states[0].spin_rad, 0.);
    }

    #[test]
    fn ratios_and_jams_are_local_to_each_connected_network() {
        let mut blocks = vec![
            BlockCell::new([0, 0, 0], "create:creative_motor", East),
            BlockCell::new([1, 0, 0], "create:large_cogwheel", East),
            BlockCell::new([1, 1, 1], "create:cogwheel", East),
            BlockCell::new([2, 1, 1], "aeronautics:wooden_propeller", East),
            BlockCell::new([0, 4, 0], "create:creative_motor", North),
            BlockCell::new([0, 4, -1], "aeronautics:andesite_propeller", North),
        ];
        let good = evaluate_onboard(&blocks, 70., 0.);
        assert_eq!(good.drives[&[2, 1, 1]], -32.);
        assert_eq!(good.drives[&[0, 4, -1]], 16.);
        blocks[0].machine = Some(Box::new(Machine {
            target: Some(129),
            ..Default::default()
        }));
        let jam = evaluate_onboard(&blocks, 70., 0.);
        assert_eq!(jam.solution.breaks.len(), 1);
        assert_eq!(jam.drives[&[2, 1, 1]], 0.);
        assert_eq!(jam.drives[&[0, 4, -1]], 16.);
        assert_eq!(good.drives[&[2, 1, 1]], -32.);
    }

    #[test]
    fn an_overloaded_crank_recovers_when_the_press_is_disconnected() {
        let mut blocks = vec![
            BlockCell::new([0, 0, 0], "create:hand_crank", West),
            BlockCell::new([1, 0, 0], "create:mechanical_press", East),
            BlockCell::new([2, 0, 0], "aeronautics:wooden_propeller", East),
        ];
        blocks[0].machine = Some(Box::new(Machine {
            crank_ticks: 1,
            ..Default::default()
        }));
        let net = evaluate_onboard(&blocks, 64., 0.);
        let network = net.solution.networks[0];
        assert_eq!((network.capacity, network.stress), (256., 512.));
        assert!(network.overstressed);
        assert_eq!(net.drives[&[2, 0, 0]], 0.);
        blocks[1].id = "create:shaft".into();
        assert_eq!(evaluate_onboard(&blocks, 64., 0.).drives[&[2, 0, 0]], -32.);
        blocks[1].facing = Up;
        assert_eq!(evaluate_onboard(&blocks, 64., 0.).drives[&[2, 0, 0]], 0.);
    }
}

#[cfg(test)]
mod directional_tests {
    use super::super::evaluate_onboard;
    use super::*;
    use crate::Facing;

    fn block(at: Dir, id: &str, face: Dir) -> BlockCell {
        BlockCell::new(at.normal(), id, Facing::from_name(face.name()).unwrap())
    }

    #[test]
    fn gearing_and_neutral_work_from_both_ends_of_every_axle() {
        for face in Dir::ALL {
            for first in [false, true] {
                let axis = rules::gauges::rotation_axis(face, first);
                for out in rules::gearshift::ends(axis) {
                    let mut shift = block(face, "simulated:directional_gearshift", face);
                    shift.local = [0; 3];
                    shift.machine = Some(Box::new(Machine {
                        properties: vec![("axis_along_first".into(), first.to_string())],
                        ..Default::default()
                    }));
                    let motor = block(out.opposite(), "create:creative_motor", out);
                    let shaft = block(out, "create:shaft", out);
                    for (left, right, ratio) in [
                        (true, false, 1.),
                        (false, true, -1.),
                        (true, true, 0.),
                        (false, false, 0.),
                    ] {
                        let mut cells = vec![shift.clone(), motor.clone(), shaft.clone()];
                        for (on, side) in [(left, face), (right, face.opposite())] {
                            if on {
                                cells.push(block(side, "minecraft:redstone_block", side));
                            }
                        }
                        let net = evaluate_onboard(&cells, 64., 0.);
                        assert_eq!(net.gearshift_inputs[&[0; 3]], (left, right));
                        let rpm = |dir: Dir| {
                            net.solution
                                .speeds
                                .get(&dir.normal())
                                .copied()
                                .unwrap_or(0.)
                        };
                        assert_eq!(rpm(out.opposite()), 16. * out.sign() as f32);
                        assert_eq!(
                            rpm(out),
                            ratio * rpm(out.opposite()),
                            "{face:?} {out:?} {left} {right}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_side_source_and_a_diode_facing_away_cannot_engage_a_gearshift() {
        let shift = BlockCell::new([0; 3], "simulated:directional_gearshift", Facing::North);
        let mut diode = block(Dir::North, "simulated:redstone_inductor", Dir::South);
        diode.machine = Some(Box::new(Machine {
            signal: 1,
            ..Default::default()
        }));
        let side = block(Dir::West, "minecraft:redstone_block", Dir::West);
        let mut blocks = [shift, diode, side];
        let inputs = |grid: &[BlockCell]| evaluate_onboard(grid, 64., 0.).gearshift_inputs[&[0; 3]];
        assert_eq!(inputs(&blocks), (false, false));
        blocks[1].facing = Facing::North;
        assert_eq!(inputs(&blocks), (true, false));
    }
}
