use super::*;

const HEAD: Pos = [10, 65, 10];
const MOTOR: Pos = [9, 65, 10];
const CHEST: Pos = [10, 66, 10];
const TARGET: Pos = [10, 65, 12];

fn assemble(chest: bool, extra: bool, rpm: i32) -> (World, u64) {
    assemble_face(chest, if extra { &[[11, 65, 11]] } else { &[] }, rpm)
}

fn assemble_face(chest: bool, extra: &[Pos], rpm: i32) -> (World, u64) {
    let mut w = World::default();
    w.blocks.extend([
        (HEAD, state(73)),
        (MOTOR, state(9)),
        ([10, 65, 11], state(74)),
    ]);
    let mut data = Compound::new();
    data.insert("ScrollValue".into(), Tag::Int(rpm));
    w.contents.insert(MOTOR, data);
    if chest {
        w.blocks.insert(CHEST, state(3));
        let mut data = Compound::new();
        data.insert("CustomName".into(), Tag::String("Storage".into()));
        w.contents.insert(CHEST, data);
    }
    w.blocks.extend(extra.iter().map(|&p| (p, state(74))));
    load(&w);
    lock()
        .glued_boxes
        .insert(DIM.into(), vec![[[9, 64, 10], [11, 66, 11]]]);
    let (id, _) = assemble_at(&mut w, DIM, HEAD, None).unwrap();
    solve(id);
    (w, id)
}

fn solve(id: u64) {
    let mut s = lock();
    let v = s.vessels.get_mut(&id).unwrap();
    v.body.onboard = aeronautics_physics::onboard::evaluate_onboard(&v.body.blocks, 65., 0.);
}

fn step(w: &mut World, id: u64, ticks: usize) {
    let level = w.level(DIM).unwrap();
    for _ in 0..ticks {
        borehead::tick(w, level, id, &(-64..320), &[state(0)]);
    }
}

fn chest(v: &mut ActiveVessel) -> &mut CargoBlock {
    let i = v
        .body
        .blocks
        .iter()
        .position(|b| b.id == "minecraft:chest")
        .unwrap();
    &mut v.cargo[i]
}

fn reading(v: &ActiveVessel) -> crate::net::DriveReading {
    let index = v
        .body
        .blocks
        .iter()
        .position(|b| b.id == borehead::BEARING)
        .unwrap();
    let ServerMsg::Drives { readings, .. } = sublevel::instruments(&v.body) else {
        panic!("drives")
    };
    let i = readings
        .binary_search_by_key(&(index as u16), |d| d.index)
        .unwrap();
    readings[i]
}

#[test]
fn cutter_phase_and_speed_follow_the_saved_drive_instead_of_the_shaft() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, id) = assemble(true, true, -256);
    assert_eq!(reading(&lock().vessels[&id]).rpm, 0.);
    step(&mut w, id, 1);
    let first = reading(&lock().vessels[&id]);
    assert!((first.rpm + 256. / (4. * 50.)).abs() < 1e-5);
    let phase = (first.rpm * std::f32::consts::TAU / 1200.).rem_euclid(std::f32::consts::TAU);
    assert!((first.angle - phase).abs() < 1e-6);
    assert!(!first.stalled);
    save(&w);
    clear();
    load(&w);
    let restored = reading(&lock().vessels[&id]);
    assert_eq!((restored.rpm, restored.angle), (first.rpm, first.angle));
    solve(id);
    step(&mut w, id, 1);
    let second = reading(&lock().vessels[&id]);
    assert!(second.rpm < first.rpm && second.angle < first.angle);
}

#[test]
fn legacy_drive_survives_reindex_but_detached_cutters_lose_their_progress() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (_, id) = assemble(true, false, 256);
    let mut s = lock();
    let v = s.vessels.get_mut(&id).unwrap();
    let head = v
        .body
        .blocks
        .iter()
        .position(|b| b.id == borehead::BEARING)
        .unwrap();
    let wheel = v
        .body
        .blocks
        .iter()
        .position(|b| b.id == "offroad:rockcutting_wheel")
        .unwrap();
    let legacy = serde_json::json!({"speed": 3.0, "angle": 1.5, "recovery": 4});
    v.boreheads
        .insert(head, serde_json::from_value(legacy.clone()).unwrap());
    v.boreheads
        .insert(99, serde_json::from_value(legacy).unwrap());
    borehead::restore(v);
    assert_eq!(v.boreheads.len(), 1);
    let original = v.body.cutter_drive([0; 3]).unwrap();
    assert!((original.0 - 10.).abs() < 1e-5 && original.1 == 1.5 && original.2);
    v.body.blocks.swap(head, wheel);
    v.cargo.swap(head, wheel);
    borehead::restore(v);
    assert!(v.boreheads.contains_key(&wheel));
    assert_eq!(v.body.cutter_drive([0; 3]), Some(original));
    assert_eq!(reading(v).index, wheel as u16);
    v.body.blocks.remove(head);
    v.cargo.remove(head);
    borehead::restore(v);
    assert!(v.boreheads.is_empty());
    assert_eq!(v.body.cutter_drive([0; 3]), None);
    assert!(v.hull.is_none());
}

#[test]
fn powered_pair_mines_shared_target_once_and_reopens_with_its_loot() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, id) = assemble(true, true, 256);
    // Each cutter adds 8 SU per RPM to the same perpendicular shaft.
    let expected_load = 2. * 8. * 256.;
    {
        let s = lock();
        let net = &s.vessels[&id].body.onboard.solution;
        assert_eq!(net.speeds[&[0; 3]], 256.);
        assert_eq!(net.networks[net.network_of[&[0; 3]]].stress, expected_load);
    }
    w.blocks.insert(TARGET, state(1));
    step(&mut w, id, 10);
    assert_eq!(w.blocks.get(&TARGET), Some(&state(1)));
    step(&mut w, id, 60);
    assert!(!w.blocks.contains_key(&TARGET));
    assert!(w.drops.is_empty());
    assert_eq!(chest(lock().vessels.get_mut(&id).unwrap()).revision, 1);
    clear();
    load(&w);
    solve(id);
    let mut s = lock();
    let v = s.vessels.get_mut(&id).unwrap();
    assert_eq!(
        chest(v).read_items(),
        vec![(0, "minecraft:cobblestone".into(), 2)]
    );
    assert_eq!(
        chest(v).data().unwrap().unwrap().get(&"CustomName".into()),
        Some(&Tag::String("Storage".into()))
    );
    assert_eq!(v.body.onboard.solution.networks[0].stress, expected_load);
}

#[test]
fn off_center_wheel_sweeps_both_directions_and_keeps_progress_for_the_timeout() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for rpm in [-256, 256] {
        let (mut w, id) = assemble(true, true, rpm);
        let y = if rpm > 0 { 67 } else { 63 };
        let target = [9, y, 12];
        w.blocks.insert(target, state(1));
        // The wheel needs several passes. Even a centred cutter would need
        // 45 ticks of uninterrupted contact while the bearing spins up.
        step(&mut w, id, 90);
        assert!(w.blocks.contains_key(&target));
        step(&mut w, id, 40);
        assert!(
            !w.blocks.contains_key(&target),
            "off-centre cutter at {rpm} RPM lost progress as it rotated out of the target area"
        );
        assert_eq!(
            chest(lock().vessels.get_mut(&id).unwrap()).read_items(),
            vec![(0, "minecraft:cobblestone".into(), 2)]
        );
    }
}

#[test]
fn returning_after_twenty_missed_ticks_resumes_only_the_same_block() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for (gap, block, resumes) in [(20, 1, true), (21, 1, false), (1, 2, false)] {
        let (mut w, id) = assemble(true, false, 256);
        w.blocks.insert(TARGET, state(1));
        step(&mut w, id, 44);
        assert!(w.blocks.contains_key(&TARGET));
        lock().vessels.get_mut(&id).unwrap().body.position[0] += 5.;
        w.blocks.insert(TARGET, state(block));
        step(&mut w, id, gap);
        assert!(w.blocks.contains_key(&TARGET));
        lock().vessels.get_mut(&id).unwrap().body.position[0] -= 5.;
        step(&mut w, id, 1);
        assert_eq!(
            !w.blocks.contains_key(&TARGET),
            resumes,
            "gap {gap}, state {block}"
        );
    }
}

#[test]
fn wide_face_slows_down_only_when_it_contacts_many_breakable_blocks() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let face: Vec<_> = (9..=11)
        .flat_map(|x| (64..=66).map(move |y| [x, y, 11]))
        .collect();
    for dense in [false, true] {
        let (mut w, id) = assemble_face(true, &face, 256);
        for x in 7..=13 {
            for y in 62..=68 {
                for z in 11..=13 {
                    w.blocks
                        .insert([x, y, z], state(if dense { 1 } else { 75 }));
                }
            }
        }
        w.blocks.insert(TARGET, state(1));
        step(&mut w, id, 45);
        assert_eq!(w.blocks.contains_key(&TARGET), dense, "dense = {dense}");
    }
}

#[test]
fn no_drive_or_no_storage_leaves_the_rock_in_place() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for (storage, rpm) in [(false, 256), (true, 0)] {
        let (mut w, id) = assemble(storage, false, rpm);
        w.blocks.insert(TARGET, state(76));
        step(&mut w, id, 60);
        assert_eq!(w.blocks.get(&TARGET), Some(&state(76)));
        let drive = lock().vessels[&id].body.cutter_drive([0; 3]);
        assert_eq!(drive, storage.then_some((0., 0., false)));
    }
}

#[test]
fn rotated_head_excludes_unloaded_cells_liquids_bedrock_and_block_entities() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, id) = assemble(true, false, -256);
    {
        let mut s = lock();
        let body = &mut s.vessels.get_mut(&id).unwrap().body;
        body.orientation =
            aeronautics_physics::math::quat_from_euler(std::f64::consts::FRAC_PI_2, 0., 0.);
        let pt = body.local_to_world([0.5, 0.5, 2.5]);
        body.position = v_add(body.position, v_sub([511.5, 65.5, 10.5], pt));
    }
    let protected = [
        ([512, 65, 10], 1),
        ([511, 66, 10], 16),
        ([511, 64, 10], 75),
        ([511, 65, 11], 3),
        ([509, 65, 10], 1),
    ];
    for (pos, i) in protected {
        w.blocks.insert(pos, state(i));
    }
    w.blocks.insert([511, 65, 10], state(1));
    step(&mut w, id, 60);
    assert!(!w.blocks.contains_key(&[511, 65, 10]));
    for (pos, i) in protected {
        assert_eq!(w.blocks.get(&pos), Some(&state(i)));
    }
}

#[test]
fn refused_save_restores_the_chest_and_releases_all_collected_items() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, id) = assemble(true, false, 256);
    w.refuse_save = true;
    w.blocks.insert(TARGET, state(1));
    step(&mut w, id, 70);
    assert!(!w.blocks.contains_key(&TARGET));
    assert_eq!(w.drops.len(), 1);
    assert_eq!((w.drops[0].0, w.drops[0].1.count()), (TARGET, 2));
    let mut s = lock();
    let c = chest(s.vessels.get_mut(&id).unwrap());
    assert!(c.read_items().is_empty());
    assert_eq!(c.revision, 0);
}

#[test]
fn full_chest_stalls_then_merges_only_what_fits_and_drops_the_remainder() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, id) = assemble(true, false, 256);
    let fill = |count| {
        let mut s = lock();
        let c = chest(s.vessels.get_mut(&id).unwrap());
        let slots = (0..27)
            .map(|i| {
                let mut tag = Compound::new();
                tag.insert("Slot".into(), Tag::Byte(i as i8));
                tag.insert("count".into(), Tag::Int(if i == 5 { count } else { 64 }));
                tag.insert("id".into(), Tag::String("minecraft:cobblestone".into()));
                (i, tag)
            })
            .collect();
        c.store_slots(Compound::new(), slots).unwrap();
    };
    fill(64);
    w.blocks.insert(TARGET, state(76));
    step(&mut w, id, 60);
    let stalled = reading(&lock().vessels[&id]);
    assert!(stalled.stalled && stalled.rpm > 0. && stalled.rpm <= 16.);
    fill(63);
    step(&mut w, id, 9);
    assert!(reading(&lock().vessels[&id]).stalled);
    step(&mut w, id, 1);
    let recovered = reading(&lock().vessels[&id]);
    assert!(!recovered.stalled && recovered.rpm > stalled.rpm);
    assert!(w.blocks.contains_key(&TARGET));
    step(&mut w, id, 10);
    assert!(!w.blocks.contains_key(&TARGET));
    assert_eq!(w.drops.len(), 1);
    assert_eq!(w.drops[0].1.count(), 1);
    assert_eq!(
        chest(lock().vessels.get_mut(&id).unwrap()).read_items()[5].2,
        64
    );
}
