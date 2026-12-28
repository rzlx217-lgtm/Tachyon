use super::*;
use crate::plunger::{Shot, Tether, Update};

const EYE: Vec3 = [10.5, 65.75, 10.5];
const A: Pos = [10, 65, 14];
const B: Pos = [10, 65, 6];
const UUID: u128 = u128::MAX - 12;
fn player(uuid: u128) -> PlayerRef {
    api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), uuid as u32),
        uuid,
    )
}
fn world() -> World {
    let w = World {
        online: vec![player(UUID)],
        feet: Some([10.5, 64.13, 10.5]),
        blocks: [(A, state(1)), (B, state(1))].into(),
        held: ItemStack::new(api::__private::parts_installation::item_key(3), 1),
        ..Default::default()
    };
    load(&w);
    w
}
fn fire(w: &mut World, tick: i64, dir: f64) {
    w.clock = Some(tick);
    plunger::fire(w, player(UUID), EYE, [0., 0., dir]);
}
fn tick(w: &mut World, n: usize) {
    let level = w.level(DIM).unwrap();
    for _ in 0..n {
        plunger::tick(w, level, DIM, -64, 384);
    }
}
fn pair(w: &mut World) {
    fire(w, 10, 1.);
    tick(w, 4);
    fire(w, 14, -1.);
    tick(w, 4);
}
fn current() -> Tether {
    lock().plungers[0].tether.clone()
}
fn packets(w: &mut World) -> Vec<Update> {
    w.sent
        .drain(..)
        .filter_map(|(_, b)| match ServerMsg::decode(&b.0).unwrap() {
            ServerMsg::Plunger(u) => Some(u),
            _ => None,
        })
        .collect()
}

#[test]
fn launcher_plays_each_action_once_and_projects_moving_hits_to_world_space() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = world();
    fire(&mut w, 10, 1.);
    fire(&mut w, 10, 1.);
    fire(&mut w, 13, -1.);
    assert_eq!(w.sounds, ["simulated:item.plunger_launcher.fwoomp"]);
    assert_eq!(w.sound_params[0], (EYE, SoundSource::Players, 1., 1.));
    tick(&mut w, 5);
    assert_eq!(w.sounds[1..], ["simulated:block.plunger.place"]);
    let tip = current().first.tip();
    assert_eq!(w.sound_params[1].0, tip);
    w.blocks.remove(&A);
    tick(&mut w, 3);
    assert_eq!(w.sounds[2..], ["simulated:item.plunger_launcher.release"]);
    assert_eq!(w.sound_params[2].0, tip);
    clear();

    let mut w = world();
    let (id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    fire(&mut w, 10, 1.);
    tick(&mut w, 5);
    let local = current().first.tip();
    let world = lock().vessels[&id].body.local_to_world(local);
    assert_ne!(world, local);
    assert_eq!(w.sounds.last().unwrap(), "simulated:block.plunger.place");
    assert_eq!(w.sound_params.last().unwrap().0, world);
    clear();
}

#[test]
fn duplicate_use_and_both_cooldowns_cost_exactly_one_use_per_shot() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = world();
    fire(&mut w, 10, 1.);
    fire(&mut w, 10, 1.);
    fire(&mut w, 13, -1.);
    assert_eq!(w.held.as_ref().unwrap().damage(), 1);
    assert_eq!(packets(&mut w).len(), 1);
    tick(&mut w, 4);
    fire(&mut w, 14, -1.);
    fire(&mut w, 29, 1.);
    assert_eq!(w.held.as_ref().unwrap().damage(), 2);
    tick(&mut w, 4);
    let t = current();
    assert!(
        matches!(t.first,Shot::Stuck{support,..} if support.pos==A && support.facing==Facing::North)
    );
    assert!(
        matches!(t.second,Some(Shot::Stuck{support,..}) if support.pos==B && support.facing==Facing::South)
    );
    fire(&mut w, 30, 1.);
    assert_eq!(lock().plungers.len(), 2);
    w.held = None;
    tick(&mut w, 1);
    assert_eq!(lock().plungers.len(), 1);
    assert_eq!(current(), t);
    clear();
}

#[test]
fn creative_preserves_durability_and_the_hundredth_survival_shot_breaks_the_tool() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = world();
    w.held.as_mut().unwrap().set_damage(99);
    w.creative = true;
    fire(&mut w, 10, 1.);
    assert_eq!(w.held.as_ref().unwrap().damage(), 99);
    w.creative = false;
    fire(&mut w, 14, -1.);
    assert!(w.held.is_none());
    tick(&mut w, 4);
    assert!(matches!(current().second, Some(Shot::Stuck { .. })));
    clear();
}

#[test]
fn worn_tanks_pay_once_per_valid_shot_and_failed_air_updates_cancel_the_shot() {
    use create_kinetics::rules::backtank;
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for key in [15, 16] {
        let mut w = world();
        let mut tank = ItemStack::of(api::__private::parts_installation::item_key(key));
        tank.set_components(Compound::from([
            (backtank::COMPONENT.into(), Tag::Int(10)),
            ("minecraft:custom_name".into(), Tag::String("Diver".into())),
        ]))
        .unwrap();
        w.chest = Some(tank.clone());
        let air = |w: &World| {
            let patch = w.chest.as_ref().unwrap().components().unwrap().as_nbt();
            assert_eq!(
                patch.get(&"minecraft:custom_name".into()),
                Some(&Tag::String("Diver".into()))
            );
            patch.get(&backtank::COMPONENT.into()).unwrap().clone()
        };
        w.refuse_chest = true;
        fire(&mut w, 10, 1.);
        assert_eq!(w.chest.as_ref(), Some(&tank));
        assert!(lock().plungers.is_empty());
        w.refuse_chest = false;
        fire(&mut w, 10, 1.);
        fire(&mut w, 11, 1.);
        assert_eq!(air(&w), Tag::Int(1));
        fire(&mut w, 14, -1.);
        assert_eq!(air(&w), Tag::Int(0));
        assert_eq!(w.held.as_ref().unwrap().damage(), 0);
        fire(&mut w, 30, 1.);
        assert_eq!(w.held.as_ref().unwrap().damage(), 1);
        clear();
    }
}

#[test]
fn nearest_support_respects_slab_height_and_releases_when_mined() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = world();
    w.blocks.insert([10, 65, 13], state(21));
    fire(&mut w, 10, 1.);
    tick(&mut w, 4);
    assert!(matches!(current().first,Shot::Stuck{support,..} if support.pos==A));
    w.blocks.remove(&A);
    tick(&mut w, 3);
    assert!(matches!(current().first,Shot::Flight{velocity,..} if velocity[1]<0.));
    w.feet = Some([85., 64., 10.]);
    tick(&mut w, 1);
    assert!(lock().plungers.is_empty());
    clear();
}

#[test]
fn late_join_after_reload_and_owner_specific_cleanup() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = world();
    pair(&mut w);
    let t = current();
    save(&w);
    load(&w);
    packets(&mut w);
    w.online.push(player(2));
    player_logged_in(&mut w, 2);
    let messages = packets(&mut w);
    let [Update::Reset, Update::Put(restored)] = messages.as_slice() else {
        panic!("{messages:?}")
    };
    assert_eq!((restored.id, restored.dimension.as_str()), (t.id, DIM));
    for (before, after) in [
        (t.first, restored.first),
        (t.second.unwrap(), restored.second.unwrap()),
    ] {
        let (Shot::Stuck { support: a, .. }, Shot::Stuck { support: b, .. }) = (before, after)
        else {
            panic!()
        };
        assert_eq!(a, b);
        assert!(v_len(v_sub(before.socket(), after.socket())) < 1e-10);
    }
    plunger::fire(&mut w, player(2), EYE, [0., 0., 1.]);
    assert_eq!(lock().plungers.len(), 2);
    plunger::release(&mut w, UUID);
    assert_ne!(current().id, t.id);
    player_logged_out(&mut w, 2);
    assert!(lock().plungers.is_empty());
    clear();
}

#[test]
fn transactional_lift_tows_the_vessel_then_rotates_the_socket_on_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = world();
    pair(&mut w);
    let t = current();
    packets(&mut w);
    w.refuse_save = true;
    assert!(assemble_at(&mut w, DIM, A, None).is_err());
    assert!(packets(&mut w).is_empty());
    assert_eq!(current(), t);
    w.refuse_save = false;
    let (id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    assert!(matches!(current().first,Shot::Stuck{support,..} if support.vessel==Some(id)));
    tick(&mut w, 1);
    assert!(lock().vessels[&id].pending_impulse[2] < 0.);
    let h = std::f64::consts::FRAC_1_SQRT_2;
    lock().vessels.get_mut(&id).unwrap().body.orientation = [h, 0., h, 0.];
    disassemble_vessel(&mut w, id, None).unwrap();
    let Shot::Stuck { support, offset } = current().first else {
        panic!()
    };
    assert_eq!(support.vessel, None);
    assert_eq!(support.facing.unit()[0].abs(), 1.);
    assert_eq!(offset[0], support.facing.unit()[0] * 0.5);
    clear();
}

#[test]
fn moving_support_is_hit_before_the_wall_and_unloaded_pairs_pause() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = world();
    let (id, _) = assemble_at(&mut w, DIM, A, None).unwrap();
    w.blocks.insert([10, 65, 15], state(1));
    pair(&mut w);
    let t = current();
    assert!(matches!(t.first,Shot::Stuck{support,..} if support.vessel==Some(id)));
    {
        let mut s = lock();
        let v = s.vessels.get_mut(&id).unwrap();
        v.body.position[0] = 520.;
        v.pending_impulse = [0.; 3];
    }
    tick(&mut w, 1);
    assert_eq!(current(), t);
    assert_eq!(lock().vessels[&id].pending_impulse, [0.; 3]);
    lock().vessels.get_mut(&id).unwrap().body.position[0] = 100.;
    tick(&mut w, 1);
    assert!(lock().plungers.is_empty());
    clear();
}
