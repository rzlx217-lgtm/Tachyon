use super::*;

const POS: Pos = [10, 65, 10];
const BASE: Pos = [10, 64, 10];

#[test]
fn vent_lamp_tracks_raw_power_but_only_a_tank_opens_the_valve() {
    let mut w = World {
        blocks: [(POS, state(160))].into(),
        signal: 7,
        refuse_block: Some(POS),
        ..Default::default()
    };
    let mut data = steam_vent::initial();
    data.insert("ScrollValue".into(), Tag::Int(85));
    assert_eq!(steam_vent::tick_world(&mut w, POS, &mut data), None);
    assert!(w.synced.is_empty() && w.sounds.is_empty());
    assert_eq!(sublevel::number(&data, "RawSignalStrength"), Some(0));
    w.refuse_block = None;
    assert_eq!(steam_vent::tick_world(&mut w, POS, &mut data), Some(true));
    assert_eq!(w.blocks[&POS], state(161));
    assert_eq!(sublevel::number(&data, "RawSignalStrength"), Some(7));
    assert_eq!(sublevel::number(&data, "SignalStrength"), Some(0));
    assert!(w.sounds.is_empty());
    w.blocks.insert(BASE, state(164));
    w.contents.insert(BASE, Compound::new());
    for (input, changed) in [(7, true), (7, false), (11, true), (17, true)] {
        w.signal = input;
        assert_eq!(
            steam_vent::tick_world(&mut w, POS, &mut data),
            Some(changed)
        );
        assert_eq!(
            sublevel::number(&data, "SignalStrength"),
            Some(input.min(15))
        );
    }
    w.blocks.remove(&BASE);
    assert_eq!(steam_vent::tick_world(&mut w, POS, &mut data), Some(true));
    assert_eq!(sublevel::number(&data, "SignalStrength"), Some(0));
    assert_eq!(sublevel::number(&data, "ScrollValue"), Some(85));
    assert_eq!(
        w.sounds,
        [
            "aeronautics:block.steam_vent.open",
            "aeronautics:block.steam_vent.close"
        ]
    );
    for ((at, source, volume, pitch), (gain, range)) in w
        .sound_params
        .iter()
        .zip([(0.25, 0.9..=1.1), (0.5, 0.5..=0.7)])
    {
        assert_eq!(
            (*at, *source, *volume),
            ([10.5, 65.5, 10.5], SoundSource::Blocks, gain)
        );
        assert!(range.contains(pitch));
    }
}

#[test]
fn connected_patches_share_the_strongest_input_without_crossing_tanks_or_diagonals() {
    let mut w = World::default();
    let east = [11, 65, 10];
    let diagonal = [11, 65, 11];
    let south = [10, 65, 11];
    for p in [POS, east, diagonal, south] {
        w.blocks.insert(p, state(160));
        let tank = [p[0], 64, p[2]];
        w.blocks.insert(tank, state(164));
        w.contents.insert(
            tank,
            Compound::from([("Controller".into(), Tag::IntArray(BASE.to_vec()))]),
        );
    }
    w.contents
        .insert(BASE, Compound::from([("Size".into(), Tag::Int(2))]));
    w.local_signals
        .extend([(diagonal, 13), (east, 3), (south, 5)]);
    let mut data = steam_vent::initial();
    for (expected, changed) in [(13, true), (13, false), (0, true)] {
        assert_eq!(
            steam_vent::tick_world(&mut w, POS, &mut data),
            Some(changed)
        );
        assert_eq!(sublevel::number(&data, "SignalStrength"), Some(expected));
        assert_eq!(sublevel::number(&data, "RawSignalStrength"), Some(0));
        assert_eq!(w.blocks[&POS], state(160));
        if changed {
            w.blocks.remove(&east);
        } else {
            w.contents.insert([10, 64, 11], Compound::new());
        }
    }
    assert_eq!(w.sounds.len(), 2);
}

#[test]
fn steam_valve_data_survives_assembly_reload_and_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let saved = Compound::from([
        ("RawSignalStrength".into(), Tag::Int(4)),
        ("SignalStrength".into(), Tag::Int(11)),
        ("ScrollValue".into(), Tag::Int(77)),
    ]);
    w.blocks.insert(POS, state(162));
    w.contents.insert(POS, saved.clone());
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    save(&w);
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(162));
    assert_eq!(w.contents[&POS], saved);
    assert_eq!(steam_vent::signal(&w, w.level(DIM).unwrap(), POS), Some(11));
    clear();
}

#[test]
fn tank_controller_and_boiler_move_to_the_new_corner_only_after_commit() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let water = Tag::Compound(Compound::from([
        ("id".into(), Tag::String("minecraft:water".into())),
        ("amount".into(), Tag::Int(21000)),
    ]));
    let boiler = Tag::Compound(Compound::from([("Supply".into(), Tag::Int(18))]));
    for (i, p) in [BASE, [11, 64, 10], [10, 64, 11], [11, 64, 11]]
        .into_iter()
        .enumerate()
    {
        w.blocks.insert(p, state(164));
        let mut data = Compound::from([
            ("Size".into(), Tag::Int(2)),
            ("Height".into(), Tag::Int(1)),
            ("Serial".into(), Tag::Int(i as i32)),
        ]);
        if p == BASE {
            data.insert("TankContent".into(), water.clone());
            data.insert("Boiler".into(), boiler.clone());
        } else {
            data.insert("Controller".into(), Tag::IntArray(BASE.to_vec()));
        }
        w.contents.insert(p, data);
    }
    load(&w);
    lock()
        .glued_boxes
        .insert(DIM.into(), vec![[BASE, [11, 64, 11]]]);
    let original = w.contents.clone();
    w.refuse_save = true;
    assert!(assemble_at(&mut w, DIM, BASE, None).is_err());
    assert_eq!(w.contents, original);
    w.refuse_save = false;
    let (id, count) = assemble_at(&mut w, DIM, BASE, None).unwrap();
    assert_eq!(count, 4);
    {
        let mut s = lock();
        let v = s.vessels.get_mut(&id).unwrap();
        let body = &mut v.body;
        body.orientation =
            aeronautics_physics::quat_from_euler(-std::f64::consts::FRAC_PI_2, 0., 0.);
        let old = body.local_to_world([0.5; 3]);
        for (i, target) in [20.5, 75.5, 20.5].into_iter().enumerate() {
            body.position[i] += target - old[i];
        }
    }
    save(&w);
    clear();
    load(&w);
    w.refuse_save = true;
    assert!(disassemble_vessel(&mut w, id, None).is_err());
    assert!(w.contents.is_empty());
    w.refuse_save = false;
    disassemble_vessel(&mut w, id, None).unwrap();
    let corner = [19, 75, 20];
    for (i, p) in [[20, 75, 20], [20, 75, 21], corner, [19, 75, 21]]
        .into_iter()
        .enumerate()
    {
        let part = &w.contents[&p];
        assert_eq!(sublevel::number(part, "Serial"), Some(i as i32));
        assert_eq!(tanks::controller(part, p), Some(corner));
        assert_eq!(part.get(&"Boiler".into()), (p == corner).then_some(&boiler));
        assert_eq!(
            part.get(&"TankContent".into()),
            (p == corner).then_some(&water)
        );
    }
    clear();
}

#[test]
fn old_tank_addresses_require_complete_matching_members_and_never_link_back_to_land() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let member = Compound::from([
        ("Size".into(), Tag::Int(1)),
        ("Height".into(), Tag::Int(2)),
        ("Controller".into(), Tag::IntArray(BASE.to_vec())),
    ]);
    w.blocks.extend([(BASE, state(164)), (POS, state(164))]);
    w.contents
        .insert(BASE, Compound::from([("Height".into(), Tag::Int(2))]));
    w.contents.insert(POS, member.clone());
    load(&w);
    lock().glued_boxes.insert(DIM.into(), vec![[BASE, POS]]);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    {
        let mut s = lock();
        let v = s.vessels.get_mut(&id).unwrap();
        v.local_tanks = false;
        let i = v
            .body
            .blocks
            .iter()
            .position(|c| c.local == [0; 3])
            .unwrap();
        v.cargo[i].replace_data(&member).unwrap();
        v.body.position[0] += 5.;
    }
    save(&w);
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    let top = [15, 65, 10];
    assert_eq!(
        tanks::controller(&w.contents[&top], top),
        Some([15, 64, 10])
    );
    lock().glued_boxes.clear();
    let (id, count) = assemble_at(&mut w, DIM, top, None).unwrap();
    assert_eq!(count, 1);
    lock().vessels.get_mut(&id).unwrap().body.position[0] += 4.;
    disassemble_vessel(&mut w, id, None).unwrap();
    let single = &w.contents[&[19, 65, 10]];
    assert!(!single.contains_key(&"Controller".into()));
    assert_eq!(sublevel::number(single, "Height"), Some(1));
    assert_eq!(sublevel::number(single, "Uninitialized"), Some(1));
    clear();
}

fn tick_vents(w: &mut World, v: &mut ActiveVessel) -> bool {
    let batch = sublevel::Batch::capture(v);
    aeronautics_physics::rapier_world::prepare_onboard(&mut v.body, None);
    batch.sample_steam(&mut v.body);
    batch.tick(w, &mut v.body).unwrap().apply(v)
}

#[test]
fn onboard_valves_share_analog_input_across_reload_but_only_the_local_lamp_lights() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let east = [11, 65, 10];
    let lever = [9, 65, 10];
    for p in [BASE, [11, 64, 10], [10, 64, 11], [11, 64, 11]] {
        w.blocks.insert(p, state(164));
        let mut data =
            Compound::from([("Size".into(), Tag::Int(2)), ("Height".into(), Tag::Int(1))]);
        if p != BASE {
            data.insert("Controller".into(), Tag::IntArray(BASE.to_vec()));
        }
        w.contents.insert(p, data);
    }
    for p in [POS, east] {
        w.blocks.insert(p, state(160));
        w.contents
            .insert(p, Compound::from([("ScrollValue".into(), Tag::Int(77))]));
    }
    w.blocks.insert(lever, state(167));
    w.contents
        .insert(lever, Compound::from([("State".into(), Tag::Int(6))]));
    load(&w);
    lock()
        .glued_boxes
        .insert(DIM.into(), vec![[[9, 64, 10], [11, 65, 11]]]);
    let (id, count) = assemble_at(&mut w, DIM, POS, None).unwrap();
    assert_eq!(count, 7);
    let mut v = lock().vessels.remove(&id).unwrap();
    v.body.position[0] += 4.;
    assert!(tick_vents(&mut w, &mut v));
    assert_eq!(
        v.body.onboard.steam_signals,
        [([0; 3], 6), ([1, 0, 0], 6)].into()
    );
    assert_eq!(w.sounds, ["aeronautics:block.steam_vent.open"; 2]);
    for x in [14.5, 15.5] {
        assert!(w.sound_params.iter().any(|s| s.0 == [x, 65.5, 10.5]));
    }
    for (i, cell) in v
        .body
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, c)| c.id == steam_vent::BLOCK)
    {
        let local = cell.local == [0; 3];
        assert_eq!(cell.powered, local);
        let data = v.cargo[i].data().unwrap().unwrap();
        assert_eq!(
            sublevel::number(&data, "RawSignalStrength"),
            Some(if local { 6 } else { 0 })
        );
        assert_eq!(sublevel::number(&data, "SignalStrength"), Some(6));
    }
    lock().vessels.insert(id, v);
    save(&w);
    clear();
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    assert!(!tick_vents(&mut w, &mut v));
    let source = v
        .body
        .blocks
        .iter()
        .position(|c| c.id == "create:analog_lever")
        .unwrap();
    for power in [11, 0] {
        v.cargo[source]
            .replace_data(&Compound::from([("State".into(), Tag::Int(power))]))
            .unwrap();
        sublevel::project(&mut v.body.blocks[source], &v.cargo[source]).unwrap();
        assert_eq!(tick_vents(&mut w, &mut v), power == 0);
        assert_eq!(v.body.onboard.steam_signals[&[1, 0, 0]], power as u8);
    }
    assert_eq!(&w.sounds[2..], ["aeronautics:block.steam_vent.close"; 2]);
    lock().vessels.insert(id, v);
    disassemble_vessel(&mut w, id, None).unwrap();
    for p in [[14, 65, 10], [15, 65, 10]] {
        assert_eq!(w.blocks[&p], state(160));
        assert_eq!(sublevel::number(&w.contents[&p], "SignalStrength"), Some(0));
        assert_eq!(sublevel::number(&w.contents[&p], "ScrollValue"), Some(77));
    }
    clear();
}

#[test]
fn powered_vent_without_a_tank_closes_even_with_no_local_signal_sources() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.insert(POS, state(161));
    w.contents.insert(
        POS,
        Compound::from([("SignalStrength".into(), Tag::Int(12))]),
    );
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    assert!(tick_vents(&mut w, &mut v));
    assert!(!v.body.blocks[0].powered);
    assert_eq!(v.body.onboard.steam_signals[&[0; 3]], 0);
    assert_eq!(w.sounds, ["aeronautics:block.steam_vent.close"]);
    clear();
}
