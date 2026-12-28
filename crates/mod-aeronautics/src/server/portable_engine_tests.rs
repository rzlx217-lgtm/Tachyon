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
    let mut next = Cell::empty_with_data(state(130), data).pack(&w).unwrap();
    assert!(portable_engine::tick(&w, &mut next).unwrap());
    assert_eq!(next.state, STATES[129]);
    let data = next.data().unwrap().unwrap();
    assert_eq!(portable_engine::rpm(&data), 0);
    assert_eq!(sublevel::read_single(&w, &data).unwrap(), Some(potato));
    assert!(!portable_engine::tick(&w, &mut next).unwrap());
}

#[test]
fn superheat_is_sampled_when_smelting_starts_and_only_the_last_item_returns_a_container() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    clear();
    let mut w = World::default();
    let pos = [10, 65, 10];
    w.blocks.insert(pos, state(129));
    let fuel = api::__private::parts_installation::item_key(5);
    let container = api::__private::parts_installation::item_key(4);
    w.fuel_remainder = Some((fuel, container));
    let value = |n| Tag::Compound(Compound::from([("burn_time".into(), Tag::Int(n))]));
    let special = ("create:superheated_blaze_burner_fuels", "minecraft:potato");
    w.fuel_maps.insert(special, value(3200));
    let mut data = Compound::new();
    let mut slot = Some(ItemStack::new(fuel, 2).unwrap());
    assert!(!portable_engine::tick_world(
        &mut w, pos, &mut data, &mut slot
    ));
    assert_eq!(slot.as_ref().unwrap().count(), 2);
    w.fuel_maps
        .insert(("neoforge:furnace_fuels", "minecraft:potato"), value(2));
    assert!(portable_engine::tick_world(
        &mut w, pos, &mut data, &mut slot
    ));
    assert_eq!(sublevel::number(&data, "BurnTime"), Some(2));
    assert_eq!(portable_engine::rpm(&data), 64);
    assert_eq!(slot, Some(ItemStack::of(fuel)));
    sublevel::write_single(&w, &mut data, slot.as_ref()).unwrap();
    let mut cargo = Cell::empty_with_data(state(130), data).pack(&w).unwrap();
    w.fuel_maps.remove(&special);
    for (rpm, time, item) in [
        (64, 1, fuel),
        (32, 2, container),
        (32, 1, container),
        (0, 0, container),
    ] {
        assert!(portable_engine::tick(&w, &mut cargo).unwrap());
        let data = cargo.data().unwrap().unwrap();
        assert_eq!(sublevel::number(&data, "BurnTime"), Some(time));
        assert_eq!(portable_engine::rpm(&data), rpm);
        assert_eq!(
            sublevel::read_single(&w, &data).unwrap(),
            Some(ItemStack::of(item))
        );
    }
    clear();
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

#[test]
fn cake_behind_an_engine_provides_seven_bites_and_starts_the_shaft_on_the_next_tick() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    clear();
    let mut w = World::default();
    let engine = [10, 65, 10];
    let rear = [9, 65, 10];
    w.blocks.extend([(engine, state(129)), (rear, state(141))]);
    let level = w.level(DIM).unwrap();
    let epoch = api::WorldEpoch::new(1);
    // The box is [2,57,2]..[19,74,19]. Include a grazing body and a far
    // corner outside an eight-block sphere. Exclude exact contact, other
    // levels, and a non-player inside the box.
    for (id, dim, lo) in [
        (10, level, [18.9, 65., 10.]),
        (11, level, [2., 57., 2.]),
        (12, level, [19., 65., 10.]),
        (13, level, [1., 65., 10.]),
        (
            14,
            LevelRef::new(epoch, api::DimensionKey::NETHER),
            [10., 65., 10.],
        ),
        (1001, level, [10., 65., 10.]),
    ] {
        let entity = api::EntityRef::new(epoch, id);
        w.bodies
            .push((dim, entity, [lo, v_add(lo, [0.6, 1.8, 0.6])]));
        if id != 1001 {
            w.online
                .push(api::__private::game::player_ref(entity, id.into()));
        }
    }
    let mut data = Compound::new();
    let mut fuel = None;
    for tick in 59..=421 {
        w.clock = Some(tick);
        let changed = portable_engine::tick_world(&mut w, engine, &mut data, &mut fuel);
        assert_eq!(changed, tick >= 60);
        let bites = tick / 60;
        assert_eq!(
            w.blocks[&rear],
            if bites == 7 {
                state(0)
            } else {
                state(141 + bites as u32)
            }
        );
        assert_eq!(
            w.blocks[&engine],
            if tick > 60 { state(130) } else { state(129) }
        );
        assert_eq!(
            sublevel::number(&data, "EatingCake"),
            (tick % 60 == 0).then_some(1)
        );
        assert_eq!(
            sublevel::number(&data, "BurnTime").unwrap_or(0),
            (bites * 100 - (tick - 60).max(0)) as i32
        );
        assert_eq!(w.sounds.len(), bites as usize + usize::from(tick > 60));
        assert_eq!(w.stat_awards.len(), if tick >= 420 { 2 } else { 0 });
    }
    assert_eq!(
        w.stat_awards,
        [10, 11].map(|id| (
            id,
            api::StatType::Custom,
            "tachyon_aeronautics:portable_engines_fed".into(),
            1
        ))
    );
    assert_eq!(w.sounds[1], "simulated:block.portable_engine.activate");
    assert_eq!(
        w.sounds
            .iter()
            .filter(|s| s.as_str() == "minecraft:entity.generic.eat")
            .count(),
        7
    );
    assert_eq!(w.synced.len(), 14);
    assert!(fuel.is_none());
    clear();
}

#[test]
fn cakes_on_the_wrong_side_and_failed_writes_do_not_feed_the_engine() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    clear();
    let mut w = World::default();
    let engine = [10, 65, 10];
    let front = [11, 65, 10];
    let rear = [9, 65, 10];
    let mut data = Compound::new();
    let mut fuel = None;
    w.blocks.extend([(engine, state(129)), (front, state(141))]);
    w.clock = Some(60);
    assert!(!portable_engine::tick_world(
        &mut w, engine, &mut data, &mut fuel
    ));
    w.blocks.insert(rear, state(147));
    let entity = api::EntityRef::new(api::WorldEpoch::new(1), 7);
    w.online.push(api::__private::game::player_ref(entity, 7));
    w.bodies.push((
        w.level(DIM).unwrap(),
        entity,
        [[10., 65., 10.], [11., 67., 11.]],
    ));
    w.refuse_block = Some(rear);
    w.clock = Some(120);
    assert!(!portable_engine::tick_world(
        &mut w, engine, &mut data, &mut fuel
    ));
    assert!(data.is_empty() && w.sounds.is_empty() && w.synced.is_empty());
    assert!(w.stat_awards.is_empty());
    assert_eq!(w.blocks[&front], state(141));
    assert_eq!(w.blocks[&rear], state(147));
    clear();
}

#[test]
fn creative_cake_cycles_ground_and_vessel_power_without_spending_fuel_or_skipping_save_errors() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    clear();
    let mut w = World::default();
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    w.online.push(player);
    w.feet = Some([10.5, 65.5 - 1.62, 8.5]);
    let engine = [10, 65, 10];
    let level = w.level(DIM).unwrap();
    w.blocks.insert(engine, state(129));
    let mut initial = Compound::from([("Custom".into(), Tag::Int(11))]);
    let coal = ItemStack::of(api::__private::parts_installation::item_key(13));
    sublevel::write_single(&w, &mut initial, Some(&coal)).unwrap();
    w.contents.insert(engine, initial.clone());
    load(&w);
    let apply = |w: &mut World| portable_engine::cycle_world(w, player, level, engine);
    assert!(apply(&mut w).is_err());
    let cake = ItemStack::of(api::__private::parts_installation::item_key(17));
    w.held = Some(cake.clone());
    w.deny_build = true;
    assert!(apply(&mut w).is_err());
    assert_eq!(w.contents[&engine], initial);
    w.deny_build = false;
    for rpm in [32, 64, 0, 32] {
        apply(&mut w).unwrap();
        let data = &w.contents[&engine];
        assert_eq!(portable_engine::rpm(data), rpm);
        assert_eq!(sublevel::number(data, "GeneratedSpeed"), Some(rpm.min(32)));
        assert_eq!(sublevel::read_single(&w, data).unwrap(), Some(coal.clone()));
    }
    assert_eq!(w.synced, [engine; 4]);
    let (id, _) = assemble_at(&mut w, DIM, engine, None).unwrap();
    let click = |w: &mut World| {
        assert!(try_interact_vessel(
            w,
            7,
            None,
            portable_engine::CREATIVE_CAKE
        ))
    };
    let rpm = || {
        lock().vessels[&id].body.blocks[0]
            .machine
            .as_ref()
            .unwrap()
            .generated
    };
    assert_eq!(rpm(), 32.);
    w.refuse_save = true;
    click(&mut w);
    assert_eq!(rpm(), 32.);
    w.refuse_save = false;
    w.clip = Some([10, 65, 9]);
    click(&mut w);
    assert_eq!(rpm(), 32.);
    w.clip = None;
    click(&mut w);
    assert_eq!(rpm(), 64.);
    let generated = |w: &World| {
        w.sent
            .iter()
            .rev()
            .find_map(|(_, bytes)| match ServerMsg::decode(&bytes.0) {
                Some(ServerMsg::EngineSpeeds { vessel_id, speeds }) if vessel_id == id => {
                    Some(speeds)
                }
                _ => None,
            })
    };
    assert_eq!(generated(&w), Some(vec![(0, 64)]));
    clear();
    load(&w);
    w.sent.clear();
    player_logged_in(&mut w, 7);
    assert_eq!(generated(&w), Some(vec![(0, 64)]));
    assert_eq!(rpm(), 64.);
    click(&mut w);
    assert_eq!(rpm(), 0.);
    assert_eq!(generated(&w), Some(vec![(0, 0)]));
    disassemble_vessel(&mut w, id, None).unwrap();
    let data = &w.contents[&engine];
    assert_eq!(sublevel::number(data, "Custom"), Some(11));
    assert_eq!(sublevel::read_single(&w, data).unwrap(), Some(coal));
    assert_eq!(w.held, Some(cake));
    clear();
}

#[test]
fn engine_placement_uses_the_banked_shaft_and_returns_the_item_on_save_failure() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    clear();
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut w = World {
        online: vec![player],
        held: Some(ItemStack::of(api::__private::parts_installation::item_key(
            18,
        ))),
        ..Default::default()
    };
    let root = [10, 65, 10];
    w.blocks.insert(root, state(119));
    w.contents.insert(root, Compound::new());
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, root, None).unwrap();
    lock().vessels.get_mut(&id).unwrap().body.orientation =
        aeronautics_physics::quat_from_euler(0.3, 1.2, -0.5);
    let (hit, eye, look) = super::auger_tests::aim(id, [-3., 0.5, 0.5], [1., 0., 0.]);
    let place = |w: &mut World| {
        auger::onboard(
            w,
            player,
            DIM,
            &hit,
            "simulated:black_portable_engine",
            eye,
            look,
        )
    };
    w.refuse_save = true;
    assert!(place(&mut w).is_err());
    assert!(w.held.is_some());
    assert_eq!(lock().vessels[&id].cargo.len(), 1);
    w.refuse_save = false;
    place(&mut w).unwrap();
    assert!(w.held.is_none());
    clear();
    load(&w);
    {
        let s = lock();
        let v = &s.vessels[&id];
        assert_eq!(v.body.blocks[1].local, [-1, 0, 0]);
        assert_eq!(v.cargo[1].state, STATES[129]);
        assert_eq!(v.body.blocks[1].machine.as_ref().unwrap().generated, 0.);
    }
    clear();
}

#[test]
fn onboard_cake_shrinks_survives_reload_and_disappears_before_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    clear();
    let mut w = World::default();
    let rear = [9, 65, 10];
    let engine = [10, 65, 10];
    let prop = [11, 65, 10];
    w.blocks
        .extend([(rear, state(146)), (engine, state(129)), (prop, state(13))]);
    w.contents.insert(engine, Compound::new());
    load(&w);
    lock().glued_boxes.insert(DIM.into(), vec![[rear, prop]]);
    let (id, _) = assemble_at(&mut w, DIM, engine, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    let origin = v.body.local_to_world([0.; 3]);
    w.clock = Some(59);
    assert_eq!(step(&mut w, &mut v), 0.);
    assert!(w.sounds.is_empty());
    w.clock = Some(60);
    assert_eq!(step(&mut w, &mut v), 0.);
    let cake = v
        .body
        .blocks
        .iter()
        .position(|b| b.local == [-1, 0, 0])
        .unwrap();
    assert_eq!(v.cargo[cake].state, STATES[147]);
    assert_eq!(v.body.blocks[cake].shape.as_ref().unwrap()[0][0], 13. / 16.);
    lock().vessels.insert(id, v);
    save(&w);
    clear();
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    let entity = api::EntityRef::new(api::WorldEpoch::new(1), 7);
    w.online.push(api::__private::game::player_ref(entity, 7));
    let previous = v.body.position;
    v.body.position = [140., 97., -60.];
    let center = v.body.local_to_world([0.5; 3]);
    w.bodies.push((
        w.level(DIM).unwrap(),
        entity,
        [center, v_add(center, [0.6, 1.8, 0.6])],
    ));
    for tick in 61..=120 {
        w.clock = Some(tick);
        assert_eq!(step(&mut w, &mut v), 32.);
    }
    assert_eq!(
        w.stat_awards,
        [(
            7,
            api::StatType::Custom,
            "tachyon_aeronautics:portable_engines_fed".into(),
            1
        )]
    );
    v.body.position = previous;
    assert_eq!(v.body.blocks.len(), 2);
    assert_eq!(v.cargo.len(), 2);
    assert!(v_len(v_sub(origin, v.body.local_to_world([0.; 3]))) < 1e-8);
    assert_eq!(
        w.sounds
            .iter()
            .filter(|s| s.as_str() == "minecraft:entity.generic.eat")
            .count(),
        2
    );
    lock().vessels.insert(id, v);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&rear], state(0));
    assert_eq!(w.blocks[&engine], state(130));
    assert_eq!(
        sublevel::number(&w.contents[&engine], "BurnTime"),
        Some(140)
    );
    clear();
}

#[test]
fn only_successful_ignition_emits_a_roar_and_two_rear_flames_even_on_a_banked_vessel() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = crate::fx::FLAME.set(api::__private::parts_installation::particle_key(1));
    let mut w = World::default();
    clear();
    let p = [10, 65, 10];
    w.blocks.insert(p, state(129));
    let mut data = Compound::from([("BurnTime".into(), Tag::Int(5))]);
    w.refuse_block = Some(p);
    assert!(!portable_engine::tick_world(
        &mut w, p, &mut data, &mut None
    ));
    assert!(w.sounds.is_empty() && w.particles.is_empty());
    w.refuse_block = None;
    for _ in 0..6 {
        portable_engine::tick_world(&mut w, p, &mut data, &mut None);
    }
    assert_eq!(w.sounds, ["simulated:block.portable_engine.activate"]);
    let (at, src, volume, pitch) = w.sound_params[0];
    assert_eq!((at, src), ([10.5, 65.5, 10.5], SoundSource::Blocks));
    assert!((0.125..0.25).contains(&volume) && (0.5..=0.75).contains(&pitch));
    assert_eq!(w.particles.len(), 2);
    for &(at, velocity, speed, count) in &w.particles {
        assert!((at[0] - 9.97).abs() < 1e-8 && velocity[0] < 0.);
        assert_eq!((speed, count), (1., 0));
    }
    w.contents
        .insert(p, Compound::from([("BurnTime".into(), Tag::Int(20))]));
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, p, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    v.body.orientation = aeronautics_physics::quat_from_euler(0.3, 1.2, -0.5);
    for _ in 0..2 {
        sublevel::Batch::capture(&v)
            .tick(&mut w, &mut v.body)
            .unwrap()
            .apply(&mut v);
    }
    assert_eq!(w.sounds.len(), 2);
    let center = v.body.local_to_world([0.5; 3]);
    assert_eq!(w.sound_params[1].0, center);
    assert_eq!(w.particles.len(), 4);
    let axis = v_sub(v.body.local_to_world([1.5, 0.5, 0.5]), center);
    for &(at, velocity, _, _) in &w.particles[2..] {
        assert!((aeronautics_physics::math::v_dot(v_sub(at, center), axis) + 0.53).abs() < 1e-8);
        assert!(aeronautics_physics::math::v_dot(velocity, axis) < 0.);
    }
    clear();
}
