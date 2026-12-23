//! Exercise real state transfers and the player journal on the shared server fixture.
use super::*;
use crate::rope::Update;

const A: Pos = [10, 65, 10];
const B: Pos = [16, 65, 10];
const C: Pos = [20, 65, 10];

fn player(uuid: u128) -> PlayerRef {
    api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), uuid as u32),
        uuid,
    )
}

fn setup() -> World {
    let world = World {
        blocks: [(A, state(59)), (B, state(60)), (C, state(61))].into(),
        held: ItemStack::new(api::__private::parts_installation::item_key(2), 2),
        ..Default::default()
    };
    load(&world);
    world
}

fn attach(w: &mut World, p: Pos) -> Result<Text, Text> {
    rope::interact(w, player(7), DIM, None, p, false)
}
fn pair(w: &mut World) {
    attach(w, B).unwrap();
    attach(w, A).unwrap();
}
fn tick(w: &mut World, rpm: f32) {
    let level = w.level(DIM).unwrap();
    rope::tick_with_inputs(
        w,
        level,
        DIM,
        -64,
        384,
        |_, _| unreachable!(),
        |dim, pos, axis| {
            assert_eq!((dim, pos, axis), (DIM, A, Axis::X));
            rpm
        },
    );
}
fn packets(w: &mut World) -> Vec<(u128, Update)> {
    w.sent
        .drain(..)
        .filter_map(|(uuid, bytes)| match ServerMsg::decode(&bytes.0).unwrap() {
            ServerMsg::Rope(update) => Some((uuid, update)),
            _ => None,
        })
        .collect()
}

#[test]
fn coupling_from_either_end_uses_the_winch_and_persists_signed_motion() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    assert_eq!(lock().ropes[0].ends[0].anchor.pos, A);
    let initial = 6.1875;
    assert_eq!(lock().ropes[0].length, initial);
    tick(&mut w, -64.);
    assert_eq!(lock().ropes[0].length, initial - 0.125);
    tick(&mut w, 128.);
    save(&w);
    load(&w);
    assert_eq!(lock().ropes[0].length, initial + 0.125);
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    clear();
}

#[test]
fn overloaded_winch_creaks_at_its_socket_and_can_still_pay_out() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    // At exactly 25% stretch the winch is still allowed to wind in.
    lock().ropes[0].length = 4.95;
    tick(&mut w, -64.);
    assert!(w.sounds.is_empty());
    let stalled = 4.825;
    for _ in 0..100 {
        tick(&mut w, -64.);
    }
    assert_eq!(lock().ropes[0].length, stalled);
    assert_eq!(w.sounds, ["simulated:block.rope_winch.stretch"]);
    let (at, source, volume, pitch) = w.sound_params[0];
    assert_eq!(at, [10.5, 65.5, 10.5]);
    assert_eq!(source, api::SoundSource::Blocks);
    assert_eq!(volume, 0.1);
    assert!((0.8..=1.).contains(&pitch));
    for _ in 100..=300 {
        tick(&mut w, -64.);
    }
    assert!(w.sounds.len() >= 2);
    tick(&mut w, 128.);
    assert_eq!(lock().ropes[0].length, stalled + 0.25);
    let count = w.sounds.len();
    for _ in 0..305 {
        tick(&mut w, 0.);
    }
    assert_eq!(w.sounds.len(), count);
    clear();
}

#[test]
fn terrain_redirects_the_load_and_stalls_a_winch_until_the_support_is_removed() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    let (id, _) = assemble_at(&mut w, DIM, B, None).unwrap();
    w.online = vec![player(8)];
    let level = w.level(DIM).unwrap();
    let support = [13, 65, 10];
    w.blocks.insert(support, state(1));
    w.clip = Some(support);
    // 6.1875 direct, just over 6.34 around the full cube. Only the
    // routed length exceeds the 25% stall threshold for a 5-block line.
    lock().ropes[0].length = 5.;
    let solve = |w: &mut World| {
        rope::tick_with_inputs(
            w,
            level,
            DIM,
            -64,
            384,
            |_, _| unreachable!(),
            |_, _, _| -64.,
        )
    };
    let cables = solve(&mut w);
    assert_eq!(cables.len(), 1);
    let cable = cables[0];
    assert_eq!(cable.bodies, [None, Some(id)]);
    assert_eq!(cable.points[0], [14.125, 66.125, 10.5]);
    let fixed = 2.375_f64.hypot(0.625) + 1.25;
    assert!((cable.length - (5. - fixed)).abs() < 1e-8);
    assert_eq!(cable.previous_length, cable.length);
    assert_eq!(lock().ropes[0].length, 5.);
    assert!(matches!(&packets(&mut w)[..],[(8,Update::Put{link,..})] if link.guides.len()==2));
    solve(&mut w);
    assert!(packets(&mut w).is_empty());
    w.clip = None;
    w.blocks.remove(&support);
    let direct = solve(&mut w)[0];
    assert_eq!(direct.points[0], [10.5, 65.5, 10.5]);
    assert_eq!((direct.previous_length, direct.length), (5., 4.875));
    assert!(matches!(&packets(&mut w)[..],[(8,Update::Put{link,..})] if link.guides.is_empty()));
    clear();
}

#[test]
fn survival_attach_and_shear_are_atomic_with_the_world_save() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    w.online = vec![player(7), player(8)];
    attach(&mut w, A).unwrap();
    assert!(matches!(
        &packets(&mut w)[..],
        [(7, Update::Select(Some(_)))]
    ));
    w.refuse_save = true;
    assert!(attach(&mut w, B).is_err());
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    assert!(lock().ropes.is_empty());
    assert!(packets(&mut w).is_empty());
    w.refuse_save = false;
    attach(&mut w, B).unwrap();
    assert!(matches!(
        &packets(&mut w)[..],
        [
            (7, Update::Select(None)),
            (7, Update::Put { .. }),
            (8, Update::Put { .. })
        ]
    ));
    w.refuse_save = true;
    assert!(rope::interact(&mut w, player(7), DIM, None, B, true).is_err());
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    assert_eq!(lock().ropes.len(), 1);
    assert!(packets(&mut w).is_empty());
    w.refuse_save = false;
    rope::interact(&mut w, player(7), DIM, None, B, true).unwrap();
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    assert!(rope::interact(&mut w, player(7), DIM, None, A, true).is_err());
    assert_eq!((w.blocks[&A], w.blocks[&B]), (state(59), state(60)));
    load(&w);
    assert!(lock().ropes.is_empty());
    clear();
}

#[test]
fn private_selection_rechecks_the_first_holder_before_spending_a_coupling() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    attach(&mut w, A).unwrap();
    rope::interact(&mut w, player(8), DIM, None, A, false).unwrap();
    attach(&mut w, B).unwrap();
    assert!(rope::interact(&mut w, player(8), DIM, None, C, false).is_err());
    assert!(attach(&mut w, B).is_err());
    assert_eq!(lock().ropes.len(), 1);
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    assert!(rope::cancel(&mut w, 8));
    attach(&mut w, C).unwrap();
    player_logged_out(&mut w, 7);
    assert!(lock().rope_start.is_empty());
    clear();
}

#[test]
fn reject_self_two_winches_and_exact_range_but_allow_two_connectors_in_creative() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    w.creative = true;
    w.deny_build = true;
    assert!(attach(&mut w, A).is_err());
    assert!(lock().rope_start.is_empty());
    w.deny_build = false;
    w.blocks.insert(C, state(59));
    attach(&mut w, A).unwrap();
    assert!(attach(&mut w, A).is_err());
    assert!(attach(&mut w, C).is_err());
    assert!(rope::cancel(&mut w, 7));
    w.blocks.insert(C, state(60));
    let far = [56, 65, 10];
    w.blocks.insert(far, state(60));
    attach(&mut w, B).unwrap();
    assert!(attach(&mut w, far).is_err());
    attach(&mut w, C).unwrap();
    tick(&mut w, 256.);
    assert_eq!(lock().ropes[0].length, 4.);
    rope::interact(&mut w, player(7), DIM, None, C, true).unwrap();
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    clear();
}

#[test]
fn lift_and_landing_only_publish_after_commit_and_a_late_join_reconstructs_the_link() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    w.online = vec![player(8)];
    w.refuse_save = true;
    assert!(assemble_at(&mut w, DIM, A, None).is_err());
    assert!(packets(&mut w).is_empty());
    assert_eq!(lock().ropes[0].ends[0].anchor.vessel, None);
    w.refuse_save = false;
    let (id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    let moved = lock().ropes[0].clone();
    assert_eq!(moved.ends[0].anchor.vessel, Some(id));
    let messages = packets(&mut w);
    assert!(
        matches!(&messages[..],[(8,Update::Put{previous,link})] if previous.pos==A && link==&moved)
    );
    load(&w);
    player_logged_in(&mut w, 8);
    assert!(
        matches!(&packets(&mut w)[..],[(8,Update::Reset),(8,Update::Put{link,..})] if link==&moved)
    );
    w.refuse_save = true;
    assert!(disassemble_vessel(&mut w, id, None).is_err());
    assert!(packets(&mut w).is_empty());
    assert_eq!(lock().ropes[0], moved);
    w.refuse_save = false;
    let h = std::f64::consts::FRAC_1_SQRT_2;
    lock().vessels.get_mut(&id).unwrap().body.orientation = [h, 0., h, 0.];
    disassemble_vessel(&mut w, id, None).unwrap();
    assert!(
        matches!(&packets(&mut w)[..],[(8,Update::Put{previous,link})] if previous.vessel==Some(id) && link.ends[0].anchor.vessel.is_none())
    );
    let pos = lock().ropes[0].ends[0].anchor.pos;
    assert_eq!(w.blocks[&pos], state(62));
    let level = w.level(DIM).unwrap();
    rope::tick_with_inputs(
        &mut w,
        level,
        DIM,
        -64,
        384,
        |_, _| unreachable!(),
        |_, _, axis| {
            assert_eq!(axis, Axis::Z);
            64.
        },
    );
    assert_eq!(lock().ropes[0].length, moved.length + 0.125);
    clear();
}

#[test]
fn either_grid_lifts_with_its_mount_without_collecting_the_far_holder_or_side_blocks() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let base = [10, 64, 10];
    let wall = [17, 65, 10];
    let side = [10, 65, 11];
    for (seed, other) in [(base, B), (A, wall)] {
        let mut w = setup();
        for pos in [base, wall, side] {
            w.blocks.insert(pos, state(1));
        }
        pair(&mut w);
        let (a, count) = assemble_at(&mut w, DIM, seed, None).unwrap();
        assert_eq!(count, 2);
        assert_eq!((w.blocks[&base], w.blocks[&A]), (state(0), state(0)));
        assert_eq!((w.blocks[&side], w.blocks[&B]), (state(1), state(60)));
        let (b, count) = assemble_at(&mut w, DIM, other, None).unwrap();
        assert_eq!(count, 2);
        assert_eq!((w.blocks[&wall], w.blocks[&B]), (state(0), state(0)));
        assert_eq!(
            lock().ropes[0].ends.map(|end| end.anchor.vessel),
            [Some(a), Some(b)]
        );
        clear();
    }
}

#[test]
fn mounted_winch_follows_the_current_shaft_on_reload_reversal_and_stop() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let motor = [9, 65, 10];
    w.blocks.insert(motor, state(9));
    let mut data = Compound::new();
    data.insert("ScrollValue".into(), Tag::Int(-64));
    w.contents.insert(motor, data);
    lock().glued_boxes.insert(DIM.into(), vec![[motor, A]]);
    pair(&mut w);
    let (id, count) = assemble_at(&mut w, DIM, motor, None).unwrap();
    assert_eq!(count, 2);
    load(&w);
    let level = w.level(DIM).unwrap();
    let initial = lock().ropes[0].length;
    // The saved motor must turn the drum on the first tick, even though
    // the previous world's transient network was discarded on load.
    level_tick(&mut w, level);
    assert_eq!(lock().ropes[0].length, initial - 0.125);
    assert!(lock().vessels[&id].body.velocity[0] > 0.);
    for (rpm, expected) in [(128, initial + 0.125), (0, initial + 0.125)] {
        {
            let mut s = lock();
            let motor = s
                .vessels
                .get_mut(&id)
                .unwrap()
                .body
                .blocks
                .iter_mut()
                .find(|b| b.id == "create:creative_motor")
                .unwrap();
            motor.machine.as_mut().unwrap().target = Some(rpm);
        }
        level_tick(&mut w, level);
        assert_eq!(
            lock().vessels[&id].body.onboard.solution.speeds[&[1, 0, 0]],
            rpm as f32
        );
        assert_eq!(lock().ropes[0].length, expected);
    }
    clear();
}

#[test]
fn suspended_pair_resumes_and_pulls_two_vessels_in_rapier() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    attach(&mut w, A).unwrap();
    let (a, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    assert_eq!(lock().rope_start[&7].holder.anchor.vessel, Some(a));
    let (b, _) = assemble_at(&mut w, DIM, B, None).unwrap();
    rope::interact(&mut w, player(7), DIM, Some(b), [0; 3], false).unwrap();
    load(&w);
    lock().vessels.get_mut(&b).unwrap().body.position[0] = 512.;
    tick(&mut w, -128.);
    assert_eq!(lock().vessels[&a].pending_impulse, [0.; 3]);
    assert_eq!(lock().ropes.len(), 1);
    lock().vessels.get_mut(&b).unwrap().body.position[0] = 18.;
    let level = w.level(DIM).unwrap();
    level_tick(&mut w, level);
    assert!(lock().vessels[&a].body.velocity[0] > 0.);
    assert!(lock().vessels[&b].body.velocity[0] < 0.);
    clear();
}

#[test]
fn breaking_both_holders_only_drops_one_coupling_and_never_replays_after_load() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    w.online = vec![player(8)];
    w.blocks.insert(A, state(1));
    w.blocks.remove(&B);
    w.refuse_save = true;
    tick(&mut w, 0.);
    assert!(w.drops.is_empty());
    assert!(packets(&mut w).is_empty());
    assert_eq!(lock().ropes.len(), 1);
    w.refuse_save = false;
    tick(&mut w, 0.);
    load(&w);
    tick(&mut w, 0.);
    assert!(lock().ropes.is_empty());
    assert_eq!(w.drops.len(), 1);
    assert_eq!(w.drops[0].1.count(), 1);
    assert_eq!(
        w.drops[0].1.item(),
        api::__private::parts_installation::item_key(2)
    );
    assert!(matches!(&packets(&mut w)[..], [(8, Update::Remove { .. })]));
    clear();
}

#[test]
fn bad_and_duplicate_rope_rows_do_not_disable_vessel_saves() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    pair(&mut w);
    let (id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    let mut saved: serde_json::Value =
        serde_json::from_slice(w.file.borrow().as_ref().unwrap()).unwrap();
    let ok = saved["ropes"][0].clone();
    let mut invalid = ok.clone();
    invalid["length"] = serde_json::json!(-1);
    saved["ropes"] = serde_json::json!([null, invalid, ok, ok]);
    *w.file.borrow_mut() = Some(serde_json::to_vec(&saved).unwrap());
    load(&w);
    assert!(lock().loaded);
    assert_eq!(lock().ropes.len(), 1);
    assert!(lock().vessels.contains_key(&id));
    clear();
}
