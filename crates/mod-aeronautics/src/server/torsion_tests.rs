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
