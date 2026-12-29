use super::*;
const BASE: Pos = [10, 65, 10];
const TIP: Pos = [11, 65, 10];
const OTHER: Pos = [13, 65, 10];
const FAR_TIP: Pos = [12, 65, 10];
fn place(w: &mut World, pos: Pos, index: u32) {
    w.level_set_block(
        w.level(DIM).unwrap(),
        pos,
        state(index),
        BlockUpdateFlags::CLIENTS,
    )
    .unwrap();
}
fn tick(w: &mut World) {
    let level = w.level(DIM).unwrap();
    level_tick(w, level);
}
fn advance(w: &mut World, ticks: usize) {
    for _ in 0..ticks {
        tick(w);
    }
}
fn setup() -> World {
    let mut w = World {
        signal: 15,
        ..Default::default()
    };
    load(&w);
    place(&mut w, BASE, 64);
    place(&mut w, OTHER, 67);
    w
}
fn reading(w: &World) -> i32 {
    let mut event = api::AnalogOutputEvent {
        dimension: api::LevelDimension::Overworld,
        pos: api::BlockPos::new(10, 65, 10),
        state: w.blocks[&BASE],
        face: api::Direction::East,
        output: -1,
    };
    api::BlockPart::analog_output(&dock::Connector, w, &mut event);
    event.output
}
#[test]
fn a_ground_piston_pushes_a_parked_ship_before_installing_a_head() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    load(&w);
    place(&mut w, TIP, 1);
    let (id, _) = assemble(&mut w, DIM, TIP, None, None).unwrap();
    for x in 9..=14 {
        for z in 8..=12 {
            place(&mut w, [x, 64, z], 1);
        }
    }
    place(&mut w, BASE, 64);
    advance(&mut w, 20);
    let position = || lock().vessels[&id].body.position;
    let parked = position();
    assert!(v_len(v_sub(parked, [11., 65., 10.])) < 0.02);
    assert!(lock().vessels[&id].body.grounded);
    w.signal = 15;
    advance(&mut w, 5);
    assert!((position()[0] - 11.5).abs() < 0.1);
    advance(&mut w, 3);
    let pushed = position();
    assert!(v_len(v_sub(pushed, [11.896, 65., 10.])) < 0.1, "{pushed:?}");
    assert_eq!(w.blocks.get(&TIP).copied().unwrap_or(state(0)), state(0));
    assert_eq!(reading(&w), 0);
    w.signal = 0;
    advance(&mut w, 8);
    assert!(v_len(v_sub(position(), pushed)) < 0.02);
    assert_eq!(w.blocks[&BASE], state(64));
    clear();
}

#[test]
fn ground_stroke_reverses_resumes_after_reload_and_only_pairs_after_full_extension() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 6);
    assert_eq!(w.blocks[&BASE], state(65));
    assert!(!w.blocks.contains_key(&TIP));
    w.signal = 0;
    advance(&mut w, 2);
    assert_eq!(w.blocks[&BASE], state(64));
    save(&w);
    load(&w);
    w.signal = 15;
    advance(&mut w, 5);
    assert_eq!(w.blocks[&BASE], state(65));
    assert_eq!(reading(&w), 0);
    tick(&mut w);
    assert_eq!(w.blocks[&BASE], state(66));
    assert!(!w.blocks.contains_key(&TIP));
    assert_eq!(reading(&w), 0);
    tick(&mut w);
    assert_eq!(w.blocks[&TIP], state(70));
    assert_eq!(reading(&w), 15);
    w.signal = 0;
    tick(&mut w);
    assert_eq!(reading(&w), 0);
    assert_eq!(w.blocks[&TIP], state(0));
    assert_eq!(
        w.sounds.iter().filter(|s| s.ends_with(".extend")).count(),
        4
    );
    assert_eq!(
        w.sounds.iter().filter(|s| s.ends_with(".retract")).count(),
        4
    );
    clear();
}

#[test]
fn sounds_follow_verified_extensions_and_only_new_joints() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    const EXTEND: &str = "simulated:block.docking_connector.extend";
    const RETRACT: &str = "simulated:block.docking_connector.retract";
    const DOCK: &str = "simulated:block.docking_connector.dock";
    place(&mut w, TIP, 1);
    tick(&mut w);
    tick(&mut w);
    assert_eq!(w.sounds, [EXTEND]);
    assert_eq!(
        w.sound_params[0],
        ([13.5, 65.5, 10.5], SoundSource::Blocks, 0.75, 1.)
    );
    place(&mut w, TIP, 0);
    advance(&mut w, 11);
    tick(&mut w);
    assert_eq!(w.sounds, [EXTEND, EXTEND, DOCK]);
    let (at, source, volume, pitch) = w.sound_params[2];
    assert_eq!(
        (at, source, volume),
        ([12., 65.5, 10.5], SoundSource::Blocks, 1.)
    );
    assert!((0.9..=1.2).contains(&pitch));
    w.signal = 0;
    tick(&mut w);
    tick(&mut w);
    assert_eq!(w.sounds[3..], [RETRACT, RETRACT]);
    clear();
}

#[test]
fn blocked_extension_retries_locks_and_cleans_only_its_own_tip() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    place(&mut w, TIP, 1);
    tick(&mut w);
    assert_eq!(w.blocks[&TIP], state(1));
    assert_eq!(w.blocks[&BASE], state(65));
    assert_eq!(reading(&w), 0);
    place(&mut w, TIP, 0);
    advance(&mut w, 11);
    assert_eq!(w.blocks[&TIP], state(70));
    assert_eq!(w.blocks[&FAR_TIP], state(71));
    assert_eq!(reading(&w), 15);
    w.comparator_updates.clear();
    tick(&mut w);
    assert!(w.comparator_updates.is_empty());
    place(&mut w, OTHER, 0);
    tick(&mut w);
    assert_eq!(reading(&w), 0);
    assert_eq!(w.comparator_updates, [BASE]);
    assert_eq!(w.blocks[&FAR_TIP], state(0));
    assert_eq!(w.blocks[&TIP], state(70));
    place(&mut w, TIP, 5);
    w.signal = 0;
    tick(&mut w);
    assert_eq!(w.blocks[&TIP], state(5));
    assert_eq!(w.blocks[&BASE], state(64));
    clear();
}
#[test]
fn failed_lift_preserves_ground_progress_and_the_live_comparator_output() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 6);
    w.refuse_save = true;
    assert!(assemble(&mut w, DIM, BASE, None, None).is_err());
    advance(&mut w, 4);
    assert_eq!(w.blocks[&BASE], state(66));
    assert!(!w.blocks.contains_key(&TIP));
    tick(&mut w);
    assert_eq!(reading(&w), 15);
    assert_eq!(
        w.sounds.iter().filter(|s| s.ends_with(".extend")).count(),
        2
    );
    assert!(assemble(&mut w, DIM, BASE, None, None).is_err());
    assert_eq!(reading(&w), 15);
    w.comparator_updates.clear();
    tick(&mut w);
    assert!(w.comparator_updates.is_empty());
    clear();
}

#[test]
fn lift_and_landing_commit_together_with_the_extension_index() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 11);
    w.refuse_save = true;
    assert!(assemble(&mut w, DIM, OTHER, None, None).is_err());
    assert_eq!(w.blocks[&OTHER], state(69));
    assert_eq!(w.blocks[&FAR_TIP], state(71));
    tick(&mut w);
    assert_eq!(reading(&w), 15);
    w.refuse_save = false;
    let (id, n) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    assert_eq!(n, 1);
    assert_eq!(w.blocks[&FAR_TIP], state(0));
    assert_eq!(lock().docks.len(), 2);
    w.refuse_save = true;
    assert!(disassemble_vessel(&mut w, id, None).is_err());
    assert_eq!(w.blocks[&OTHER], state(0));
    assert_eq!(lock().docks.len(), 2);
    w.refuse_save = false;
    disassemble_vessel(&mut w, id, None).unwrap();
    load(&w);
    tick(&mut w);
    assert_eq!(reading(&w), 15);
    assert_eq!(w.blocks[&FAR_TIP], state(71));
    clear();
}
fn java_dock(value: f32, target: f32, feet: f32) -> Compound {
    Compound::from([
        ("Extension".into(), Tag::Float(value.to_bits())),
        ("Target".into(), Tag::Float(target.to_bits())),
        ("IsPowered".into(), Tag::Byte(i8::from(target == 1.0))),
        ("Feet".into(), Tag::Float(feet.to_bits())),
        (
            "Battery".into(),
            Tag::Compound(Compound::from([("Energy".into(), Tag::Int(518))])),
        ),
        ("custom".into(), Tag::Int(37)),
    ])
}

#[test]
fn imported_ground_dock_resumes_once_and_does_not_replay_after_retraction() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.insert(BASE, state(65));
    w.contents.insert(BASE, java_dock(0.70000005, 1., 0.4));
    let holder = w.block_entity(w.level(DIM).unwrap(), BASE).unwrap();
    load(&w);
    dock::loaded(&mut w, holder);
    tick(&mut w);
    assert_eq!(w.contents[&BASE], java_dock(0.6, 0., 0.25));
    assert_eq!(w.sounds, ["simulated:block.docking_connector.retract"]);
    save(&w);
    load(&w);
    // Simulate an older chunk snapshot accompanying the newer native save.
    w.contents.insert(BASE, java_dock(0.8, 1., 0.75));
    dock::loaded(&mut w, holder);
    advance(&mut w, 6);
    assert_eq!(w.contents[&BASE], java_dock(0., 0., 0.));
    assert_eq!(w.sounds.len(), 1);
    dock::loaded(&mut w, holder);
    w.signal = 15;
    tick(&mut w);
    assert_eq!(w.contents[&BASE], java_dock(0.1, 1., 0.));
    assert_eq!(w.sounds.len(), 2);
    clear();
}

#[test]
fn java_lift_reverses_aboard_and_lands_only_the_committed_motion() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    load(&w);
    place(&mut w, BASE, 65);
    w.contents.insert(BASE, java_dock(0.7, 1., 0.4));
    let (id, _) = assemble(&mut w, DIM, BASE, None, None).unwrap();
    // A vessel saved before the native travel field existed has just the chaser.
    lock().vessels.get_mut(&id).unwrap().body.blocks[0].dock = None;
    save(&w);
    load(&w);
    advance(&mut w, 2);
    assert_eq!(w.sounds, ["simulated:block.docking_connector.retract"]);
    save(&w);
    load(&w);
    w.refuse_save = true;
    assert!(disassemble_vessel(&mut w, id, None).is_err());
    assert!(!w.contents.contains_key(&BASE));
    w.refuse_save = false;
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.contents[&BASE], java_dock(0.5, 0., 0.25 - 0.15));
    advance(&mut w, 5);
    assert_eq!(w.contents[&BASE], java_dock(0., 0., 0.));
    let (id, _) = assemble(&mut w, DIM, BASE, None, None).unwrap();
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.contents[&BASE], java_dock(0., 0., 0.));
    clear();
}

#[test]
fn malformed_java_chasers_leave_payload_intact_and_fall_back_to_the_base_state() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for (value, target) in [
        (f32::NAN, 1.),
        (-0.1, 1.),
        (1.1, 0.),
        (0.6, 0.25),
        (0.6, f32::INFINITY),
    ] {
        let mut w = World::default();
        load(&w);
        place(&mut w, BASE, 64);
        let original = java_dock(value, target, 0.45);
        w.contents.insert(BASE, original.clone());
        let (id, _) = assemble(&mut w, DIM, BASE, None, None).unwrap();
        tick(&mut w);
        assert!(w.sounds.is_empty());
        disassemble_vessel(&mut w, id, None).unwrap();
        w.signal = 15;
        advance(&mut w, 9);
        assert_eq!(w.blocks[&BASE], state(65));
        assert_eq!(w.contents[&BASE], original);
    }
    clear();
}

#[test]
fn imported_feet_move_with_the_connector_only_on_committed_transfers() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    load(&w);
    place(&mut w, BASE, 65);
    w.contents.insert(BASE, java_dock(0.7, 1., 0.92));
    let holder = w.block_entity(w.level(DIM).unwrap(), BASE).unwrap();
    dock::loaded(&mut w, holder);
    let check = |w: &mut World, address, expected: f32| {
        let feet = login_feet(w);
        assert_eq!(feet.len(), 1);
        assert_eq!(feet[0].0, address);
        assert!((feet[0].1 - expected).abs() < 1e-6);
        assert!(!feet[0].2);
    };
    check(&mut w, (0, BASE), 0.92);
    tick(&mut w);
    w.refuse_save = true;
    assert!(assemble(&mut w, DIM, BASE, None, None).is_err());
    check(&mut w, (0, BASE), 0.77);
    w.refuse_save = false;
    let (ship, _) = assemble(&mut w, DIM, BASE, None, None).unwrap();
    check(&mut w, (ship, [0; 3]), 0.77);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 9), 9);
    w.online.push(player);
    w.sent.clear();
    tick(&mut w);
    w.online.pop();
    assert!(w.sent.iter().any(|(uuid, bytes)| *uuid == 9 && matches!(ServerMsg::decode(&bytes.0),
        Some(ServerMsg::DockFeet { feet, .. }) if feet.len() == 2 && feet[0] == ((0, BASE), 0., false)
            && feet[1].0 == (ship, [0;3]) && (feet[1].1 - 0.62).abs() < 1e-6
    )));
    // An older save has only the Java field in the vessel's block entity.
    lock().dock_feet.clear();
    save(&w);
    load(&w);
    check(&mut w, (ship, [0; 3]), 0.62);
    w.refuse_save = true;
    assert!(disassemble_vessel(&mut w, ship, None).is_err());
    check(&mut w, (ship, [0; 3]), 0.62);
    w.refuse_save = false;
    disassemble_vessel(&mut w, ship, None).unwrap();
    check(&mut w, (0, BASE), 0.62);
    advance(&mut w, 5);
    let landed = w.block_entity(w.level(DIM).unwrap(), BASE).unwrap();
    dock::loaded(&mut w, landed);
    assert!(login_feet(&mut w).is_empty());
    assert_eq!(w.contents[&BASE], java_dock(0., 0., 0.));
    clear();
}

#[test]
fn settled_feet_follow_an_unpowered_lift_and_release_at_the_new_address() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 18);
    assert!(login_feet(&mut w).is_empty());
    assert_eq!(reading(&w), 15);
    let (ship, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    save(&w);
    load(&w);
    tick(&mut w);
    let feet = login_feet(&mut w);
    assert_eq!(
        feet,
        [((0, BASE), 0.85, false), ((ship, [0; 3]), 0.85, false)]
    );
    advance(&mut w, 7);
    assert!(login_feet(&mut w).is_empty());
    clear();
}

#[test]
fn bad_java_feet_cannot_animate_a_replacement_or_corrupt_the_piston() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for feet in [f32::NAN, -0.01, 1.01] {
        let mut w = World::default();
        load(&w);
        place(&mut w, BASE, 65);
        w.contents.insert(BASE, java_dock(0.7, 1., feet));
        let holder = w.block_entity(w.level(DIM).unwrap(), BASE).unwrap();
        dock::loaded(&mut w, holder);
        tick(&mut w);
        assert!(login_feet(&mut w).is_empty());
        assert_eq!(w.contents[&BASE], java_dock(0.6, 0., feet));
        w.contents.insert(BASE, java_dock(0.6, 0., 0.75));
        dock::loaded(&mut w, holder);
        place(&mut w, BASE, 0);
        place(&mut w, BASE, 64);
        tick(&mut w);
        assert!(login_feet(&mut w).is_empty());
        assert!(w.contents[&BASE].is_empty());
    }
    clear();
}

#[test]
fn landing_restores_the_partial_stroke_without_replaying_the_extension_sound() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let power = [14, 65, 10];
    place(&mut w, power, 72);
    lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
    let (id, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    advance(&mut w, 3);
    disassemble_vessel(&mut w, id, None).unwrap();
    load(&w);
    advance(&mut w, 7);
    assert_eq!(w.blocks[&OTHER], state(69));
    assert!(!w.blocks.contains_key(&FAR_TIP));
    assert_eq!(reading(&w), 0);
    tick(&mut w);
    assert_eq!(reading(&w), 15);
    assert_eq!(
        w.sounds.iter().filter(|s| s.ends_with(".extend")).count(),
        2
    );
    clear();
}

#[test]
fn a_neighbouring_ship_can_build_flush_with_a_piston_but_not_through_it() {
    use aeronautics_physics::{BlockCell, docking::Travel};
    let w = World::default();
    let level = w.level(DIM).unwrap();
    let stone = |pos| BlockCell::new(pos, "minecraft:stone", Facing::Up);
    let mut ship = RigidContraption::from_blocks(1, [3., 65., 3.], vec![stone([0; 3])]);
    ship.orientation = aeronautics_physics::quat_from_euler(0.4, 0.2, 0.3);
    let mut neighbour = RigidContraption::from_blocks(
        2,
        [0.; 3],
        vec![BlockCell::new([0; 3], dock::BASE, Facing::West)],
    );
    neighbour.orientation = ship.orientation;
    // In the first grid the new block ends at x=2 and the other base begins at x=2.5.
    neighbour.position = v_sub(
        ship.local_to_world([3., 0.5, 0.5]),
        neighbour.mass.center_of_mass,
    );
    let allowed = |step, head| {
        let mut other = neighbour.clone();
        other.blocks[0].dock = Some(Travel {
            step,
            head,
            extending: true,
        });
        sails::clearance::check(
            &w,
            level,
            &ship,
            &mut stone([1, 0, 0]),
            state(1),
            std::iter::once(&other),
        )
        .is_ok()
    };
    assert!(allowed(5, false));
    assert!(!allowed(6, false));
    assert!(!allowed(10, true));
    assert!(allowed(0, false));
}

#[test]
fn a_moving_piston_excludes_engines_from_the_tip_and_cannot_redirect_a_side_click() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut w = setup();
    w.online.push(player);
    w.held = Some(ItemStack::of(api::__private::parts_installation::item_key(
        18,
    )));
    advance(&mut w, 5);
    let (id, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    let try_engine = |w: &mut World, eye, look| {
        let (hit, eye, look) = super::auger_tests::aim(id, eye, look);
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
    let front = [-3., 0.5, 0.5];
    let east = [1., 0., 0.];
    assert!(try_engine(&mut w, front, east).is_err());
    assert!(try_engine(&mut w, [-0.25, 2., 0.5], [0., -1., 0.]).is_err());
    assert_eq!(lock().vessels[&id].cargo.len(), 1);
    assert!(w.held.is_some());
    w.signal = 0;
    advance(&mut w, 5);
    try_engine(&mut w, front, east).unwrap();
    assert!(w.held.is_none());
    assert_eq!(lock().vessels[&id].body.blocks[1].local, [-1, 0, 0]);
    clear();
}

#[test]
fn rays_on_a_banked_ship_hit_the_same_dock_surface_and_cargo_slot_throughout_travel() {
    use crate::{guide, interact, solid};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let _client = solid::SOLID_TEST_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    solid::clear();
    let mut w = setup();
    advance(&mut w, 5);
    let power = [14, 65, 10];
    place(&mut w, power, 72);
    lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
    let (id, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    let mut ship = lock().vessels[&id].clone();
    ship.body.orientation = aeronautics_physics::quat_from_euler(0.25, -0.4, 0.15);
    let eye = ship.body.local_to_world([-3., 0.5, 0.5]);
    let dir = aeronautics_physics::math::quat_rotate(ship.body.orientation, [1., 0., 0.]);
    for (step, head, expected) in [
        (5, false, 2.5),
        (10, false, 2.),
        (10, true, 2.),
        (0, false, 3.),
    ] {
        let travel = ship.body.blocks[0].dock.as_mut().unwrap();
        travel.step = step;
        travel.head = head;
        solid::apply_snapshot(ship.snapshot(None));
        let frame = solid::render_vessels(DIM, 1.);
        let cast = |reach| interact::raycast_vessel_blocks(&[(id, &ship.body)], eye, dir, reach);
        assert!(cast(expected - 0.01).is_none());
        assert!(guide::aboard(&frame, eye, dir, expected - 0.01).is_none());
        for hit in [
            cast(4.).unwrap(),
            guide::aboard(&frame, eye, dir, 4.).unwrap(),
        ] {
            assert_eq!(
                (hit.block_id.as_str(), hit.local, hit.block_index),
                (dock::BASE, [0; 3], 0)
            );
            assert_eq!(hit.hit_face, Some(create_kinetics::Dir::West));
            assert!((hit.distance - expected).abs() < 1e-6);
            assert!((hit.local_point[0] + 3. - expected).abs() < 1e-6);
        }
    }
    solid::clear();
    clear();
}

#[test]
fn onboard_travel_survives_lift_and_reload_without_premature_snapshot_heads() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 4);
    let power = [14, 65, 10];
    place(&mut w, power, 72);
    lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
    let (id, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    w.sounds.clear();
    let check = |index: usize, head: bool| {
        let s = lock();
        let ship = &s.vessels[&id];
        let snapshot = ship.snapshot(None);
        let base = snapshot
            .blocks
            .iter()
            .find(|c| c.block_id == dock::BASE)
            .unwrap();
        assert_eq!(base.state.as_deref(), Some(STATES[index]));
        assert_eq!(
            snapshot.blocks.iter().any(|b| b.block_id == dock::HEAD),
            head
        );
    };
    advance(&mut w, 3);
    save(&w);
    load(&w);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 42), 42);
    w.online.push(player);
    let travel = |w: &World| {
        w.sent
            .iter()
            .filter_map(|(_, bytes)| {
                if let ServerMsg::DockTravel { dimension, steps } = ServerMsg::decode(&bytes.0)? {
                    assert_eq!(dimension, DIM);
                    Some(steps)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    player_logged_in(&mut w, 42);
    assert_eq!(travel(&w), [vec![((0, BASE), 7, 7), ((id, [0; 3]), 7, 7)]]);
    let late = w
        .sent
        .iter()
        .find_map(|(_, bytes)| match ServerMsg::decode(&bytes.0)? {
            ServerMsg::Snapshot(s) if s.id == id => Some(s),
            _ => None,
        })
        .unwrap();
    let touches = |hull: &crate::entity_collision::Hull, x| {
        hull.clip_knot([x, 2., 0.5], [x, -1., 0.5], 0.01, &mut Vec::new())
            .is_some()
    };
    let hull = crate::entity_collision::Hull::new(&late);
    assert!(touches(&hull, -0.75) && !touches(&hull, -0.85));
    w.sent.clear();
    tick(&mut w);
    assert_eq!(travel(&w), [vec![((0, BASE), 7, 8), ((id, [0; 3]), 7, 8)]]);
    assert!(touches(lock().vessels[&id].hull.as_ref().unwrap(), -0.85));
    assert!(
        !w.sent
            .iter()
            .any(|(_, bytes)| matches!(ServerMsg::decode(&bytes.0), Some(ServerMsg::Snapshot(_))))
    );
    tick(&mut w);
    check(68, false);
    tick(&mut w);
    check(69, false);
    save(&w);
    load(&w);
    check(69, false);
    tick(&mut w);
    check(69, true);
    assert!(!w.sounds.iter().any(|s| s.ends_with(".extend")));
    clear();
}

fn login_feet(w: &mut World) -> Vec<crate::net::DockFoot> {
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 42), 42);
    w.online.push(player);
    w.sent.clear();
    player_logged_in(w, 42);
    w.online.pop();
    w.sent
        .iter()
        .filter_map(|(uuid, bytes)| match ServerMsg::decode(&bytes.0)? {
            ServerMsg::DockFeet { dimension, feet } if *uuid == 42 && dimension == DIM => {
                Some(feet)
            }
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn a_late_join_replays_only_moving_feet_even_after_reversing_and_saving() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let check = |w: &mut World, target, value: f32| {
        let feet = login_feet(w);
        assert_eq!(feet.len(), 2);
        for ((end, linear, locked), pos) in feet.into_iter().zip([BASE, OTHER]) {
            assert_eq!(end, (0, pos));
            assert_eq!(locked, target);
            assert!((linear - value).abs() < 1e-6);
        }
    };
    advance(&mut w, 10);
    assert!(login_feet(&mut w).is_empty());
    advance(&mut w, 4);
    save(&w);
    load(&w);
    check(&mut w, true, 0.60);
    w.signal = 0;
    tick(&mut w);
    save(&w);
    load(&w);
    check(&mut w, false, 0.45);
    advance(&mut w, 4);
    assert!(login_feet(&mut w).is_empty());
    w.signal = 15;
    advance(&mut w, 16);
    assert_eq!(reading(&w), 15);
    assert!(login_feet(&mut w).is_empty());
    w.signal = 0;
    tick(&mut w);
    check(&mut w, false, 0.85);
    clear();
}

#[test]
fn ship_relocks_after_reload_shows_the_tip_to_a_late_joiner_and_falls_when_released() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 10);
    let power = [14, 65, 10];
    place(&mut w, power, 72);
    lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
    let (id, n) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    assert_eq!(n, 2);
    assert_eq!(
        w.sounds
            .iter()
            .filter(|s| *s == "simulated:block.docking_connector.extend")
            .count(),
        2
    );
    w.sounds.clear();
    tick(&mut w);
    assert_eq!(reading(&w), 15);
    assert_eq!(
        w.sounds
            .iter()
            .filter(|s| *s == "simulated:block.docking_connector.extend")
            .count(),
        0
    );
    assert_eq!(
        w.sounds
            .iter()
            .filter(|s| *s == "simulated:block.docking_connector.dock")
            .count(),
        1
    );
    save(&w);
    load(&w);
    tick(&mut w);
    assert_eq!(reading(&w), 15);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 42), 42);
    w.online.push(player);
    player_logged_in(&mut w, 42);
    let snapshot = w
        .sent
        .iter()
        .find_map(|(uuid, bytes)| match ServerMsg::decode(&bytes.0)? {
            ServerMsg::Snapshot(s) if *uuid == 42 && s.id == id => Some(s),
            _ => None,
        })
        .unwrap();
    let clamps = |w: &World| {
        w.sent
            .iter()
            .filter_map(|(uuid, bytes)| {
                if let ServerMsg::DockClamps {
                    dimension,
                    locked,
                    initial,
                    ends,
                } = ServerMsg::decode(&bytes.0)?
                {
                    assert_eq!(*uuid, 42);
                    assert_eq!(dimension, DIM);
                    Some((locked, initial, ends))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    let both = vec![(0, BASE), (id, [0; 3])];
    assert_eq!(clamps(&w), [(true, true, both.clone())]);
    assert!(w.sent.iter().any(|(_, bytes)| matches!(ServerMsg::decode(&bytes.0),
        Some(ServerMsg::DockFeet { feet, .. }) if feet == [(both[0], 0.3, true), (both[1], 0.3, true)]
    )));
    w.sent.clear();
    tick(&mut w);
    assert!(clamps(&w).is_empty());
    assert_eq!(snapshot.blocks.len(), 3);
    assert_eq!(snapshot.blocks[2].state.as_deref(), Some(STATES[71]));
    assert_eq!(snapshot.blocks[2].local, [-1, 0, 0]);
    let hits_tip = |hull: &crate::entity_collision::Hull| {
        hull.clip_knot([-0.5, 2., 0.5], [-0.5, -1., 0.5], 0.05, &mut Vec::new())
            .is_some()
    };
    assert!(hits_tip(&crate::entity_collision::Hull::new(&snapshot)));
    assert!(hits_tip(lock().vessels[&id].hull.as_ref().unwrap()));
    assert_eq!(lock().vessels[&id].cargo.len(), 2);
    w.signal = 0;
    tick(&mut w);
    assert_eq!(reading(&w), 0);
    assert_eq!(clamps(&w), [(false, false, both)]);
    assert!(lock().vessels[&id].body.velocity[1] < -0.2);
    // Disconnecting shore power releases the lock. The ship's own redstone
    // block keeps its head extended until that source is removed too.
    assert!(hits_tip(lock().vessels[&id].hull.as_ref().unwrap()));
    {
        let mut state = lock();
        let vessel = state.vessels.get_mut(&id).unwrap();
        let i = vessel
            .body
            .blocks
            .iter()
            .position(|b| b.id == "minecraft:redstone_block")
            .unwrap();
        vessel.body.blocks[i].id = "minecraft:stone".into();
        vessel.cargo[i].state = "minecraft:stone".into();
    }
    tick(&mut w);
    assert_eq!(lock().vessels[&id].snapshot(None).blocks.len(), 2);
    assert!(hits_tip(lock().vessels[&id].hull.as_ref().unwrap()));
    advance(&mut w, 5);
    assert!(!hits_tip(lock().vessels[&id].hull.as_ref().unwrap()));
    clear();
}
#[test]
fn unloaded_front_cell_defers_extension_without_losing_its_base() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let edge = [511, 65, 10];
    place(&mut w, edge, 64);
    tick(&mut w);
    assert_eq!(w.blocks[&edge], state(64));
    assert!(!w.blocks.contains_key(&[512, 65, 10]));
    assert!(lock().docks.contains_key(&(DIM.into(), edge)));
    clear();
}

fn payload(id: &str, count: i32, fluid: &str, amount: i32) -> Compound {
    let item = Compound::from([
        ("Slot".into(), Tag::Byte(0)),
        ("id".into(), Tag::String(id.into())),
        ("count".into(), Tag::Int(count)),
        (
            "components".into(),
            Tag::Compound(Compound::from([(
                "minecraft:custom_name".into(),
                Tag::String("Cargo".into()),
            )])),
        ),
    ]);
    let tank = Compound::from([
        ("Fluid".into(), Tag::String(fluid.into())),
        ("Amount".into(), Tag::Int(amount)),
    ]);
    Compound::from([
        ("Items".into(), Tag::List(vec![Tag::Compound(item)])),
        ("fluids".into(), Tag::List(vec![Tag::Compound(tank)])),
        ("custom".into(), Tag::Int(7)),
    ])
}

fn assert_received(data: &Compound, id: &str, count: i32, fluid: &str, amount: i32) {
    let Tag::List(items) = &data[&"Items".into()] else {
        panic!()
    };
    let [Tag::Compound(item)] = items.as_slice() else {
        panic!()
    };
    assert_eq!(sublevel::saved_slot(item), Some(1));
    assert_eq!(item.get(&"id".into()), Some(&Tag::String(id.into())));
    assert_eq!(sublevel::number(item, "count"), Some(count));
    assert!(item.contains_key(&"components".into()));
    let Tag::List(tanks) = &data[&"fluids".into()] else {
        panic!()
    };
    let [Tag::Compound(out), Tag::Compound(received)] = tanks.as_slice() else {
        panic!()
    };
    assert_eq!(sublevel::number(out, "Amount"), Some(0));
    assert_eq!(sublevel::number(received, "Amount"), Some(amount));
    assert_eq!(
        received.get(&"Fluid".into()),
        Some(&Tag::String(fluid.into()))
    );
    assert_eq!(sublevel::number(data, "custom"), Some(7));
}

fn java_cargo(n: i64, patch: Compound) -> Compound {
    let item = Compound::from([
        ("id".into(), Tag::String("minecraft:potato".into())),
        ("count".into(), Tag::Int(19)),
        (
            "components".into(),
            Tag::Compound(Compound::from([(
                "minecraft:custom_name".into(),
                Tag::String("Imported".into()),
            )])),
        ),
    ]);
    let inventory = Compound::from([
        ("index".into(), Tag::Int(0)),
        ("item".into(), Tag::Compound(item)),
    ]);
    let variant = Compound::from([
        ("Fluid".into(), Tag::String("minecraft:water".into())),
        ("data".into(), Tag::Compound(patch)),
    ]);
    let tank = Compound::from([
        ("Amount".into(), Tag::Long(n)),
        ("Variant".into(), Tag::Compound(variant)),
    ]);
    Compound::from([
        ("Inventory".into(), Tag::Compound(inventory)),
        ("Tank".into(), Tag::Compound(tank)),
        ("custom".into(), Tag::Int(7)),
    ])
}

#[test]
fn a_java_dock_imports_receipts_once_without_sending_them_back_to_a_peer() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let original = java_cargo(735, Compound::new());
    w.contents.insert(BASE, original.clone());
    let holder = w.block_entity(w.level(DIM).unwrap(), BASE).unwrap();
    dock::loaded(&mut w, holder);
    let check =
        |data: &Compound| assert_received(data, "minecraft:potato", 19, "minecraft:water", 735);
    check(&w.contents[&BASE]);
    // Equal native and Java receipts denote one physical slot.
    w.contents.get_mut(&BASE).unwrap().extend(original);
    dock::loaded(&mut w, holder);
    advance(&mut w, 12);
    assert_eq!(reading(&w), 15);
    check(&w.contents[&BASE]);
    assert!(w.contents[&OTHER].is_empty());
    let local = w.contents.get_mut(&BASE).unwrap();
    local.remove(&"Items".into());
    local.remove(&"fluids".into());
    dock::loaded(&mut w, holder);
    tick(&mut w);
    assert!(!w.contents[&BASE].contains_key(&"Items".into()));
    assert!(!w.contents[&BASE].contains_key(&"fluids".into()));
    clear();
}

#[test]
fn java_receipts_survive_failed_lift_and_keep_native_outgoing_cargo_separate() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let mut original = java_cargo(735, Compound::new());
    original.extend(payload("minecraft:cobblestone", 7, "minecraft:lava", 800));
    w.contents.insert(OTHER, original.clone());
    w.contents
        .get_mut(&BASE)
        .unwrap()
        .insert("custom".into(), Tag::Int(7));
    w.refuse_save = true;
    assert!(assemble(&mut w, DIM, OTHER, None, None).is_err());
    assert_eq!(w.contents[&OTHER], original);
    w.refuse_save = false;
    let (id, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    load(&w);
    assert_eq!(
        lock().vessels[&id].cargo[0].read_items(),
        [
            (0, "minecraft:cobblestone".into(), 7),
            (1, "minecraft:potato".into(), 19)
        ]
    );
    disassemble_vessel(&mut w, id, None).unwrap();
    advance(&mut w, 11);
    assert_received(
        &w.contents[&BASE],
        "minecraft:cobblestone",
        7,
        "minecraft:lava",
        800,
    );
    assert_received(
        &w.contents[&OTHER],
        "minecraft:potato",
        19,
        "minecraft:water",
        735,
    );
    clear();
}

#[test]
fn conflicting_or_unrepresentable_dock_cargo_is_preserved_as_a_whole() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let holder = w.block_entity(w.level(DIM).unwrap(), BASE).unwrap();
    w.contents.insert(BASE, java_cargo(735, Compound::new()));
    dock::loaded(&mut w, holder);
    let mut mixed = w.contents[&BASE].clone();
    mixed.extend(java_cargo(736, Compound::new()));
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Int(1))]);
    for data in [
        mixed,
        java_cargo(500, patch),
        java_cargo(1001, Compound::new()),
        java_cargo(-1, Compound::new()),
    ] {
        w.contents.insert(BASE, data.clone());
        let holder = w.block_entity(w.level(DIM).unwrap(), BASE).unwrap();
        dock::loaded(&mut w, holder);
        assert_eq!(w.contents[&BASE], data);
        let (id, _) = assemble(&mut w, DIM, BASE, None, None).unwrap();
        disassemble_vessel(&mut w, id, None).unwrap();
        assert_eq!(w.contents[&BASE], data);
    }
    clear();
}

#[test]
fn locked_docks_exchange_both_ways_once_and_rollback_when_vessel_save_fails() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 10);
    let power = [14, 65, 10];
    place(&mut w, power, 72);
    let shore = payload("minecraft:potato", 21, "minecraft:water", 600);
    let ship = payload("minecraft:cobblestone", 7, "minecraft:lava", 800);
    w.contents.insert(BASE, shore.clone());
    w.contents.insert(OTHER, ship.clone());
    lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
    let (id, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    let onboard = || {
        let s = lock();
        let v = &s.vessels[&id];
        let i = v
            .body
            .blocks
            .iter()
            .position(|b| b.id == dock::BASE)
            .unwrap();
        v.cargo[i].data().unwrap().unwrap()
    };
    w.refuse_save = true;
    tick(&mut w);
    assert_eq!(reading(&w), 15);
    assert_eq!(w.contents[&BASE], shore);
    assert_eq!(onboard(), ship);
    w.refuse_save = false;
    tick(&mut w);
    tick(&mut w);
    assert_received(
        &w.contents[&BASE],
        "minecraft:cobblestone",
        7,
        "minecraft:lava",
        800,
    );
    assert_received(&onboard(), "minecraft:potato", 21, "minecraft:water", 600);
    load(&w);
    assert_received(&onboard(), "minecraft:potato", 21, "minecraft:water", 600);
    clear();
}

#[test]
fn unlocked_ground_pair_keeps_queued_items_until_lock_and_never_recirculates() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let payload = payload("minecraft:potato", 12, "minecraft:water", 1000);
    w.contents
        .get_mut(&OTHER)
        .unwrap()
        .insert("custom".into(), Tag::Int(7));
    w.contents.insert(BASE, payload.clone());
    w.signal = 0;
    tick(&mut w);
    assert_eq!(w.contents[&BASE], payload);
    w.signal = 15;
    advance(&mut w, 11);
    tick(&mut w);
    assert_received(
        &w.contents[&OTHER],
        "minecraft:potato",
        12,
        "minecraft:water",
        1000,
    );
    assert!(!w.contents[&BASE].contains_key(&"Items".into()));
    clear();
}

fn item_port(w: &mut World, pos: Pos) -> Box<dyn api::ResourceHandler<api::ItemResource>> {
    let level = w.level(DIM).unwrap();
    dock::items::provide(
        w,
        api::BlockSide {
            level,
            pos,
            side: None,
        },
    )
    .unwrap()
}

fn potato(w: &World, name: &str) -> api::ItemResource {
    let stack = Compound::from([
        ("id".into(), Tag::String("minecraft:potato".into())),
        ("count".into(), Tag::Int(1)),
        (
            "components".into(),
            Tag::Compound(Compound::from([(
                "minecraft:custom_name".into(),
                Tag::String(name.into()),
            )])),
        ),
    ]);
    api::ItemResource::of(&sublevel::decode_stack(w, &stack).unwrap())
}

#[test]
fn item_ports_switch_from_local_receipts_to_a_directional_pair_only_at_lock() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let a = item_port(&mut w, BASE);
    let b = item_port(&mut w, OTHER);
    let seed = potato(&w, "Seed");
    let food = potato(&w, "Food");
    w.contents.insert(OTHER, battery(518));
    advance(&mut w, 10);
    assert_eq!(a.size(&mut w), 1);
    assert!(!a.is_valid(&mut w, 0, &seed));
    w.transaction(|h, tx| {
        assert_eq!(a.insert_any(h, tx, &seed, 40), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    tick(&mut w);
    assert_eq!(a.size(&mut w), 2);
    assert!(a.is_valid(&mut w, 0, &seed));
    assert!(!a.is_valid(&mut w, 1, &seed));
    assert_eq!(a.capacity(&mut w, 2, &food), 0);
    let aborted = w.transaction(|h, tx| {
        assert_eq!(a.insert(h, tx, 1, &seed, 9), 0);
        assert_eq!(a.insert_any(h, tx, &seed, 40), 40);
        assert_eq!(a.insert_any(h, tx, &food, 3), 0);
        assert_eq!(a.insert_any(h, tx, &seed, u32::MAX), 24);
        assert_eq!(a.resource(h, 0), Some(seed.clone()));
        assert_eq!(b.amount(h, 1), 64);
        assert_eq!(a.extract_any(h, tx, &seed, 10), 0);
        h.transaction(|h, inner| {
            assert_eq!(b.extract(h, tx, 1, &seed, 1), 0);
            assert_eq!(b.extract(h, inner, 1, &food, 1), 0);
            assert_eq!(b.extract(h, inner, 1, &seed, 10), 10);
            assert_eq!(b.insert_any(h, inner, &food, 7), 7);
            Ok::<_, ()>(())
        })?;
        assert_eq!(a.amount(h, 0), 54);
        assert_eq!(a.resource(h, 1), Some(food.clone()));
        Err::<(), _>(())
    });
    assert!(aborted.is_err());
    assert_eq!(w.contents[&OTHER], battery(518));
    assert_eq!(a.amount(&mut w, 1), 0);
    w.transaction(|h, tx| {
        assert_eq!(a.insert_any(h, tx, &seed, 19), 19);
        Ok::<_, ()>(())
    })
    .unwrap();
    place(&mut w, TIP, 0);
    assert_eq!(b.size(&mut w), 1);
    assert_eq!(b.resource(&mut w, 0), Some(seed.clone()));
    w.transaction(|h, tx| {
        assert_eq!(b.insert_any(h, tx, &food, 5), 0);
        assert_eq!(b.extract(h, tx, 1, &seed, 19), 0);
        assert_eq!(b.extract(h, tx, 0, &seed, 20), 19);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(w.contents[&OTHER], battery(518));
    place(&mut w, OTHER, 0);
    place(&mut w, OTHER, 67);
    assert_eq!(b.size(&mut w), 0);
    clear();
}

#[test]
fn item_reservations_count_free_space_once_and_avoid_a_replacement_peer() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for deliver in [false, true] {
        let mut w = setup();
        advance(&mut w, 11);
        let seed = potato(&w, "Seed");
        let food = potato(&w, "Food");
        let port = item_port(&mut w, BASE);
        let other = item_port(&mut w, OTHER);
        w.transaction(|h, tx| {
            assert_eq!(port.insert_any(h, tx, &seed, 15), 15);
            assert_eq!(other.insert_any(h, tx, &food, 3), 3);
            Ok::<_, ()>(())
        })
        .unwrap();
        let power = [14, 65, 10];
        place(&mut w, power, 72);
        lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
        let (ship, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
        tick(&mut w);
        assert!(
            w.transaction(|h, tx| {
                assert_eq!(port.insert_any(h, tx, &seed, 29), 29);
                Err::<(), _>(())
            })
            .is_err()
        );
        assert_eq!(port.amount(&mut w, 0), 15);
        w.transaction(|h, tx| {
            assert_eq!(port.insert_any(h, tx, &food, 3), 0);
            assert_eq!(port.insert_any(h, tx, &seed, 42), 42);
            assert_eq!(port.insert_any(h, tx, &seed, 8), 7);
            assert_eq!(port.amount(h, 0), 64);
            assert_eq!(port.extract_any(h, tx, &food, 3), 3);
            assert_eq!(port.extract_any(h, tx, &seed, 50), 0);
            Ok::<_, ()>(())
        })
        .unwrap();
        let queued = w.contents[&BASE].clone();
        w.refuse_save = true;
        tick(&mut w);
        assert_eq!(w.contents[&BASE], queued);
        w.refuse_save = false;
        if deliver {
            advance(&mut w, 2);
            load(&w);
        }
        disassemble_vessel(&mut w, ship, None).unwrap();
        advance(&mut w, 2);
        let landed = item_port(&mut w, OTHER);
        assert_eq!(reading(&w), 15);
        assert_eq!(landed.amount(&mut w, 1), if deliver { 64 } else { 15 });
        assert_eq!(port.amount(&mut w, 1), if deliver { 0 } else { 49 });
        w.transaction(|h, tx| {
            if !deliver {
                assert_eq!(port.extract_any(h, tx, &seed, 10), 10);
            }
            let total = landed.extract_any(h, tx, &seed, 64) + port.extract_any(h, tx, &seed, 64);
            assert_eq!(total, if deliver { 64 } else { 54 });
            Ok::<_, ()>(())
        })
        .unwrap();
        tick(&mut w);
        assert_eq!(port.amount(&mut w, 0) + port.amount(&mut w, 1), 0);
    }
    clear();
}

#[test]
fn lifting_the_sender_preserves_a_pending_stack_against_menu_edits_until_delivery() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 10);
    let power = [14, 65, 10];
    let motor = [9, 65, 10];
    place(&mut w, power, 72);
    place(&mut w, motor, 72);
    lock()
        .glued_boxes
        .insert(DIM.into(), vec![[OTHER, power], [motor, BASE]]);
    let (target, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    tick(&mut w);
    let seed = potato(&w, "Seed");
    let port = item_port(&mut w, BASE);
    w.transaction(|h, tx| {
        assert_eq!(port.insert_any(h, tx, &seed, 22), 22);
        Ok::<_, ()>(())
    })
    .unwrap();
    let (source, _) = assemble(&mut w, DIM, BASE, None, None).unwrap();
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 1), 1);
    w.held = seed.to_stack(2);
    let cargo = |id| {
        let s = lock();
        let v = &s.vessels[&id];
        let i = v
            .body
            .blocks
            .iter()
            .position(|b| b.id == dock::BASE)
            .unwrap();
        v.cargo[i].clone()
    };
    let mut queued = cargo(source);
    for (put, slot) in [(false, 0), (true, 3)] {
        assert!(
            sublevel::move_stack(&w, player, &mut queued, dock::BASE, put, slot, false).is_none()
        );
    }
    tick(&mut w);
    load(&w);
    tick(&mut w);
    let mut received = cargo(target);
    let Some(sublevel::Move::Give(stack)) =
        sublevel::move_stack(&w, player, &mut received, dock::BASE, false, 1, false)
    else {
        panic!()
    };
    assert_eq!(Some(stack), seed.to_stack(22));
    let mut empty = cargo(source);
    assert!(sublevel::move_stack(&w, player, &mut empty, dock::BASE, true, 3, false).is_some());
    clear();
}

fn fluid_port(w: &mut World, pos: Pos) -> Box<dyn api::ResourceHandler<api::FluidResource>> {
    let level = w.level(DIM).unwrap();
    dock::fluids::provide(
        w,
        api::BlockSide {
            level,
            pos,
            side: None,
        },
    )
    .unwrap()
}

fn fluid(w: &World, name: &str) -> api::FluidResource {
    api::FluidResource::of(&api::FluidStack::new(w.fluid_key(name).unwrap(), 1))
}

fn water_patch(batch: i32) -> Compound {
    Compound::from([
        (
            "minecraft:custom_data".into(),
            Tag::Compound(Compound::from([("batch".into(), Tag::Int(batch))])),
        ),
        (
            "!minecraft:custom_name".into(),
            Tag::Compound(Compound::new()),
        ),
    ])
}

fn batch_water(w: &World, batch: i32) -> api::FluidResource {
    let mut stack = api::FluidStack::new(w.fluid_key("minecraft:water").unwrap(), 1);
    stack.components = Some(Box::new(water_patch(batch).into()));
    api::FluidResource::of(&stack)
}

#[test]
fn dock_tanks_match_fluid_families_and_keep_the_last_successful_fill_type() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 11);
    let a = fluid_port(&mut w, BASE);
    let b = fluid_port(&mut w, OTHER);
    let tagged = batch_water(&w, 1);
    for (still, moving) in [
        ("minecraft:water", "minecraft:flowing_water"),
        ("minecraft:lava", "minecraft:flowing_lava"),
        (
            "aeronautics:levitite_blend",
            "aeronautics:flowing_levitite_blend",
        ),
    ] {
        let source = fluid(&w, still);
        let flow = fluid(&w, moving);
        w.transaction(|h, tx| {
            assert_eq!(a.insert_any(h, tx, &source, 675), 675);
            assert_eq!(a.insert_any(h, tx, &flow, 800), 325);
            assert_eq!(a.insert_any(h, tx, &source, 1), 0);
            assert_eq!(b.resource(h, 0), Some(flow.clone()));
            assert_eq!(b.extract_any(h, tx, &tagged, 10), 0);
            assert_eq!(b.extract_any(h, tx, &source, 50), 50);
            assert_eq!(a.insert_any(h, tx, &tagged, 50), 0);
            assert_eq!(b.resource(h, 0), Some(flow.clone()));
            assert_eq!(a.insert_any(h, tx, &source, 50), 50);
            assert_eq!(b.resource(h, 0), Some(source.clone()));
            assert_eq!(b.extract_any(h, tx, &flow, 1000), 1000);
            Ok::<_, ()>(())
        })
        .unwrap();
    }
    clear();
}

#[test]
fn dock_aliases_merge_on_import_and_across_pending_and_delivered_ship_fills() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let source = batch_water(&w, 3);
    let mut stack = api::FluidStack::new(w.fluid_key("minecraft:flowing_water").unwrap(), 1);
    stack.components = Some(Box::new(water_patch(3).into()));
    let flow = api::FluidResource::of(&stack);
    advance(&mut w, 10);
    let power = [14, 65, 10];
    place(&mut w, power, 72);
    lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
    let (ship, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    tick(&mut w);
    let a = fluid_port(&mut w, BASE);
    w.transaction(|h, tx| {
        assert_eq!(a.insert_any(h, tx, &flow, 200), 200);
        assert_eq!(a.insert_any(h, tx, &source, 150), 150);
        Ok::<_, ()>(())
    })
    .unwrap();
    tick(&mut w);
    w.transaction(|h, tx| {
        assert_eq!(a.insert_any(h, tx, &flow, 900), 650);
        Ok::<_, ()>(())
    })
    .unwrap();
    tick(&mut w);
    load(&w);
    disassemble_vessel(&mut w, ship, None).unwrap();
    let b = fluid_port(&mut w, OTHER);
    assert_eq!(b.resource(&mut w, 0), Some(flow));
    let holder = w.block_entity(w.level(DIM).unwrap(), OTHER).unwrap();
    w.contents
        .get_mut(&OTHER)
        .unwrap()
        .extend(java_cargo(1000, water_patch(3)));
    dock::loaded(&mut w, holder);
    let Tag::Compound(tank) = &w.contents[&OTHER][&"Tank".into()] else {
        panic!()
    };
    assert_eq!(tank[&"Amount".into()], Tag::Long(0));
    assert_eq!(b.amount(&mut w, 0), 1000);
    w.transaction(|h, tx| {
        assert_eq!(b.extract_any(h, tx, &source, 1000), 1000);
        Ok::<_, ()>(())
    })
    .unwrap();
    dock::loaded(&mut w, holder);
    assert_eq!(b.amount(&mut w, 0), 0);
    clear();
}

#[test]
fn dock_pipes_keep_the_imported_variant_separate_until_it_drains() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let a = fluid_port(&mut w, BASE);
    let b = fluid_port(&mut w, OTHER);
    let plain = fluid(&w, "minecraft:water");
    let cold = batch_water(&w, 1);
    let warm = batch_water(&w, 2);
    let holder = w.block_entity(w.level(DIM).unwrap(), OTHER).unwrap();
    let imported = java_cargo(600, water_patch(1));
    w.contents.insert(OTHER, imported.clone());
    dock::loaded(&mut w, holder);
    let migrated = w.contents[&OTHER].clone();
    assert_eq!(b.resource(&mut w, 0), Some(cold.clone()));
    assert!(!a.is_valid(&mut w, 0, &cold));
    let mut conflict = migrated.clone();
    conflict.extend(java_cargo(600, water_patch(2)));
    w.contents.insert(OTHER, conflict.clone());
    dock::loaded(&mut w, holder);
    assert_eq!(w.contents[&OTHER], conflict);
    w.contents.get_mut(&OTHER).unwrap().extend(imported);
    dock::loaded(&mut w, holder);
    assert_eq!(w.contents[&OTHER], migrated);
    advance(&mut w, 11);
    assert!(a.is_valid(&mut w, 0, &cold));
    w.transaction(|h, tx| {
        assert_eq!(a.insert_any(h, tx, &warm, 400), 0);
        assert_eq!(a.insert_any(h, tx, &plain, 400), 0);
        assert_eq!(a.insert_any(h, tx, &cold, 450), 400);
        assert_eq!(b.extract_any(h, tx, &plain, 800), 0);
        assert_eq!(b.extract_any(h, tx, &warm, 800), 0);
        assert_eq!(b.extract_any(h, tx, &cold, 800), 800);
        assert_eq!(b.resource(h, 0), Some(cold.clone()));
        assert_eq!(b.extract_any(h, tx, &cold, 800), 200);
        assert_eq!(a.insert_any(h, tx, &plain, 990), 990);
        Ok::<_, ()>(())
    })
    .unwrap();
    dock::loaded(&mut w, holder);
    assert_eq!(b.resource(&mut w, 0), Some(plain));
    assert_eq!(b.amount(&mut w, 0), 990);
    clear();
}

#[test]
fn dock_fluid_components_survive_a_reserved_fill_retry_reload_and_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 10);
    let power = [14, 65, 10];
    place(&mut w, power, 72);
    lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
    let (ship, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    tick(&mut w);
    let port = fluid_port(&mut w, BASE);
    let cold = batch_water(&w, 1);
    let warm = batch_water(&w, 2);
    w.transaction(|h, tx| {
        assert_eq!(port.insert_any(h, tx, &warm, 250), 250);
        assert_eq!(port.insert_any(h, tx, &cold, 750), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    w.refuse_save = true;
    tick(&mut w);
    w.refuse_save = false;
    tick(&mut w);
    w.transaction(|h, tx| {
        assert_eq!(port.insert_any(h, tx, &cold, 1), 0);
        assert_eq!(port.insert_any(h, tx, &warm, 1000), 750);
        Ok::<_, ()>(())
    })
    .unwrap();
    tick(&mut w);
    load(&w);
    disassemble_vessel(&mut w, ship, None).unwrap();
    let landed = fluid_port(&mut w, OTHER);
    assert_eq!(landed.resource(&mut w, 0), Some(warm.clone()));
    assert_eq!(landed.amount(&mut w, 0), 1000);
    w.transaction(|h, tx| {
        assert_eq!(landed.extract_any(h, tx, &cold, 1000), 0);
        assert_eq!(landed.extract_any(h, tx, &warm, 1000), 1000);
        Ok::<_, ()>(())
    })
    .unwrap();
    tick(&mut w);
    assert_eq!(landed.resource(&mut w, 0), None);
    clear();
}

#[test]
fn dock_pipes_fill_only_a_live_peer_and_drain_only_local_receipts() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let water = fluid(&w, "minecraft:water");
    let lava = fluid(&w, "minecraft:lava");
    let a = fluid_port(&mut w, BASE);
    let b = fluid_port(&mut w, OTHER);
    w.contents.insert(OTHER, battery(518));
    assert_eq!(a.size(&mut w), 1);
    assert_eq!(b.capacity(&mut w, 0, &lava), 1000);
    advance(&mut w, 10);
    w.transaction(|h, tx| {
        assert_eq!(a.insert_any(h, tx, &water, 550), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    tick(&mut w);
    let aborted = w.transaction(|h, tx| {
        assert_eq!(a.insert(h, tx, 1, &water, 200), 0);
        assert_eq!(a.insert(h, tx, 0, &water, 650), 650);
        assert_eq!(a.insert(h, tx, 0, &lava, 300), 0);
        assert_eq!(a.insert(h, tx, 0, &water, u32::MAX), 350);
        assert_eq!(a.amount(h, 0), 0);
        assert_eq!(b.amount(h, 0), 1000);
        assert_eq!(b.resource(h, 0), Some(water.clone()));
        h.transaction(|h, inner| {
            assert_eq!(a.insert(h, tx, 0, &lava, 1), 0);
            assert_eq!(b.extract(h, inner, 0, &water, 350), 350);
            assert_eq!(b.insert_any(h, inner, &lava, 400), 400);
            Ok::<_, ()>(())
        })?;
        assert_eq!(a.resource(h, 0), Some(lava.clone()));
        assert_eq!(b.amount(h, 0), 650);
        Err::<(), _>(())
    });
    assert!(aborted.is_err());
    assert_eq!(w.contents[&OTHER], battery(518));
    assert_eq!(a.resource(&mut w, 0), None);
    w.transaction(|h, tx| {
        assert_eq!(a.insert_any(h, tx, &water, 930), 930);
        Ok::<_, ()>(())
    })
    .unwrap();
    place(&mut w, TIP, 0);
    w.transaction(|h, tx| {
        assert_eq!(b.insert_any(h, tx, &lava, 75), 0);
        assert_eq!(b.extract_any(h, tx, &lava, 930), 0);
        assert_eq!(b.extract_any(h, tx, &water, u32::MAX), 930);
        Ok::<_, ()>(())
    })
    .unwrap();
    place(&mut w, OTHER, 0);
    place(&mut w, OTHER, 67);
    assert_eq!(b.size(&mut w), 0);
    clear();
}

#[test]
fn dock_fluid_reservations_retry_delivery_and_never_follow_a_replacement_peer() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for deliver in [false, true] {
        let mut w = setup();
        advance(&mut w, 10);
        let power = [14, 65, 10];
        place(&mut w, power, 72);
        lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
        let (ship, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
        tick(&mut w);
        let port = fluid_port(&mut w, BASE);
        let water = fluid(&w, "minecraft:water");
        let lava = fluid(&w, "minecraft:lava");
        assert!(
            w.transaction(|h, tx| {
                assert_eq!(port.insert_any(h, tx, &lava, 900), 900);
                Err::<(), _>(())
            })
            .is_err()
        );
        w.transaction(|h, tx| {
            assert_eq!(port.insert_any(h, tx, &water, 830), 830);
            assert_eq!(port.insert_any(h, tx, &lava, 500), 0);
            assert_eq!(port.insert_any(h, tx, &water, 240), 170);
            assert_eq!(port.extract_any(h, tx, &water, 1000), 0);
            Ok::<_, ()>(())
        })
        .unwrap();
        let queued = w.contents[&BASE].clone();
        w.refuse_save = true;
        tick(&mut w);
        assert_eq!(w.contents[&BASE], queued);
        w.refuse_save = false;
        if deliver {
            advance(&mut w, 2);
            load(&w);
        }
        disassemble_vessel(&mut w, ship, None).unwrap();
        advance(&mut w, 2);
        let landed = fluid_port(&mut w, OTHER);
        assert_eq!(reading(&w), 15);
        let (full, empty) = if deliver {
            (landed, port)
        } else {
            (port, landed)
        };
        assert_eq!(empty.amount(&mut w, 0), 0);
        assert_eq!(full.amount(&mut w, 0), 1000);
        w.transaction(|h, tx| {
            assert_eq!(full.extract_any(h, tx, &water, 205), 205);
            assert_eq!(full.extract_any(h, tx, &water, 1000), 795);
            Ok::<_, ()>(())
        })
        .unwrap();
        tick(&mut w);
        assert_eq!(full.amount(&mut w, 0) + empty.amount(&mut w, 0), 0);
    }
    clear();
}

fn energy_port(w: &mut World, pos: Pos) -> Box<dyn api::EnergyHandler> {
    let level = w.level(DIM).unwrap();
    dock::energy::provide(
        w,
        api::BlockSide {
            level,
            pos,
            side: None,
        },
    )
    .unwrap()
}

fn battery(n: i32) -> Compound {
    Compound::from([(
        "Battery".into(),
        Tag::Compound(Compound::from([
            ("Energy".into(), Tag::Int(n)),
            ("custom".into(), Tag::Int(77)),
        ])),
    )])
}

#[test]
fn dock_fe_goes_only_to_the_locked_peer_and_extracts_locally_after_release() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    w.contents.insert(OTHER, battery(9_600));
    let a = energy_port(&mut w, BASE);
    let b = energy_port(&mut w, OTHER);
    assert_eq!(a.capacity(&mut w), 10_000);
    w.transaction(|h, tx| {
        assert_eq!(a.insert(h, tx, 500), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    advance(&mut w, 11);
    let aborted = w.transaction(|h, tx| {
        assert_eq!(a.insert(h, tx, 500), 400);
        assert_eq!(b.amount(h), 10_000);
        assert_eq!(a.amount(h), 0);
        assert_eq!(b.insert(h, tx, u32::MAX), 10_000);
        assert_eq!(a.extract(h, tx, 40), 40);
        Err::<(), _>(())
    });
    assert!(aborted.is_err());
    assert_eq!(b.amount(&mut w), 9_600);
    assert_eq!(a.amount(&mut w), 0);
    w.transaction(|h, tx| {
        assert_eq!(a.insert(h, tx, 500), 400);
        assert_eq!(b.insert(h, tx, 99), 99);
        Ok::<_, ()>(())
    })
    .unwrap();
    tick(&mut w);
    assert_eq!(w.contents[&OTHER], battery(10_000));
    assert_eq!(a.amount(&mut w), 99);
    place(&mut w, FAR_TIP, 0);
    w.transaction(|h, tx| {
        assert_eq!(b.insert(h, tx, 50), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    w.signal = 0;
    tick(&mut w);
    w.transaction(|h, tx| {
        assert_eq!(a.insert(h, tx, 500), 0);
        assert_eq!(b.extract(h, tx, u32::MAX), 10_000);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(w.contents[&OTHER], battery(0));
    place(&mut w, BASE, 0);
    place(&mut w, BASE, 64);
    w.contents.insert(BASE, battery(500));
    w.transaction(|h, tx| {
        assert_eq!(a.extract(h, tx, 400), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(w.contents[&BASE], battery(500));
    clear();
}

#[test]
fn dock_fe_reservation_rolls_back_retries_once_and_survives_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 10);
    let power = [14, 65, 10];
    place(&mut w, power, 72);
    w.contents.insert(OTHER, battery(550));
    lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
    let (id, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    tick(&mut w);
    let port = energy_port(&mut w, BASE);
    let aborted = w.transaction(|h, tx| {
        assert_eq!(port.insert(h, tx, u32::MAX), 9450);
        Err::<(), _>(())
    });
    assert!(aborted.is_err());
    tick(&mut w);
    w.transaction(|h, tx| {
        assert_eq!(port.insert(h, tx, 8200), 8200);
        assert_eq!(port.insert(h, tx, 2000), 1250);
        assert_eq!(port.insert(h, tx, 10), 0);
        assert_eq!(port.extract(h, tx, 100), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    let queued = w.contents[&BASE].clone();
    w.refuse_save = true;
    tick(&mut w);
    assert_eq!(w.contents[&BASE], queued);
    w.refuse_save = false;
    tick(&mut w);
    tick(&mut w);
    assert!(!w.contents[&BASE].contains_key(&"TachyonDockTransfer".into()));
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.contents[&OTHER], battery(10_000));
    clear();
}

#[test]
fn dock_fe_can_be_recovered_if_the_vessel_leaves_before_delivery() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 10);
    let power = [14, 65, 10];
    place(&mut w, power, 72);
    lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
    let (id, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    tick(&mut w);
    let port = energy_port(&mut w, BASE);
    w.transaction(|h, tx| {
        assert_eq!(port.insert(h, tx, 730), 730);
        Ok::<_, ()>(())
    })
    .unwrap();
    disassemble_vessel(&mut w, id, None).unwrap();
    tick(&mut w);
    let other = energy_port(&mut w, OTHER);
    assert_eq!(other.amount(&mut w), 0);
    assert_eq!(port.amount(&mut w), 730);
    w.transaction(|h, tx| {
        assert_eq!(port.extract(h, tx, 730), 730);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(port.amount(&mut w), 0);
    clear();
}

#[test]
fn lifting_a_sender_keeps_its_reserved_fe_for_the_same_ship_across_a_failed_save() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 10);
    let source_power = [9, 65, 10];
    let target_power = [14, 65, 10];
    place(&mut w, source_power, 72);
    place(&mut w, target_power, 72);
    w.contents.insert(BASE, battery(120));
    w.contents.insert(OTHER, battery(700));
    lock().glued_boxes.insert(
        DIM.into(),
        vec![[OTHER, target_power], [source_power, BASE]],
    );
    let (target, _) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    tick(&mut w);
    let port = energy_port(&mut w, BASE);
    w.transaction(|h, tx| {
        assert_eq!(port.insert(h, tx, 8_000), 8_000);
        Ok::<_, ()>(())
    })
    .unwrap();
    let queued = w.contents[&BASE].clone();
    let (source, _) = assemble(&mut w, DIM, BASE, None, None).unwrap();
    assert_eq!(port.amount(&mut w), 0);
    let contents = |id| {
        let s = lock();
        let v = &s.vessels[&id];
        let index = v
            .body
            .blocks
            .iter()
            .position(|b| b.id == dock::BASE)
            .unwrap();
        v.cargo[index].data().unwrap().unwrap()
    };
    w.refuse_save = true;
    tick(&mut w);
    assert_eq!(lock().dock_locks[DIM].len(), 1);
    assert_eq!(contents(source), queued);
    assert_eq!(contents(target), battery(700));
    w.refuse_save = false;
    tick(&mut w);
    tick(&mut w);
    assert_eq!(contents(source), battery(120));
    assert_eq!(contents(target), battery(8_700));
    load(&w);
    tick(&mut w);
    assert_eq!(contents(source), battery(120));
    assert_eq!(contents(target), battery(8_700));
    clear();
}

#[test]
fn head_pick_returns_the_base_and_only_the_powered_matching_parent_supports_it() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    advance(&mut w, 11);
    let mut event = api::CloneItemStackEvent {
        dimension: api::LevelDimension::Overworld,
        pos: api::BlockPos::new(11, 65, 10),
        state: w.blocks[&TIP],
        block: dock::HEAD,
        include_data: true,
    };
    let stack = api::BlockPart::clone_item_stack(&dock::Connector, &w, &mut event).unwrap();
    assert_eq!(stack.item().id(&w), "simulated:docking_connector");
    assert_eq!(stack.count(), 1);
    let mut check = api::CanSurviveEvent {
        dimension: event.dimension,
        pos: event.pos,
        state: event.state,
    };
    let mut update = api::UpdateShapeEvent {
        dimension: event.dimension,
        pos: event.pos,
        state: event.state,
        direction: api::Direction::West,
        neighbour_pos: api::BlockPos::new(10, 65, 10),
        neighbour: state(66),
    };
    for (base, survives, removed) in [
        (66, true, false),
        (64, false, false),
        (69, false, true),
        (0, false, true),
    ] {
        update.neighbour = state(base);
        w.blocks.insert(BASE, state(base));
        assert_eq!(
            api::BlockPart::can_survive(&dock::Connector, &w, &mut check),
            Some(survives)
        );
        assert_eq!(
            api::BlockPart::update_shape(&dock::Connector, &mut w, &mut update),
            removed.then_some(state(0))
        );
    }
    update.direction = api::Direction::Up;
    assert_eq!(
        api::BlockPart::update_shape(&dock::Connector, &mut w, &mut update),
        None
    );
    clear();
}

#[test]
fn breaking_a_head_in_creative_removes_only_its_own_ground_connector() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    w.actor = Some(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 7),
        7,
    ));
    advance(&mut w, 10);
    for creative in [false, true] {
        tick(&mut w);
        w.creative = creative;
        let mut event = api::PlayerDestroyedBlockEvent {
            pos: TIP,
            state: w.blocks[&TIP],
            block_entity: None,
        };
        place(&mut w, TIP, 0);
        api::Hooks::player_destroyed_block(&crate::Mod, &mut w, &mut event);
        assert_eq!(w.blocks[&BASE], if creative { state(0) } else { state(66) });
        assert_eq!(w.blocks[&OTHER], state(69));
        assert_eq!(w.blocks[&FAR_TIP], state(71));
        assert!(w.drops.is_empty());
    }
    clear();
}
