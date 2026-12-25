use super::*;

const POS: Pos = [10, 65, 10];
const MOTOR: Pos = [9, 65, 10];
const PROP: Pos = [11, 65, 10];
const POWER: Pos = [10, 66, 10];

fn setup() -> (World, ActiveVessel) {
    let mut w = World::default();
    w.blocks
        .extend([(POS, state(83)), (MOTOR, state(9)), (PROP, state(13))]);
    w.blocks.insert(POWER, state(72));
    let mut data = Compound::new();
    data.insert("ScrollValue".into(), Tag::Int(60));
    w.contents.insert(MOTOR, data);
    let mut spring = Compound::new();
    spring.insert("Custom".into(), Tag::Int(42));
    w.contents.insert(POS, spring);
    load(&w);
    lock()
        .glued_boxes
        .insert(DIM.into(), vec![[MOTOR, [11, 66, 10]]]);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    let v = lock().vessels.remove(&id).unwrap();
    (w, v)
}

fn step(w: &mut World, v: &mut ActiveVessel) -> f32 {
    aeronautics_physics::rapier_world::prepare_onboard(&mut v.body, None);
    let rpm = v.body.onboard.drives[&[1, 0, 0]];
    sublevel::Batch::capture(v)
        .tick(w, &mut v.body)
        .unwrap()
        .apply(v);
    rpm
}

fn angle(nbt: &Compound) -> f64 {
    let Tag::Compound(out) = &nbt[&"TorsionSpringOutput".into()] else {
        panic!()
    };
    let Tag::Double(bits) = out[&"Angle".into()] else {
        panic!()
    };
    f64::from_bits(bits)
}

fn stored(v: &ActiveVessel) -> f64 {
    let i = v
        .body
        .blocks
        .iter()
        .position(|b| b.id == torsion::BLOCK)
        .unwrap();
    angle(&v.cargo[i].data().unwrap().unwrap())
}

#[test]
fn winding_survives_reload_and_landing_before_rewinding_without_input() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut v) = setup();
    let id = v.body.id;
    assert_eq!(step(&mut w, &mut v), 0.);
    assert_eq!(step(&mut w, &mut v), 60.);
    assert_eq!(stored(&v), 18.);
    lock().vessels.insert(id, v);
    persist(&w, &lock()).unwrap();
    clear();
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    for degrees in [36., 54., 72., 90., 90., 90.] {
        assert_eq!(step(&mut w, &mut v), 60.);
        assert_eq!(stored(&v), degrees);
    }
    assert_eq!(step(&mut w, &mut v), 0.);
    let i = v
        .body
        .blocks
        .iter()
        .position(|b| b.id == "create:creative_motor")
        .unwrap();
    sublevel::configure(&mut v.body.blocks[i], &mut v.cargo[i], 0).unwrap();
    for _ in 0..3 {
        assert_eq!(step(&mut w, &mut v), 0.);
        assert_eq!(stored(&v), 90.);
    }
    lock().vessels.insert(id, v);
    w.refuse_save = true;
    assert!(disassemble_vessel(&mut w, id, None).is_err());
    assert!(!w.contents.contains_key(&POS));
    w.refuse_save = false;
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(84));
    assert_eq!(angle(&w.contents[&POS]), 90.);
    assert_eq!(w.contents[&POS][&"Custom".into()], Tag::Int(42));
    w.blocks.insert(POWER, state(0));
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    assert_eq!(step(&mut w, &mut v), 0.);
    for degrees in [72., 54., 36., 18., 0., 0., 0.] {
        assert_eq!(step(&mut w, &mut v), -60.);
        assert_eq!(stored(&v), degrees);
    }
    assert_eq!(step(&mut w, &mut v), 0.);
    clear();
}

#[test]
fn legacy_plain_spring_lands_before_its_first_tick() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut v) = setup();
    let id = v.body.id;
    let i = v
        .body
        .blocks
        .iter()
        .position(|b| b.id == torsion::BLOCK)
        .unwrap();
    v.cargo[i] = Cell::empty(state(83)).pack(&w).unwrap();
    lock().vessels.insert(id, v);
    persist(&w, &lock()).unwrap();
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(83));
    assert!(w.contents[&POS].is_empty());
    clear();
}

#[test]
fn a_negative_drive_stops_at_the_configured_angle_on_a_fractional_last_step() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut v) = setup();
    for (cell, cargo) in v.body.blocks.iter_mut().zip(&mut v.cargo) {
        if cell.id == torsion::BLOCK {
            let mut data = cargo.data().unwrap().unwrap();
            data.insert("ScrollValue".into(), Tag::Int(45));
            cargo.replace_data(&data).unwrap();
        } else if cell.id == "create:creative_motor" {
            sublevel::configure(cell, cargo, -64).unwrap();
        }
    }
    assert_eq!(step(&mut w, &mut v), 0.);
    for angle in [-19.2, -38.4, -45., -45., -45.] {
        assert_eq!(step(&mut w, &mut v), -64.);
        assert!((stored(&v) - angle).abs() < 1e-5);
    }
    assert_eq!(step(&mut w, &mut v), 0.);
    assert_eq!(stored(&v), -45.);
    clear();
}

#[test]
fn sequenced_spring_advertises_the_whole_stroke_through_gears_until_stop_and_rewind() {
    use create_kinetics::rules::sequenced_gearshift::{Instruction, Modifier, Op};
    use create_kinetics::{Axis, Dir, Kind, Node, ShaftSource, solve_with_shaft_sources};
    use std::collections::BTreeMap;

    // 30 RPM, reverse x2, 25 degrees. A large cog doubles the spring's output
    // on the way to a second spring. Neither spring can drive the motor.
    let step = Instruction {
        modifier: Modifier::BackFast,
        ..Instruction::with(Op::TurnAngle, 25)
    };
    let first = [2, 0, 0];
    let second = [4, 1, 1];
    let rear = Node::passive(Kind::shafts(&[Dir::West]));
    let mut nodes = BTreeMap::from([
        (
            [0; 3],
            Node {
                generated: 30.,
                capacity: 1024.,
                ..Node::passive(Kind::Motor(Dir::East))
            },
        ),
        (
            [1, 0, 0],
            Node::passive(Kind::sequenced_with_angle(
                Axis::X,
                -2,
                step.turn_angle(30.),
            )),
        ),
        (first, rear),
        ([3, 0, 0], Node::passive(Kind::LargeCogwheel(Axis::X))),
        ([3, 1, 1], Node::passive(Kind::Cogwheel(Axis::X))),
        (second, rear),
    ]);
    let mut data = Compound::new();
    let mut follower = Compound::new();
    for (i, (actual, degrees, downstream)) in [
        (0., 0., 0.),
        (-60., -18., 0.),
        (-60., -25., 36.),
        (0., -25., 50.),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 2 {
            nodes.insert([1, 0, 0], Node::passive(Kind::sequenced(Axis::X, 0)));
        }
        let (rpm, turn_angle) = torsion::drive(&data);
        let source = ShaftSource {
            face: Dir::East,
            rpm,
            capacity: 8.,
            turn_angle,
        };
        let solved =
            solve_with_shaft_sources(&nodes, &BTreeMap::new(), &BTreeMap::from([(first, source)]));
        assert_eq!(source.solved_speed(first, &nodes, &solved), actual);
        assert_eq!(solved.angle_limit([0; 3]), None);
        assert_eq!(solved.angle_limit(first), (i < 2).then_some(25.));
        assert_eq!(solved.angle_limit(second), (actual != 0.).then_some(50.));
        torsion::advance(
            &mut data,
            solved.speeds[&first],
            actual,
            true,
            solved.angle_limit(first),
        );
        let next = torsion::queued(&follower);
        torsion::advance(
            &mut follower,
            solved.speeds[&second],
            next,
            true,
            solved.angle_limit(second),
        );
        assert_eq!(angle(&data), degrees);
        if i == 0 {
            assert_eq!(torsion::queued(&follower), 0.);
        } else {
            assert_eq!(angle(&follower), downstream);
        }
    }
    torsion::advance(&mut data, 0., 0., false, None);
    let (rpm, turn) = torsion::drive(&data);
    assert_eq!((rpm, turn.unwrap().effective(rpm)), (60., 25.));
}

#[test]
fn vessel_reloads_a_partial_gearshift_turn_with_its_original_front_limit() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let motor = [8, 65, 10];
    w.blocks.extend([
        (motor, state(9)),
        (MOTOR, state(85)),
        (POS, state(83)),
        (PROP, state(13)),
        ([9, 66, 10], state(72)),
        (POWER, state(72)),
    ]);
    let mut input = Compound::new();
    input.insert("ScrollValue".into(), Tag::Int(30));
    w.contents.insert(motor, input);
    let mut turn = Compound::new();
    turn.insert("Type".into(), Tag::String("TURN_ANGLE".into()));
    turn.insert("Modifier".into(), Tag::String("BACK_FAST".into()));
    turn.insert("Value".into(), Tag::Int(25));
    let mut program = Compound::new();
    program.insert("Instructions".into(), Tag::List(vec![Tag::Compound(turn)]));
    w.contents.insert(MOTOR, program);
    w.contents.insert(POS, Compound::new());
    load(&w);
    lock()
        .glued_boxes
        .insert(DIM.into(), vec![[motor, [11, 66, 10]]]);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    let mut vessel = lock().vessels.remove(&id).unwrap();
    assert_eq!(step(&mut w, &mut vessel), 0.);
    assert_eq!(step(&mut w, &mut vessel), 0.);
    assert_eq!(vessel.body.onboard.solution.angle_limit([0; 3]), Some(25.));
    assert_eq!(step(&mut w, &mut vessel), -60.);
    assert_eq!(stored(&vessel), -18.);
    lock().vessels.insert(id, vessel);
    persist(&w, &lock()).unwrap();
    clear();
    load(&w);
    let mut vessel = lock().vessels.remove(&id).unwrap();
    assert_eq!(step(&mut w, &mut vessel), -60.);
    assert_eq!(
        vessel.body.onboard.solution.angle_limit([1, 0, 0]),
        Some(25.)
    );
    assert_eq!(stored(&vessel), -25.);
    assert_eq!(step(&mut w, &mut vessel), 0.);
    assert_eq!(vessel.body.onboard.solution.angle_limit([1, 0, 0]), None);
    assert_eq!(stored(&vessel), -25.);
    clear();
}

#[test]
fn stalled_output_keeps_its_travel_and_a_live_turn_keeps_its_initial_limit() {
    let mut data = Compound::new();
    torsion::advance(&mut data, 60., 0., true, Some(25.));
    // One stalled tick spends time but no angle. A changed rear context at
    // unchanged speed affects only the next stroke (Output.beginTurnTo).
    for (actual, expected) in [(0., 0.), (60., 18.), (60., 25.)] {
        torsion::advance(&mut data, 60., actual, true, Some(40.));
        assert_eq!(angle(&data), expected);
        let (rpm, turn) = torsion::drive(&data);
        assert_eq!((rpm, turn.unwrap().effective(rpm)), (60., 25.));
    }
    torsion::advance(&mut data, 0., 60., true, None);
    assert_eq!(angle(&data), 25.);
    assert_eq!(torsion::drive(&data), (0., None));
}

#[test]
fn stationary_power_change_preserves_a_wound_spring_until_the_first_solve() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World {
        signal: 15,
        ..World::default()
    };
    w.blocks.insert(POS, state(83));
    let mut data = Compound::new();
    assert!(torsion::advance(&mut data, 60., 0., false, None));
    assert!(torsion::advance(&mut data, 60., 60., false, None));
    assert!(torsion::tick_world(&mut w, POS, &mut data));
    assert_eq!(w.blocks[&POS], state(84));
    assert_eq!(angle(&data), 18.);
    assert_eq!(torsion::queued(&data), 60.);
}

#[test]
fn reversing_the_motor_finishes_the_current_step_and_pauses_before_reversing() {
    let mut data = Compound::new();
    for (input, actual, expected, command) in [
        (60., 0., 0., 60.),
        (60., 60., 18., 60.),
        (-40., 60., 36., 0.),
        (-40., 0., 36., -40.),
        (-40., -40., 24., -40.),
        (-40., 0., 24., -40.),
        (0., -40., 12., 0.),
        (0., 0., 12., -40.),
        (0., -40., 0., -40.),
    ] {
        assert!(torsion::advance(&mut data, input, actual, false, None));
        assert_eq!((angle(&data), torsion::queued(&data)), (expected, command));
    }
}

#[test]
fn lateral_angle_setting_survives_landing_and_rejects_wrong_targets_and_values() {
    use crate::interact::{VALUE_TORSION, VesselHit, VesselInteraction, classify_hit};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, v) = setup();
    let id = v.body.id;
    let i = v
        .body
        .blocks
        .iter()
        .position(|c| c.id == torsion::BLOCK)
        .unwrap();
    let motor = v
        .body
        .blocks
        .iter()
        .position(|c| c.id == "create:creative_motor")
        .unwrap();
    let cell = &v.body.blocks[i];
    let mut hit = VesselHit {
        vessel_id: id,
        block_index: i,
        local: cell.local,
        local_point: [0.1875, 0.5, 0.],
        hit_face: None,
        block_id: cell.id.clone(),
        distance: 2.,
    };
    assert_eq!(
        classify_hit(&hit, "", false),
        Some(VesselInteraction::OpenValueBox {
            vessel_id: id,
            block_index: i,
            kind: VALUE_TORSION
        })
    );
    assert!(torsion::panel_hit(&hit, cell));
    hit.local_point = [0., 0.5, 0.5];
    assert!(!torsion::panel_hit(&hit, cell));
    assert_eq!(value_box_bounds(VALUE_TORSION, cell), Some((90, 1, 360, 1)));
    w.online.push(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 7),
        7,
    ));
    w.feet = Some([10.5, 64., 8.]);
    lock().vessels.insert(id, v);
    for value in [1, 360, 45] {
        apply_block_setting(&mut w, 7, id, i, VALUE_TORSION, value);
        assert_eq!(
            value_box_bounds(VALUE_TORSION, &lock().vessels[&id].body.blocks[i]),
            Some((value, 1, 360, 1))
        );
    }
    for value in [0, 361, -1] {
        apply_block_setting(&mut w, 7, id, i, VALUE_TORSION, value);
    }
    apply_block_setting(&mut w, 7, id, motor, VALUE_TORSION, 123);
    w.feet = Some([10.5, 64., -50.]);
    apply_block_setting(&mut w, 7, id, i, VALUE_TORSION, 123);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.contents[&POS][&"ScrollValue".into()], Tag::Int(45));
    assert_eq!(w.contents[&MOTOR][&"ScrollValue".into()], Tag::Int(60));
    assert_eq!(w.contents[&POS][&"Custom".into()], Tag::Int(42));
    clear();
}

#[test]
fn stationary_comparator_refreshes_after_limit_edits_and_forgets_a_removed_spring() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World {
        signal: 15,
        ..World::default()
    };
    clear();
    w.blocks.insert(POS, state(84));
    let mut data = Compound::new();
    torsion::advance(&mut data, 60., 0., true, None);
    torsion::advance(&mut data, 60., 60., true, None);
    torsion::advance(&mut data, 0., 60., true, None);
    assert_eq!(angle(&data), 36.);
    let pos = api::BlockPos::new(10, 65, 10);
    let read = |w: &World, face| {
        let mut event = api::AnalogOutputEvent {
            dimension: api::LevelDimension::Overworld,
            pos,
            state: state(84),
            face,
            output: -1,
        };
        api::BlockPart::analog_output(&torsion::Spring, w, &mut event);
        event.output
    };
    torsion::tick_world(&mut w, POS, &mut data);
    assert_eq!(read(&w, api::Direction::South), 6);
    assert_eq!(read(&w, api::Direction::North), 0);
    assert_eq!(read(&w, api::Direction::East), 0);
    torsion::tick_world(&mut w, POS, &mut data);
    assert_eq!(w.comparator_updates, vec![POS]);
    data.insert("ScrollValue".into(), Tag::Int(45));
    torsion::tick_world(&mut w, POS, &mut data);
    assert_eq!(read(&w, api::Direction::South), 12);
    assert_eq!(w.comparator_updates, vec![POS, POS]);
    api::BlockPart::on_block_state_change(
        &torsion::Spring,
        api::LevelSide::Server(&mut w),
        &mut api::OnBlockStateChangeEvent {
            dimension: api::LevelDimension::Overworld,
            pos,
            state: state(84),
            old: state(84),
            new: state(0),
            predicted: false,
        },
    );
    assert_eq!(read(&w, api::Direction::South), 0);
    clear();
}

#[test]
fn onboard_comparator_sends_only_the_wound_side_forward_without_self_locking() {
    use aeronautics_physics::{BlockCell, Facing};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut vessel) = setup();
    step(&mut w, &mut vessel);
    step(&mut w, &mut vessel);
    assert_eq!(stored(&vessel), 18.);
    let spring = vessel
        .body
        .blocks
        .iter()
        .find(|b| b.id == torsion::BLOCK)
        .unwrap()
        .clone();
    let mut cells = [
        spring,
        BlockCell::new([0, 0, 1], "minecraft:comparator", Facing::North),
        BlockCell::new([0, 0, 2], "create:clutch", Facing::East),
        BlockCell::new([1, 0, 1], "create:clutch", Facing::East),
        BlockCell::new([0, 0, -1], "minecraft:comparator", Facing::South),
        BlockCell::new([0, 0, -2], "create:clutch", Facing::East),
    ];
    let net = aeronautics_physics::onboard::evaluate_onboard(&cells, 65., 0.);
    assert_eq!(net.signals.get(&[0, 0, 2]), Some(&3));
    for pos in [[0; 3], [1, 0, 1], [0, 0, -2]] {
        assert!(!net.signals.contains_key(&pos));
    }
    cells[1].facing = Facing::South;
    let away = aeronautics_physics::onboard::evaluate_onboard(&cells, 65., 0.);
    assert!(!away.signals.contains_key(&[0, 0, 2]));
    clear();
}

#[test]
fn a_vessel_comparator_uses_the_stronger_side_and_its_saved_mode() {
    use aeronautics_physics::{BlockCell, Facing, mass::Machine, onboard::evaluate_onboard};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut vessel) = setup();
    for _ in 0..3 {
        step(&mut w, &mut vessel);
    }
    // 36 out of 90 degrees supplies six. The two wires get independent
    // strengths from analog levers, without powering the spring directly.
    let spring = vessel
        .body
        .blocks
        .iter()
        .find(|b| b.id == torsion::BLOCK)
        .unwrap()
        .clone();
    let lever = |x, signal| {
        let mut cell = BlockCell::new([x, 0, 1], "create:analog_lever", Facing::East);
        cell.machine = Some(Box::new(Machine {
            signal,
            ..Default::default()
        }));
        cell
    };
    let mut cells = [
        spring,
        BlockCell::new([0, 0, 1], "minecraft:comparator", Facing::North),
        BlockCell::new([0, 0, 2], "create:clutch", Facing::East),
        BlockCell::new([1, 0, 1], "minecraft:redstone_wire", Facing::North),
        BlockCell::new([-1, 0, 1], "minecraft:redstone_wire", Facing::North),
        lever(2, 2),
        lever(-2, 4),
    ];
    for (mode, left, right, expected) in [
        (87, 4, 2, 6),
        (87, 1, 6, 6),
        (87, 7, 0, 0),
        (88, 4, 2, 2),
        (88, 1, 5, 1),
        (88, 6, 1, 0),
        (88, 1, 12, 0),
    ] {
        let cargo = Cell::empty(state(mode)).pack(&w).unwrap();
        sublevel::project(&mut cells[1], &cargo).unwrap();
        cells[5] = lever(2, right);
        cells[6] = lever(-2, left);
        let net = evaluate_onboard(&cells, 65., 0.);
        assert_eq!(net.signals.get(&[0, 0, 2]).copied().unwrap_or(0), expected);
        assert!(!net.signals.contains_key(&[0; 3]));
    }
    cells[5] = lever(2, 0);
    cells[6] = lever(-2, 0);
    cells[3].id = "minecraft:redstone_block".into();
    cells.reverse();
    let net = evaluate_onboard(&cells, 65., 0.);
    assert!(!net.signals.contains_key(&[0, 0, 2]));
    clear();
}

#[test]
fn using_a_carried_comparator_switches_mode_without_rotating_it_or_losing_power() {
    use crate::interact::{VesselHit, VesselInteraction, classify_hit};
    let hit = VesselHit {
        vessel_id: 9,
        block_index: 2,
        local: [0, 0, 1],
        local_point: [0.5, 0.125, 1.5],
        hit_face: None,
        block_id: "minecraft:comparator".into(),
        distance: 2.,
    };
    assert_eq!(
        classify_hit(&hit, "", false),
        Some(VesselInteraction::ToggleBlock {
            vessel_id: 9,
            block_index: 2
        })
    );
    let mut state = "minecraft:comparator[facing=west,mode=compare,powered=true]".to_owned();
    for (mode, pitch) in [("subtract", 0.55), ("compare", 0.5)] {
        let (next, _, sound, tone) = toggle_onboard_block_state(&hit.block_id, &state).unwrap();
        let changed = CreateState::parse(&next);
        assert_eq!(changed.get("mode"), Some(mode));
        assert_eq!(changed.get("facing"), Some("west"));
        assert!(changed.flag("powered"));
        assert_eq!((sound, tone), ("minecraft:block.comparator.click", pitch));
        state = next;
    }
}

#[test]
fn a_reloaded_comparator_can_read_through_one_stone_but_not_glass_or_two_stones() {
    use aeronautics_physics::{BlockCell, Facing, onboard::evaluate_onboard};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for (material, gap, expected) in [(1, 1, 3), (89, 1, 0), (1, 2, 0)] {
        let mut w = World::default();
        let comparator = [10, 65, 11 + gap];
        w.blocks.extend([
            (POS, state(83)),
            (MOTOR, state(9)),
            (PROP, state(13)),
            (POWER, state(72)),
            (comparator, state(87)),
        ]);
        for z in 11..11 + gap {
            w.blocks.insert([10, 65, z], state(material));
        }
        let mut input = Compound::new();
        input.insert("ScrollValue".into(), Tag::Int(60));
        w.contents.insert(MOTOR, input);
        w.contents.insert(POS, Compound::new());
        load(&w);
        lock()
            .glued_boxes
            .insert(DIM.into(), vec![[MOTOR, [11, 66, 11 + gap]]]);
        let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
        let mut v = lock().vessels.remove(&id).unwrap();
        step(&mut w, &mut v);
        step(&mut w, &mut v);
        assert_eq!(stored(&v), 18.);
        lock().vessels.insert(id, v);
        persist(&w, &lock()).unwrap();
        clear();
        load(&w);
        let mut cells = lock().vessels.remove(&id).unwrap().body.blocks;
        let output = [0, 0, gap + 2];
        cells.push(BlockCell::new(output, "create:clutch", Facing::East));
        let net = evaluate_onboard(&cells, 65., 0.);
        assert_eq!(
            net.signals.get(&output).copied().unwrap_or(0),
            expected,
            "material={material}, gap={gap}"
        );
        clear();
    }
}

#[test]
fn only_builders_can_switch_a_vessel_comparator_and_broadcast_the_new_mode() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.insert(POS, state(87));
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    w.online.push(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 42),
        42,
    ));
    // The test player faces south. Aim through the base of the comparator.
    w.feet = Some([10.5, 65.0625 - 1.62, 8.]);
    w.deny_build = true;
    assert!(!try_interact_vessel(&mut w, 42, None, ""));
    assert_eq!(lock().vessels[&id].cargo[0].state, STATES[87]);
    assert!(w.sent.is_empty() && w.sounds.is_empty());

    w.deny_build = false;
    assert!(try_interact_vessel(&mut w, 42, None, ""));
    assert_eq!(lock().vessels[&id].cargo[0].state, STATES[88]);
    assert_eq!(w.sounds, ["minecraft:block.comparator.click"]);
    let (_, channel, volume, pitch) = w.sound_params[0];
    assert_eq!(
        (channel, volume, pitch),
        (api::SoundSource::Blocks, 0.3, 0.55)
    );
    assert_eq!(w.sent.len(), 1);
    let (uuid, packet) = &w.sent[0];
    let Some(ServerMsg::Snapshot(snap)) = ServerMsg::decode(&packet.0) else {
        panic!()
    };
    assert_eq!((*uuid, snap.id), (42, id));
    assert_eq!(snap.blocks[0].state.as_deref(), Some(STATES[88]));
    clear();
}

#[test]
fn a_vessel_comparator_reads_only_a_powered_repeater_facing_its_side() {
    use aeronautics_physics::{BlockCell, Facing, mass::Machine, onboard::evaluate_onboard};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut vessel) = setup();
    step(&mut w, &mut vessel);
    step(&mut w, &mut vessel);
    let spring = vessel
        .body
        .blocks
        .iter()
        .find(|b| b.id == torsion::BLOCK)
        .unwrap()
        .clone();
    let comparator = BlockCell {
        machine: Some(Box::new(Machine {
            properties: vec![("mode".into(), "compare".into())],
            ..Default::default()
        })),
        ..BlockCell::new([0, 0, 1], "minecraft:comparator", Facing::North)
    };
    let clutch = BlockCell::new([0, 0, 2], "create:clutch", Facing::East);
    // An east-side repeater reads east to emit west. Use the state parser
    // from lift so its facing cannot accidentally become an output normal.
    for (state, expected) in [
        ("minecraft:repeater[facing=east,powered=true]", 0),
        ("minecraft:repeater[facing=west,powered=true]", 3),
        ("minecraft:repeater[facing=east,powered=false]", 3),
    ] {
        let (id, facing, powered, _) = parse_state_props(state);
        let mut repeater = BlockCell::new([1, 0, 1], &id, facing);
        repeater.powered = powered;
        let net = evaluate_onboard(
            &[spring.clone(), comparator.clone(), clutch.clone(), repeater],
            65.,
            0.,
        );
        assert_eq!(net.signals.get(&[0, 0, 2]).copied().unwrap_or(0), expected);
    }
    clear();
}
