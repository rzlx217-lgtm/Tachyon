use super::*;

fn step(w: &mut World, v: &mut ActiveVessel) -> f32 {
    aeronautics_physics::rapier_world::prepare_onboard(&mut v.body, None);
    let rpm = v.body.onboard.drives[&[1, 0, 0]];
    sublevel::Batch::capture(v)
        .tick(w, &mut v.body)
        .unwrap()
        .apply(v);
    rpm
}

#[test]
fn fuel_burn_survives_reload_then_lands_with_the_unspent_stack() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let p = [10, 65, 10];
    let prop = [11, 65, 10];
    w.blocks.extend([(p, state(129)), (prop, state(13))]);
    let mut data = Compound::from([("Custom".into(), Tag::Int(42))]);
    let mut fuel = ItemStack::new(api::__private::parts_installation::item_key(13), 2).unwrap();
    fuel.set_components(Compound::from([(
        "minecraft:custom_name".into(),
        Tag::String("Reserve".into()),
    )]))
    .unwrap();
    sublevel::write_single(&w, &mut data, Some(&fuel)).unwrap();
    w.contents.insert(p, data);
    load(&w);
    lock().glued_boxes.insert(DIM.into(), vec![[p, prop]]);
    let (id, _) = assemble_at(&mut w, DIM, p, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    assert_eq!(v.body.blocks[0].machine.as_ref().unwrap().signal, 15);
    assert_eq!(step(&mut w, &mut v), 0.);
    assert_eq!(step(&mut w, &mut v), 32.);
    lock().vessels.insert(id, v);
    save(&w);
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    assert_eq!(v.body.blocks[0].machine.as_ref().unwrap().signal, 15);
    assert_eq!(step(&mut w, &mut v), 32.);
    lock().vessels.insert(id, v);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&p], state(130));
    let data = &w.contents[&p];
    assert_eq!(sublevel::number(data, "BurnTime"), Some(15_998));
    assert_eq!(sublevel::number(data, "Custom"), Some(42));
    assert_eq!(sublevel::read_single(&w, data).unwrap(), fuel.shrink(1));
    clear();
}

#[test]
fn engine_stops_after_last_tick_and_does_not_consume_non_fuels() {
    let w = World::default();
    let mut data = Compound::from([("BurnTime".into(), Tag::Int(1))]);
    let potato = ItemStack::of(api::__private::parts_installation::item_key(5));
    sublevel::write_single(&w, &mut data, Some(&potato)).unwrap();
    let cargo = Cell::empty_with_data(state(130), data).pack(&w).unwrap();
    let next = portable_engine::tick(&w, cargo).unwrap().unwrap();
    assert_eq!(next.state, STATES[129]);
    let data = next.data().unwrap().unwrap();
    assert_eq!(portable_engine::rpm(&data), 0);
    assert_eq!(sublevel::read_single(&w, &data).unwrap(), Some(potato));
    assert!(portable_engine::tick(&w, next).unwrap().is_none());
}

#[test]
fn gauge_includes_queued_fuel_and_saturates_without_overflow() {
    let w = World::default();
    let coal = ItemStack::of(api::__private::parts_installation::item_key(13));
    let potato = ItemStack::of(api::__private::parts_installation::item_key(5));
    for (ticks, strength) in [
        (0, 0),
        (1, 1),
        (199, 1),
        (200, 2),
        (2_799, 14),
        (2_800, 15),
        (i32::MAX, 15),
    ] {
        let data = Compound::from([("BurnTime".into(), Tag::Int(ticks))]);
        assert_eq!(portable_engine::comparator(&w, &data, None), strength);
        assert_eq!(
            portable_engine::comparator(&w, &data, Some(&potato)),
            strength
        );
        assert_eq!(portable_engine::comparator(&w, &data, Some(&coal)), 15);
    }
}

#[test]
fn stationary_gauge_publishes_only_changes_and_forgets_removed_engines() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    clear();
    let p = [10, 65, 10];
    w.blocks.insert(p, state(130));
    let pos = api::BlockPos::new(10, 65, 10);
    let read = |w: &World, face| {
        let mut event = api::AnalogOutputEvent {
            dimension: api::LevelDimension::Overworld,
            pos,
            state: state(130),
            face,
            output: -1,
        };
        api::BlockPart::analog_output(&portable_engine::Engine, w, &mut event);
        event.output
    };
    for power in [2, 2, 1] {
        portable_engine::publish(&mut w, p, power);
        assert_eq!(read(&w, api::Direction::North), i32::from(power));
        assert_eq!(read(&w, api::Direction::East), i32::from(power));
    }
    assert_eq!(w.comparator_updates, [p; 2]);
    api::BlockPart::on_block_state_change(
        &portable_engine::Engine,
        api::LevelSide::Server(&mut w),
        &mut api::OnBlockStateChangeEvent {
            dimension: api::LevelDimension::Overworld,
            pos,
            state: state(130),
            old: state(130),
            new: state(0),
            predicted: false,
        },
    );
    assert_eq!(read(&w, api::Direction::North), 0);
    clear();
}

#[test]
fn superheated_reverse_engine_keeps_base_speed_and_only_comparators_read_its_fuel() {
    use aeronautics_physics::{BlockCell, Facing};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let p = [10, 65, 10];
    w.blocks.insert(p, state(130));
    w.contents.insert(
        p,
        Compound::from([
            ("BurnTime".into(), Tag::Int(200)),
            ("SuperHeated".into(), Tag::Byte(1)),
            ("ScrollValue".into(), Tag::Int(1)),
        ]),
    );
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, p, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    let output = |engine: &BlockCell| {
        let cells = [
            engine.clone(),
            BlockCell::new([0, 0, 1], "minecraft:comparator", Facing::North),
            BlockCell::new([0, 0, 2], "create:clutch", Facing::East),
            BlockCell::new([-1, 0, 0], "create:clutch", Facing::East),
        ];
        let net = aeronautics_physics::onboard::evaluate_onboard(&cells, 65., 0.);
        assert!(!net.signals.contains_key(&[-1, 0, 0]));
        net.signals.get(&[0, 0, 2]).copied()
    };
    assert_eq!(output(&v.body.blocks[0]), Some(2));
    aeronautics_physics::rapier_world::prepare_onboard(&mut v.body, None);
    sublevel::Batch::capture(&v)
        .tick(&mut w, &mut v.body)
        .unwrap()
        .apply(&mut v);
    let data = v.cargo[0].data().unwrap().unwrap();
    assert_eq!(portable_engine::rpm(&data), -64);
    assert_eq!(sublevel::number(&data, "GeneratedSpeed"), Some(32));
    assert_eq!(output(&v.body.blocks[0]), Some(1));
    clear();
}
