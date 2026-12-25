//! Spring endpoints use the same host, world edits, inventory journal and save as other transfers.
use super::*;
use aeronautics_physics::math::{quat_rotate, v_add, v_cross, v_sub};

const A: Pos = [10, 65, 10];
const B: Pos = [16, 65, 10];
const LEFT: Pos = [11, 65, 10];
const RIGHT: Pos = [15, 65, 10];

fn player(uuid: u128) -> PlayerRef {
    api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), uuid as u32),
        uuid,
    )
}

fn setup() -> World {
    let world = World {
        blocks: [(A, state(1)), (B, state(1))].into(),
        held: ItemStack::new(api::__private::parts_installation::item_key(1), 2),
        ..Default::default()
    };
    load(&world);
    world
}

fn place(w: &mut World, pos: Pos, dir: Dir) -> Result<Text, Text> {
    spring::interact(w, player(7), DIM, None, pos, Some(dir), false, false)
}

fn pair(w: &mut World) {
    place(w, A, Dir::East).unwrap();
    place(w, B, Dir::West).unwrap();
}

fn saved(w: &World) -> serde_json::Value {
    serde_json::from_slice(w.file.borrow().as_ref().unwrap()).unwrap()
}

fn tick(w: &mut World) {
    let level = w.level(DIM).unwrap();
    spring::tick(w, level, DIM, -64, 384);
}

fn grid_point_velocity(body: &RigidContraption, local: Vec3) -> Vec3 {
    let angular_velocity = quat_rotate(body.orientation, body.angular_velocity);
    let arm = quat_rotate(body.orientation, v_sub(local, body.mass.center_of_mass));
    v_add(body.velocity, v_cross(angular_velocity, arm))
}

#[test]
fn first_click_is_private_and_transient_and_sneak_cancels() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    place(&mut w, A, Dir::East).unwrap();
    spring::interact(
        &mut w,
        player(8),
        DIM,
        None,
        B,
        Some(Dir::West),
        false,
        false,
    )
    .unwrap();
    assert_eq!(w.blocks.len(), 2);
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    spring::interact(
        &mut w,
        player(7),
        DIM,
        None,
        B,
        Some(Dir::West),
        false,
        true,
    )
    .unwrap();
    player_logged_out(&mut w, 8);
    assert!(lock().spring_start.is_empty());
    place(&mut w, A, Dir::East).unwrap();
    save(&w);
    load(&w);
    place(&mut w, B, Dir::West).unwrap();
    assert_eq!(w.blocks.len(), 2);
    assert!(saved(&w).get("springs").is_none());
    clear();
}

#[test]
fn second_click_rechecks_both_supports_space_permissions_and_range() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    place(&mut w, A, Dir::East).unwrap();
    assert!(place(&mut w, A, Dir::East).is_err());
    let far = [22, 65, 10];
    w.blocks.insert(far, state(1));
    assert!(place(&mut w, far, Dir::West).is_err());
    w.blocks.insert(A, state(0));
    assert!(place(&mut w, B, Dir::West).is_err());
    w.blocks.insert(A, state(1));
    w.blocks.insert(LEFT, state(2));
    assert!(place(&mut w, B, Dir::West).is_err());
    w.blocks.insert(LEFT, state(0));
    w.deny_build = true;
    assert!(place(&mut w, B, Dir::West).is_err());
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    assert!(!w.blocks.contains_key(&RIGHT));
    w.deny_build = false;
    w.creative = true;
    let edge = [21, 65, 10];
    w.blocks.insert(edge, state(1));
    place(&mut w, edge, Dir::West).unwrap();
    assert_eq!(saved(&w)["springs"][0]["length"], 9.0);
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    clear();
}

#[test]
fn placement_rolls_back_both_blocks_and_the_selected_stack_before_retry() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    place(&mut w, A, Dir::East).unwrap();
    w.refuse_save = true;
    assert!(place(&mut w, B, Dir::West).is_err());
    assert_eq!(w.blocks[&LEFT], state(0));
    assert_eq!(w.blocks[&RIGHT], state(0));
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    assert!(lock().springs.is_empty());
    w.refuse_save = false;
    w.held = Some(ItemStack::of(api::__private::parts_installation::item_key(
        2,
    )));
    assert!(place(&mut w, B, Dir::West).is_err());
    assert_eq!(w.blocks[&LEFT], state(0));
    assert_eq!(w.blocks[&RIGHT], state(0));
    w.held = Some(ItemStack::of(api::__private::parts_installation::item_key(
        1,
    )));
    place(&mut w, B, Dir::West).unwrap();
    assert!(w.held.is_none());
    assert_eq!(w.blocks[&LEFT], state(41));
    assert_eq!(w.blocks[&RIGHT], state(44));
    assert_eq!(saved(&w)["springs"][0]["length"], 5.0);
    clear();
}

#[test]
fn wrench_resizes_the_vessel_hitbox_and_reload_preserves_clearance() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    let (id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    let aim = |height| {
        let state = lock();
        let body = &state.vessels[&id].body;
        let eye = body.local_to_world([3., height, 0.5]);
        crate::interact::raycast_vessel_blocks(&[(id, body)], eye, [-1., 0., 0.], 4.).unwrap()
    };
    assert_eq!(aim(0.78).local, [0, 0, 0]);
    assert_eq!(aim(0.5).local_point[0], 1.25);
    spring::interact(
        &mut w,
        player(7),
        DIM,
        Some(id),
        [1, 0, 0],
        None,
        true,
        false,
    )
    .unwrap();
    assert_eq!(aim(0.78).local, [1, 0, 0]);
    load(&w);
    assert_eq!(aim(0.78).local_point[0], 1.25);
    assert_eq!(aim(0.85).local, [0, 0, 0]);
    clear();
}

#[test]
fn both_ends_share_length_and_size_across_save_lift_and_rotated_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    let (id, count) = assemble_at(&mut w, DIM, A, None).unwrap();
    assert_eq!(count, 2);
    load(&w);
    spring::interact(&mut w, player(7), DIM, None, RIGHT, None, false, false).unwrap();
    assert_eq!(saved(&w)["springs"][0]["length"], 5.25);
    spring::interact(
        &mut w,
        player(7),
        DIM,
        Some(id),
        [1, 0, 0],
        None,
        false,
        true,
    )
    .unwrap();
    assert_eq!(saved(&w)["springs"][0]["length"], 5.0);
    w.refuse_save = true;
    assert!(
        spring::interact(
            &mut w,
            player(7),
            DIM,
            Some(id),
            [1, 0, 0],
            None,
            true,
            false
        )
        .is_err()
    );
    assert_eq!(w.blocks[&RIGHT], state(44));
    assert_eq!(lock().vessels[&id].cargo[1].state, STATES[41]);
    assert!(w.sounds.is_empty());
    w.refuse_save = false;
    spring::interact(
        &mut w,
        player(7),
        DIM,
        Some(id),
        [1, 0, 0],
        None,
        true,
        false,
    )
    .unwrap();
    assert_eq!(w.blocks[&RIGHT], state(45));
    assert_eq!(w.sounds, ["create:wrench_rotate"]);
    let (at, category, volume, pitch) = w.sound_params[0];
    assert_eq!(at, [11.5, 65.5, 10.5]);
    assert_eq!(category, api::SoundSource::Blocks);
    assert_eq!(volume, 0.25);
    assert!((0.625..1.875).contains(&pitch));
    load(&w);
    assert_eq!(lock().vessels[&id].cargo[1].state, STATES[42]);
    let h = std::f64::consts::FRAC_1_SQRT_2;
    lock().vessels.get_mut(&id).unwrap().body.orientation = [h, 0., h, 0.];
    disassemble_vessel(&mut w, id, None).unwrap();
    let (&pos, _) = w.blocks.iter().find(|&(_, &s)| s == state(57)).unwrap();
    tick(&mut w);
    spring::interact(&mut w, player(7), DIM, None, pos, None, true, false).unwrap();
    assert_eq!(w.blocks[&pos], state(58));
    assert_eq!(w.blocks[&RIGHT], state(46));
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    clear();
}

#[test]
fn unloaded_vessel_pauses_both_sides_and_active_pair_pulls_together_in_rapier() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    let (a, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    let (b, _) = assemble_at(&mut w, DIM, B, None).unwrap();
    load(&w);
    lock().vessels.get_mut(&b).unwrap().body.position[0] = 512.;
    for _ in 0..18 {
        tick(&mut w);
    }
    assert_eq!(lock().vessels[&a].pending_impulse, [0.; 3]);
    assert_eq!(lock().vessels[&b].pending_impulse, [0.; 3]);
    assert_eq!(lock().springs.len(), 1);
    lock().vessels.get_mut(&b).unwrap().body.position[0] = 19.;
    let level = w.level(DIM).unwrap();
    set_world_running(false);
    level_tick(&mut w, level);
    assert_eq!(lock().vessels[&a].body.velocity, [0.; 3]);
    set_world_running(true);
    level_tick(&mut w, level);
    assert!(lock().vessels[&a].body.velocity[0] > 0.);
    assert!(lock().vessels[&b].body.velocity[0] < 0.);
    clear();
}

#[test]
fn snap_after_sixteen_ticks_removes_the_world_and_moving_blocks_even_after_reload() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    let (a, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    lock().vessels.get_mut(&a).unwrap().body.position[0] = -20.;
    for _ in 0..15 {
        tick(&mut w);
    }
    assert_eq!(w.blocks[&RIGHT], state(44));
    w.refuse_save = true;
    tick(&mut w);
    assert_eq!(w.blocks[&RIGHT], state(44));
    assert_eq!(lock().vessels[&a].body.blocks.len(), 2);
    assert!(w.drops.is_empty());
    assert!(!w.sounds.iter().any(|s| s == "simulated:item.spring.boing"));
    w.refuse_save = false;
    let level = w.level(DIM).unwrap();
    level_tick(&mut w, level);
    assert_eq!(w.blocks[&RIGHT], state(0));
    assert_eq!(lock().vessels[&a].body.blocks.len(), 1);
    save(&w);
    load(&w);
    assert!(lock().springs.is_empty());
    assert_eq!(lock().vessels[&a].cargo.len(), 1);
    tick(&mut w);
    assert_eq!(w.drops.len(), 1);
    assert_eq!(
        w.sounds
            .iter()
            .filter(|s| s.as_str() == "simulated:item.spring.boing")
            .count(),
        1
    );
    assert_eq!(w.drops[0].0, [-19, 65, 10]);
    assert_eq!(
        w.drops[0].1.item(),
        api::__private::parts_installation::item_key(1)
    );
    assert_eq!(w.drops[0].1.count(), 1);
    clear();
}

#[test]
fn replacing_a_world_end_clears_its_partner_and_preserves_the_replacement() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    w.blocks.insert(LEFT, state(2));
    let level = w.level(DIM).unwrap();
    level_tick(&mut w, level);
    assert_eq!(w.blocks[&LEFT], state(2));
    assert_eq!(w.blocks[&RIGHT], state(0));
    assert!(w.drops.is_empty());
    load(&w);
    assert!(lock().springs.is_empty());
    clear();
}

#[test]
fn direct_attachment_keeps_a_rotated_grid_fixed_and_moves_with_it() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let (id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let grid_point = [0.5; 3];
    let (origin, point, velocity) = {
        let mut state = lock();
        let body = &mut state.vessels.get_mut(&id).unwrap().body;
        body.orientation = [h, 0., h, 0.];
        body.velocity = [1.25, -0.5, 2.0];
        body.angular_velocity = [0.35, -0.7, 0.2];
        (
            body.local_to_world([0.; 3]),
            body.local_to_world(grid_point),
            grid_point_velocity(body, grid_point),
        )
    };
    spring::interact(
        &mut w,
        player(7),
        DIM,
        Some(id),
        [0; 3],
        Some(Dir::South),
        false,
        false,
    )
    .unwrap();
    place(&mut w, B, Dir::West).unwrap();
    {
        let state = lock();
        let body = &state.vessels[&id].body;
        assert!(v_len(v_sub(body.local_to_world([0.; 3]), origin)) < 1e-9);
        assert!(v_len(v_sub(body.local_to_world(grid_point), point)) < 1e-9);
        assert!(v_len(v_sub(grid_point_velocity(body, grid_point), velocity)) < 1e-9);
        assert!(v_len(v_sub(body.velocity, [1.25, -0.5, 2.0])) > 1e-4);
        assert_eq!(state.vessels[&id].cargo[1].state, STATES[53]);
    }
    assert_eq!(w.blocks[&RIGHT], state(44));
    w.blocks.insert(B, state(0));
    tick(&mut w);
    {
        let state = lock();
        let body = &state.vessels[&id].body;
        assert!(v_len(v_sub(body.local_to_world([0.; 3]), origin)) < 1e-9);
        assert!(v_len(v_sub(body.local_to_world(grid_point), point)) < 1e-9);
        assert!(v_len(v_sub(grid_point_velocity(body, grid_point), velocity)) < 1e-9);
        assert!(v_len(v_sub(body.velocity, [1.25, -0.5, 2.0])) < 1e-9);
        assert_eq!(body.blocks.len(), 1);
    }
    assert_eq!(w.blocks[&RIGHT], state(0));
    clear();
}

#[test]
fn a_replaced_end_cannot_pull_an_unrelated_block_into_assembly() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    w.blocks.insert(LEFT, state(2));
    let (_, count) = assemble_at(&mut w, DIM, A, None).unwrap();
    assert_eq!(count, 1);
    assert_eq!(w.blocks[&LEFT], state(2));
    tick(&mut w);
    assert_eq!(w.blocks[&RIGHT], state(0));
    clear();
}

#[test]
fn malformed_dangling_and_duplicate_links_do_not_hide_a_valid_ship_or_double_its_spring() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    let (id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    let mut doc = saved(&w);
    let link = doc["springs"][0].clone();
    let mut dangling = link.clone();
    dangling["ends"][0]["vessel"] = serde_json::json!(999);
    let mut corrupt = link.clone();
    corrupt["size"] = serde_json::json!("unknown");
    doc["springs"] = serde_json::json!([corrupt, dangling, link, link]);
    *w.file.borrow_mut() = Some(serde_json::to_vec(&doc).unwrap());
    load(&w);
    assert_eq!(lock().vessels[&id].body.blocks.len(), 2);
    save(&w);
    assert_eq!(saved(&w)["springs"], serde_json::json!([link]));
    clear();
}

// Decode the actual payload bytes queued through PlayerRef for each simulated peer.
fn packets(w: &mut World) -> Vec<(u128, crate::spring::Update)> {
    w.sent
        .drain(..)
        .filter_map(|(uuid, bytes)| {
            match ServerMsg::decode(&bytes.0).expect("decodable server message") {
                ServerMsg::Spring(update) => Some((uuid, update)),
                _ => None,
            }
        })
        .collect()
}

#[test]
fn private_selection_tracks_its_support_and_survives_a_failed_confirmation() {
    use crate::spring::Update;
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    w.online = vec![player(7), player(8)];
    place(&mut w, A, Dir::East).unwrap();
    let selection = |w: &mut World| {
        let messages = packets(w);
        let [(7, Update::Select(Some(s)))] = &messages[..] else {
            panic!("{messages:?}")
        };
        assert_eq!(s.dimension, DIM);
        s.anchor
    };
    let first = selection(&mut w);
    assert_eq!(first.pos, LEFT);
    let (id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    let aboard = selection(&mut w);
    assert_eq!((aboard.vessel, aboard.pos), (Some(id), [1, 0, 0]));
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(selection(&mut w), first);
    w.refuse_save = true;
    assert!(place(&mut w, B, Dir::West).is_err());
    assert!(packets(&mut w).is_empty());
    w.refuse_save = false;
    place(&mut w, B, Dir::West).unwrap();
    let messages = packets(&mut w);
    assert!(matches!(
        messages.as_slice(),
        [
            (7, Update::Select(None)),
            (7, Update::Put { .. }),
            (8, Update::Put { .. })
        ]
    ));
    assert_eq!(messages[1].1, messages[2].1);
    clear();
}

#[test]
fn late_join_follows_only_committed_spring_edits_through_lift_land_and_break() {
    use crate::spring::Update;
    use aeronautics_physics::spring::Size;
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    let (id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    load(&w);
    w.online = vec![player(8)];
    player_logged_in(&mut w, 8);
    let messages = packets(&mut w);
    let [(8, Update::Reset), (8, Update::Put { coil, .. })] = &messages[..] else {
        panic!("{messages:?}")
    };
    assert_eq!(coil.ends[0].vessel, Some(id));
    assert_eq!(coil.ends[1].pos, RIGHT);
    tick(&mut w);
    assert!(packets(&mut w).is_empty());
    spring::interact(&mut w, player(8), DIM, None, RIGHT, None, false, false).unwrap();
    spring::interact(&mut w, player(8), DIM, None, RIGHT, None, true, false).unwrap();
    let edits = packets(&mut w);
    let [
        (8, Update::Put { coil: longer, .. }),
        (8, Update::Put { coil: larger, .. }),
    ] = &edits[..]
    else {
        panic!("{edits:?}")
    };
    assert_eq!((longer.length, longer.size), (5.25, Size::Medium));
    assert_eq!((larger.length, larger.size), (5.25, Size::Large));
    w.refuse_save = true;
    assert!(disassemble_vessel(&mut w, id, None).is_err());
    assert!(packets(&mut w).is_empty());
    w.refuse_save = false;
    disassemble_vessel(&mut w, id, None).unwrap();
    let updates = packets(&mut w);
    let [
        (
            8,
            Update::Put {
                previous,
                coil: landed,
                ..
            },
        ),
    ] = &updates[..]
    else {
        panic!("{updates:?}")
    };
    assert_eq!(*previous, coil.ends[0]);
    assert_eq!((landed.ends[0].vessel, landed.ends[0].pos), (None, LEFT));
    let (new_id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    let updates = packets(&mut w);
    let [
        (
            8,
            Update::Put {
                previous,
                coil: moved,
                ..
            },
        ),
    ] = &updates[..]
    else {
        panic!("{updates:?}")
    };
    assert_eq!(*previous, landed.ends[0]);
    assert_eq!(moved.ends[0].vessel, Some(new_id));
    w.blocks.insert(RIGHT, state(2));
    tick(&mut w);
    assert_eq!(
        packets(&mut w),
        vec![(
            8,
            Update::Remove {
                dimension: DIM.into(),
                first: moved.ends[0]
            }
        )]
    );
    clear();
}
