use super::*;
use crate::interact::VesselHit;
use aeronautics_physics::aviate::HUB;

const BLADE: &str = "create_aviate:wooden_propeller_blade";
const ENGINE: &str = "create_aviate:inline_engine";
const FUEL: &str = "create_aviate:octanated_lava_bucket";
const FILTER: &str = "create_aviate:oil_filter";
const RATCHET: &str = "create_aviate:ratchet_wrench";
const STARTER: &str = "create_aviate:redstone_starter";
const PISTON: &str = "create_aviate:engine_piston";
const DIESEL_PISTON: &str = "createdieselgenerators:engine_piston";
const HOSE: &str = "create_aviate:fuel_hose";

#[test]
fn ratchet_keeps_unloaded_hoses_but_clears_loaded_orphans_without_a_refund() {
    use aviate::hose::{Kind, connect};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for (x, unloaded) in [(512, true), (511, false)] {
        let (mut w, p, level, _) = fixture(ENGINE, RATCHET);
        let pos = [508, 64, 5];
        let mut engine = Compound::from([("EngineManifold".into(), Tag::Byte(1))]);
        assert!(connect(
            (&mut engine, pos, Kind::Engine, 7),
            (&mut Compound::new(), [x, 64, 5], Kind::Radiator, 1)
        ));
        w.blocks.insert(pos, state(169));
        w.contents.insert(pos, engine);
        w.feet = Some([508., 64., 5.]);
        assert!(aviate::ground(&mut w, p, level, pos, ENGINE, RATCHET, true));
        assert_eq!(
            aviate::hose::link(&w.contents[&pos], pos, 7).is_some(),
            unloaded
        );
        assert!(w.returned.is_empty());
        clear();
    }
}

#[test]
fn breaking_a_hook_unlinks_both_peers_and_returns_each_survival_hose_once() {
    use aviate::hose::{Kind, connect};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for creative in [false, true] {
        let (mut w, p, _, pos) = fixture(ENGINE, HOSE);
        w.actor = Some(p);
        w.creative = creative;
        let hook = [4, 64, 5];
        let rad = [7, 64, 5];
        let mut engine = Compound::from([
            ("EngineManifold".into(), Tag::Byte(1)),
            ("EngineRadiators".into(), Tag::Int(1)),
        ]);
        let mut middle = Compound::new();
        let mut radiator = Compound::new();
        assert!(connect(
            (&mut engine, pos, Kind::Engine, 7),
            (&mut middle, hook, Kind::Hook, 1)
        ));
        assert!(connect(
            (&mut middle, hook, Kind::Hook, 0),
            (&mut radiator, rad, Kind::Radiator, 1)
        ));
        w.blocks.insert(rad, state(172));
        w.contents.extend([(pos, engine), (rad, radiator)]);
        let mut event = api::PlayerDestroyedBlockEvent {
            pos: hook,
            state: state(174),
            block_entity: Some(middle),
        };
        for _ in 0..2 {
            api::Hooks::player_destroyed_block(&crate::Mod, &mut w, &mut event);
        }
        assert_eq!(aviate::hose::link(&w.contents[&pos], pos, 7), None);
        assert_eq!(aviate::hose::link(&w.contents[&rad], rad, 1), None);
        assert!(!w.contents[&pos].contains_key(&"EngineRadiators".into()));
        assert_eq!(w.drops.len(), if creative { 0 } else { 2 });
        assert!(
            w.drops.iter().all(|(at, stack)| *at == hook
                && stack.item().id(&w) == HOSE
                && stack.count() == 1)
        );
        clear();
    }
}

#[test]
fn hose_broken_with_its_far_end_unloaded_is_returned_once_when_it_loads() {
    use aviate::hose::{Kind, connect};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    // Survival settles on the level tick, Creative unlinks for free, and a
    // ratchet click that beats the tick still finds the refund.
    for (creative, ratchet) in [(false, false), (true, false), (false, true)] {
        let (mut w, p, level, _) = fixture(ENGINE, RATCHET);
        w.actor = Some(p);
        w.creative = creative;
        let origin = [508, 64, 5];
        let far = [512, 64, 5];
        let mut hook = Compound::new();
        let mut radiator = Compound::new();
        assert!(connect(
            (&mut hook, origin, Kind::Hook, 0),
            (&mut radiator, far, Kind::Radiator, 1)
        ));
        w.blocks.insert(far, state(172));
        w.contents.insert(far, radiator.clone());
        let mut event = api::PlayerDestroyedBlockEvent {
            pos: origin,
            state: state(174),
            block_entity: Some(hook),
        };
        for _ in 0..2 {
            api::Hooks::player_destroyed_block(&crate::Mod, &mut w, &mut event);
        }
        clear();
        load(&w);
        level_tick(&mut w, level);
        assert_eq!(w.contents[&far], radiator);
        assert!(w.drops.is_empty());
        w.all_loaded = true;
        w.refuse_save = true;
        level_tick(&mut w, level);
        assert_eq!(w.contents[&far], radiator);
        assert!(w.drops.is_empty());
        w.refuse_save = false;
        if ratchet {
            w.feet = Some([512., 64., 5.]);
            assert!(aviate::ground(
                &mut w,
                p,
                level,
                far,
                "create_aviate:radiator",
                RATCHET,
                true
            ));
        } else {
            level_tick(&mut w, level);
        }
        assert_eq!(aviate::hose::link(&w.contents[&far], far, 1), None);
        // A reload plus another break of the same stale record pays nothing.
        clear();
        load(&w);
        level_tick(&mut w, level);
        api::Hooks::player_destroyed_block(&crate::Mod, &mut w, &mut event);
        level_tick(&mut w, level);
        assert_eq!(w.drops.len(), usize::from(!creative));
        assert!(
            w.drops
                .iter()
                .all(|(at, stack)| *at == far && stack.item().id(&w) == HOSE && stack.count() == 1)
        );
        assert!(w.returned.is_empty());
        clear();
    }
}

#[test]
fn queued_hose_return_is_dropped_when_the_far_end_no_longer_points_back() {
    use aviate::hose::{Kind, connect};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, _) = fixture(ENGINE, RATCHET);
    w.actor = Some(p);
    let origin = [508, 64, 5];
    let far = [512, 64, 5];
    let mut hook = Compound::new();
    assert!(connect(
        (&mut hook, origin, Kind::Hook, 0),
        (&mut Compound::new(), far, Kind::Radiator, 1)
    ));
    // The far end was rewired elsewhere: the broken block held a stale copy.
    let elsewhere = Compound::from([("TachyonHose1".into(), Tag::IntArray(vec![3, 0, 0, 0]))]);
    w.blocks.insert(far, state(172));
    w.contents.insert(far, elsewhere.clone());
    let mut event = api::PlayerDestroyedBlockEvent {
        pos: origin,
        state: state(174),
        block_entity: Some(hook),
    };
    api::Hooks::player_destroyed_block(&crate::Mod, &mut w, &mut event);
    w.all_loaded = true;
    level_tick(&mut w, level);
    assert_eq!(w.contents[&far], elsewhere);
    assert!(w.drops.is_empty());
    assert!(lock().hose_returns.is_empty());
    clear();
}

#[test]
fn ratchet_removing_a_connected_manifold_rolls_back_both_refunds_and_the_peer() {
    use aviate::hose::{Kind, connect};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, pos) = fixture(ENGINE, RATCHET);
    let rad = [7, 64, 5];
    let mut engine = Compound::from([
        ("EngineManifold".into(), Tag::Byte(1)),
        ("EngineOil".into(), Tag::Compound(Compound::new())),
    ]);
    let mut radiator = Compound::new();
    assert!(connect(
        (&mut engine, pos, Kind::Engine, 7),
        (&mut radiator, rad, Kind::Radiator, 1)
    ));
    w.blocks.insert(rad, state(172));
    w.contents.extend([(pos, engine), (rad, radiator)]);
    let before = w.contents.clone();
    w.refuse_service = true;
    assert!(aviate::ground(
        &mut w, p, level, pos, ENGINE, RATCHET, false
    ));
    assert_eq!(w.contents, before);
    assert!(w.returned.is_empty());
    w.refuse_service = false;
    assert!(aviate::ground(
        &mut w, p, level, pos, ENGINE, RATCHET, false
    ));
    assert_eq!(
        w.returned
            .iter()
            .map(|s| s.item().id(&w))
            .collect::<Vec<_>>(),
        ["create_aviate:cooling_manifold", HOSE]
    );
    assert!(aviate::hose::link(&w.contents[&rad], rad, 1).is_none());
    assert!(aviate::hose::link(&w.contents[&pos], pos, 7).is_none());
    clear();
}

#[test]
fn hose_hook_aboard_rolls_back_failed_save_and_keeps_its_two_links_on_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, _, pos) = fixture(ENGINE, HOSE);
    w.feet = Some([4.5, 63., 5.5]);
    let hook = [4, 64, 5];
    let radiator = [5, 64, 5];
    w.blocks
        .extend([(hook, state(174)), (radiator, state(172))]);
    w.contents
        .extend([(hook, Compound::new()), (radiator, Compound::new())]);
    w.contents
        .get_mut(&pos)
        .unwrap()
        .insert("EngineManifold".into(), Tag::Byte(1));
    lock().glued_boxes.insert(DIM.into(), vec![[pos, radiator]]);
    let (id, n) = assemble_at(&mut w, DIM, pos, None).unwrap();
    assert_eq!(n, 3);
    let click = |w: &mut World, local: Pos| {
        let hit = {
            let s = lock();
            let v = &s.vessels[&id];
            let index = v.body.blocks.iter().position(|b| b.local == local).unwrap();
            VesselHit {
                local,
                block_index: index,
                ..hit_at_origin(id, &v.body.blocks[index].id)
            }
        };
        assert!(aviate::onboard(w, p, DIM, &hit, HOSE, false));
    };
    w.held = ItemStack::new(item_stack(&w, HOSE).item(), 2);
    click(&mut w, [0; 3]);
    let selected = w.held.clone();
    w.refuse_save = true;
    click(&mut w, [1, 0, 0]);
    assert_eq!(w.held, selected);
    w.refuse_save = false;
    click(&mut w, [1, 0, 0]);
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    click(&mut w, [1, 0, 0]);
    click(&mut w, [2, 0, 0]);
    assert!(w.held.is_none());
    clear();
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    sublevel::Batch::capture(&v)
        .tick(&mut w, &mut v.body)
        .unwrap()
        .apply(&mut v);
    lock().vessels.insert(id, v);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EngineRadiators"),
        Some(1)
    );
    assert_eq!(
        aviate::hose::link(&w.contents[&hook], hook, 1),
        Some((pos, 7))
    );
    assert_eq!(
        aviate::hose::link(&w.contents[&hook], hook, 0),
        Some((radiator, 1))
    );
    clear();
}

#[test]
fn start_up_cough_leaves_from_the_engines_own_mouths_on_ground_and_vessel() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = crate::fx::FLAME.set(api::__private::parts_installation::particle_key(1));
    let about_to_catch = || {
        Compound::from([
            ("TachyonStart".into(), Tag::Int(76)),
            ("TachyonRPM".into(), Tag::Int(190)),
            ("AnalogSignal".into(), Tag::Int(15)),
            (
                "EngineFuel".into(),
                Tag::Compound(Compound::from([
                    (
                        "id".into(),
                        Tag::String("create_aviate:octanated_lava".into()),
                    ),
                    ("amount".into(), Tag::Int(500)),
                ])),
            ),
        ])
    };
    let near = |got: Vec3, want: Vec3| {
        assert!(
            (0..3).all(|i| (got[i] - want[i]).abs() < 1e-3),
            "{got:?} {want:?}"
        );
    };
    // Facing east, aft is -x and the inline engine's two sides are north and south.
    let mouths = [[-0.44, 0.2, -0.34], [-0.44, 0.2, 0.34]];
    let toward = [[-0.7095, -0.2099, -0.6727], [-0.7095, -0.2099, 0.6727]];
    let (mut w, _, _, pos) = fixture(ENGINE, HOSE);
    w.signal = 15;
    let mut data = about_to_catch();
    for _ in 0..2 {
        aviate::tick_world(&mut w, pos, &mut data).unwrap();
    }
    assert_eq!(w.particles.len(), 2);
    for (i, &(at, velocity, _, _)) in w.particles.iter().enumerate() {
        near(at, v_add([3.5, 64.5, 5.5], mouths[i]));
        near(velocity, v_scale(toward[i], 0.075));
    }
    w.contents.insert(pos, about_to_catch());
    w.particles.clear();
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    v.body.orientation = aeronautics_physics::quat_from_euler(0.6, 0.4, -0.3);
    v.body.onboard.signals.insert([0; 3], 15);
    sublevel::Batch::capture(&v)
        .tick(&mut w, &mut v.body)
        .unwrap()
        .apply(&mut v);
    assert_eq!(w.particles.len(), 1);
    let (at, velocity, _, _) = w.particles[0];
    near(at, v.body.local_to_world(v_add([0.5; 3], mouths[0])));
    near(
        velocity,
        v_scale(
            aeronautics_physics::quat_rotate(v.body.orientation, toward[0]),
            0.075,
        ),
    );
    clear();
}

#[test]
fn every_cylinder_of_a_radial_has_its_own_mouth_around_the_crankcase() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = crate::fx::FLAME.set(api::__private::parts_installation::particle_key(1));
    let (mut w, _, _, pos) = fixture("create_aviate:radial_engine", HOSE);
    w.signal = 15;
    let mut data = Compound::from([
        ("EngineCylinders".into(), Tag::Int(7)),
        ("EngineStarter".into(), Tag::Byte(1)),
        ("TachyonStart".into(), Tag::Int(76)),
        ("TachyonRPM".into(), Tag::Int(190)),
        (
            "EngineFuel".into(),
            Tag::Compound(Compound::from([
                (
                    "id".into(),
                    Tag::String("create_aviate:octanated_lava".into()),
                ),
                ("amount".into(), Tag::Int(500)),
            ])),
        ),
    ]);
    for _ in 0..7 {
        aviate::tick_world(&mut w, pos, &mut data).unwrap();
    }
    assert_eq!(w.particles.len(), 7);
    for (i, &(at, ..)) in w.particles.iter().enumerate() {
        // Seven distinct points on one ring in the plane across the shaft.
        assert!(((at[1] - 64.5).hypot(at[2] - 5.5) - 0.75).abs() < 1e-3);
        assert!(
            w.particles[..i]
                .iter()
                .all(|&(other, ..)| v_len(v_sub(at, other)) > 0.5)
        );
    }
    clear();
}

#[test]
fn vessel_hoses_conserve_coolant_through_reload_and_landing() {
    use aviate::hose::{Kind, connect};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, _, _, pos) = fixture(ENGINE, HOSE);
    let hook = [4, 64, 5];
    let radiator = [5, 64, 5];
    let water = |amount| {
        Tag::Compound(Compound::from([
            ("id".into(), Tag::String("minecraft:water".into())),
            ("amount".into(), Tag::Int(amount)),
        ]))
    };
    let mut source = Compound::from([("TachyonHoseTank".into(), water(250))]);
    let mut middle = Compound::new();
    let mut engine = Compound::from([
        ("EngineManifold".into(), Tag::Byte(1)),
        ("EngineCoolant".into(), water(390)),
    ]);
    assert!(connect(
        (&mut source, radiator, Kind::Radiator, 1),
        (&mut middle, hook, Kind::Hook, 0),
    ));
    assert!(connect(
        (&mut middle, hook, Kind::Hook, 1),
        (&mut engine, pos, Kind::Engine, 7),
    ));
    w.blocks
        .extend([(hook, state(174)), (radiator, state(172))]);
    w.contents
        .extend([(radiator, source), (hook, middle), (pos, engine)]);
    lock().glued_boxes.insert(DIM.into(), vec![[pos, radiator]]);
    let (id, count) = assemble_at(&mut w, DIM, pos, None).unwrap();
    assert_eq!(count, 3);

    let amounts = |source: &Compound, middle: &Compound, engine: &Compound| {
        let values = [
            (source, "TachyonHoseTank"),
            (middle, "TachyonHoseTank"),
            (engine, "EngineCoolant"),
        ]
        .map(|(data, key)| {
            if !data.contains_key(&key.into()) {
                return 0;
            }
            let Tag::Compound(tank) = &data[&key.into()] else {
                panic!("missing {key}")
            };
            assert_eq!(tank[&"id".into()], Tag::String("minecraft:water".into()));
            sublevel::number(tank, "amount").unwrap()
        });
        assert_eq!(values.iter().sum::<i32>(), 640);
        values
    };
    let aboard = |v: &ActiveVessel| {
        let data = |x| {
            let i = v
                .body
                .blocks
                .iter()
                .position(|b| b.local == [x, 0, 0])
                .unwrap();
            v.cargo[i].data().unwrap().unwrap()
        };
        amounts(&data(2), &data(1), &data(0))
    };
    let tick = |w: &mut World, v: &mut ActiveVessel| {
        let before = aboard(v);
        let batch = sublevel::Batch::capture(v).tick(w, &mut v.body).unwrap();
        let mut pulses: Vec<_> = batch
            .hose_pulses
            .iter()
            .map(|&(from, to, fluid)| {
                assert_eq!(fluid, 1, "water");
                (
                    v.body.blocks[from as usize].local[0],
                    v.body.blocks[to as usize].local[0],
                )
            })
            .collect();
        pulses.sort_unstable();
        batch.apply(v);
        let after = aboard(v);
        let mut expected = Vec::new();
        if after[2] > before[2] {
            expected.push((1, 0));
        }
        if after[0] < before[0] {
            expected.push((2, 1));
        }
        assert_eq!(pulses, expected);
        after
    };
    // The first 81 mB cannot cross both links in one tick. On the next
    // tick the hook has only 19 mB of free space before its own debit.
    let mut v = lock().vessels.remove(&id).unwrap();
    assert_eq!(tick(&mut w, &mut v), [169, 81, 390]);
    assert_eq!(tick(&mut w, &mut v), [150, 19, 471]);
    lock().vessels.insert(id, v);
    save(&w);
    clear();
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    assert_eq!(aboard(&v), [150, 19, 471]);
    assert_eq!(tick(&mut w, &mut v), [69, 81, 490]);
    // The manifold accepts just 10 mB, then the hook fills and flow stalls.
    assert_eq!(tick(&mut w, &mut v), [50, 90, 500]);
    assert_eq!(tick(&mut w, &mut v), [40, 100, 500]);
    assert_eq!(tick(&mut w, &mut v), [40, 100, 500]);
    lock().vessels.insert(id, v);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(
        amounts(
            &w.contents[&radiator],
            &w.contents[&hook],
            &w.contents[&pos]
        ),
        [40, 100, 500]
    );
    clear();
}

#[test]
fn manifold_hose_rejects_unpaid_or_partial_connections_then_drives_cooling() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, pos) = fixture(ENGINE, HOSE);
    w.feet = Some([3.5, 63., 5.5]);
    let rad = [8, 64, 5];
    w.blocks.insert(rad, state(172));
    w.contents.insert(rad, Compound::new());
    w.contents.get_mut(&pos).unwrap().extend([
        ("EngineManifold".into(), Tag::Byte(1)),
        ("EngineOil".into(), Tag::Compound(Compound::new())),
    ]);
    let original = w.held.clone();
    let click = |w: &mut World, point, sneak| {
        assert!(aviate::ground(
            w,
            p,
            level,
            point,
            if point == pos {
                ENGINE
            } else {
                "create_aviate:radiator"
            },
            HOSE,
            sneak
        ));
    };
    click(&mut w, rad, false);
    assert_ne!(w.held, original);
    click(&mut w, pos, true);
    assert_eq!(w.held, original);
    click(&mut w, rad, false);
    let selected = w.held.clone();
    let before = w.contents.clone();
    w.refuse_service = true;
    click(&mut w, pos, false);
    assert_eq!(w.held, selected);
    assert_eq!(w.contents, before);
    w.refuse_service = false;
    click(&mut w, pos, false);
    assert!(w.held.is_none());
    let mut data = w.contents.remove(&pos).unwrap();
    aviate::tick_world(&mut w, pos, &mut data).unwrap();
    assert_eq!(sublevel::number(&data, "EngineRadiators"), Some(1));
    w.contents.insert(pos, data);
    w.held = Some(item_stack(&w, RATCHET));
    for _ in 0..2 {
        assert!(aviate::ground(&mut w, p, level, pos, ENGINE, RATCHET, true));
    }
    assert_eq!(w.returned.len(), 1);
    assert_eq!(w.returned[0].item().id(&w), HOSE);
    assert_eq!(aviate::hose::link(&w.contents[&rad], rad, 1), None);
    assert_eq!(aviate::hose::link(&w.contents[&pos], pos, 7), None);
    clear();
}

fn item_stack(w: &World, item: &str) -> ItemStack {
    ItemStack::of(ItemsHost::item_key(w, &api::Identifier::parse(item).unwrap()).unwrap())
}

fn hit_at_origin(vessel_id: u64, block: &str) -> VesselHit {
    VesselHit {
        vessel_id,
        block_index: 0,
        local: [0; 3],
        local_point: [1., 0.5, 0.5],
        hit_face: Some(Dir::East),
        block_id: block.into(),
        distance: 1.,
    }
}

fn fixture(id: &str, item: &str) -> (World, PlayerRef, LevelRef, Pos) {
    let mut world = World::default();
    let pos = [3, 64, 5];
    let state = BlockStatesHost::block_state_id(&world, &format!("{id}[facing=east]")).unwrap();
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let level = EntitiesHost::level(&world, DIM).unwrap();
    world.held = Some(item_stack(&world, item));
    world.online.push(player);
    world.blocks.insert(pos, state);
    world.contents.insert(pos, Compound::new());
    load(&world);
    (world, player, level, pos)
}
#[test]
fn blades_follow_the_airframe_and_a_failed_save_never_returns_a_duplicate() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, pos) = fixture(HUB, BLADE);
    let original = w.held.clone();
    w.deny_build = true;
    assert!(aviate::ground(&mut w, p, level, pos, HUB, BLADE, false));
    assert_eq!(w.held, original);
    assert!(w.contents[&pos].is_empty());
    w.deny_build = false;
    assert!(aviate::ground(&mut w, p, level, pos, HUB, BLADE, false));
    assert!(w.held.is_none());
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    clear();
    load(&w);
    let hit = hit_at_origin(id, HUB);
    let thrust = || {
        lock().vessels[&id].body.blocks[0]
            .machine
            .as_deref()
            .unwrap()
            .rotor
            .unwrap()
            .thrust_per_rpm
    };
    assert_eq!(thrust(), 200. / 256.);
    w.refuse_save = true;
    w.sent.clear();
    assert!(aviate::onboard(&mut w, p, DIM, &hit, "", true));
    assert!(w.held.is_none() && w.sent.is_empty());
    assert_eq!(thrust(), 200. / 256.);
    w.refuse_save = false;
    assert!(aviate::onboard(&mut w, p, DIM, &hit, "", true));
    assert_eq!(w.held, original);
    assert_eq!(thrust(), 0.);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(sublevel::number(&w.contents[&pos], "BladeCount"), Some(0));
    clear();
}
#[test]
fn oil_filter_refit_and_ratchet_return_are_transactional_across_flight() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, pos) = fixture(ENGINE, FILTER);
    w.contents.get_mut(&pos).unwrap().extend([
        ("EngineOilFilter".into(), Tag::Byte(0)),
        ("TachyonStart".into(), Tag::Int(77)),
        ("TachyonRPM".into(), Tag::Int(256)),
        ("TachyonBurn20".into(), Tag::Int(13)),
    ]);
    let single = w.held.clone().unwrap();
    w.held.as_mut().unwrap().grow(1).unwrap();
    for _ in 0..2 {
        assert!(aviate::ground(&mut w, p, level, pos, ENGINE, FILTER, false));
        assert_eq!(w.held.as_ref(), Some(&single));
    }
    let data = &w.contents[&pos];
    assert_eq!(sublevel::number(data, "EngineOilFilter"), Some(1));
    assert_eq!(sublevel::number(data, "EngineOilFilterGiven"), Some(0));
    assert_eq!(sublevel::number(data, "TachyonRPM").unwrap_or(0), 0);
    assert_eq!(sublevel::number(data, "TachyonStart").unwrap_or(0), 0);
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    let hit = hit_at_origin(id, ENGINE);
    let ratchet = item_stack(&w, RATCHET);
    w.held = Some(ratchet.clone());
    w.refuse_save = true;
    w.sent.clear();
    assert!(aviate::onboard(&mut w, p, DIM, &hit, RATCHET, false));
    assert!(w.returned.is_empty() && w.sent.is_empty());
    w.refuse_save = false;
    assert!(aviate::onboard(&mut w, p, DIM, &hit, RATCHET, false));
    assert_eq!(w.returned, [single.clone()]);
    clear();
    load(&w);
    assert!(aviate::onboard(&mut w, p, DIM, &hit, RATCHET, false));
    assert_eq!(w.returned, [single]);
    assert_eq!(w.held, Some(ratchet));
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EngineOilFilter"),
        Some(0)
    );
    assert_eq!(
        sublevel::number(&w.contents[&pos], "TachyonBurn20"),
        Some(13)
    );
    clear();
}

#[test]
fn ratchet_returns_one_accessory_in_priority_order_even_after_reload() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, pos) = fixture(ENGINE, FILTER);
    w.contents
        .get_mut(&pos)
        .unwrap()
        .insert("EngineOilFilter".into(), Tag::Byte(0));
    let manifold = "create_aviate:cooling_manifold";
    let muffler = "create_aviate:engine_muffler";
    for item in [STARTER, manifold, FILTER, muffler] {
        w.held = Some(item_stack(&w, item));
        assert!(aviate::ground(&mut w, p, level, pos, ENGINE, item, false));
        assert!(w.held.is_none(), "{item}");
    }
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    let hit = hit_at_origin(id, ENGINE);
    let revision = lock().vessels[&id].cargo[0].revision;
    w.sent.clear();
    w.held = Some(item_stack(&w, STARTER));
    assert!(aviate::onboard(&mut w, p, DIM, &hit, STARTER, false));
    assert_eq!(w.held, Some(item_stack(&w, STARTER)));
    assert_eq!(lock().vessels[&id].cargo[0].revision, revision);
    assert!(w.sent.is_empty());
    w.held = Some(item_stack(&w, RATCHET));
    for (i, expected) in [STARTER, muffler, manifold, FILTER].into_iter().enumerate() {
        clear();
        load(&w);
        assert!(aviate::onboard(&mut w, p, DIM, &hit, RATCHET, false));
        assert_eq!(w.returned.len(), i + 1);
        assert_eq!(w.returned[i], item_stack(&w, expected));
    }
    disassemble_vessel(&mut w, id, None).unwrap();
    for key in [
        "EngineStarter",
        "EngineMuffler",
        "EngineManifold",
        "EngineOilFilter",
    ] {
        assert_eq!(sublevel::number(&w.contents[&pos], key), Some(0));
    }
    clear();
}

#[test]
fn radial_ratchet_respects_piston_priority_and_restores_hand_start() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let radial = "create_aviate:radial_engine";
    let (mut w, p, level, pos) = fixture(radial, STARTER);
    assert!(aviate::ground(
        &mut w, p, level, pos, radial, STARTER, false
    ));
    assert!(w.held.is_none());
    w.contents.get_mut(&pos).unwrap().extend([
        ("EnginePistons".into(), Tag::Int(2)),
        ("EngineCylinders".into(), Tag::Int(5)),
        ("TachyonRPM".into(), Tag::Int(256)),
        ("TachyonStart".into(), Tag::Int(77)),
    ]);
    w.held = Some(item_stack(&w, RATCHET));
    assert!(aviate::ground(
        &mut w, p, level, pos, radial, RATCHET, false
    ));
    let mut pistons = item_stack(&w, DIESEL_PISTON);
    pistons.grow(1).unwrap();
    assert_eq!(w.returned, [pistons.clone()]);
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EngineCylinders"),
        Some(3)
    );
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EnginePistons"),
        Some(0)
    );
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EngineStarter"),
        Some(1)
    );
    assert_eq!(sublevel::number(&w.contents[&pos], "TachyonRPM"), Some(256));
    assert!(aviate::ground(
        &mut w, p, level, pos, radial, RATCHET, false
    ));
    assert_eq!(w.returned, [pistons, item_stack(&w, STARTER)]);
    for key in ["EngineStarter", "TachyonStart", "TachyonRPM"] {
        assert_eq!(sublevel::number(&w.contents[&pos], key).unwrap_or(0), 0);
    }
    clear();
}

#[test]
fn piston_refunds_work_without_diesel_generators_and_creative_keeps_its_stack() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let radial = "create_aviate:radial_engine";
    let (mut w, p, level, pos) = fixture(radial, PISTON);
    w.without_diesel_piston = true;
    for creative in [true, false] {
        w.creative = creative;
        let mut pistons = item_stack(&w, PISTON);
        if !creative {
            pistons.grow(1).unwrap();
        }
        w.held = Some(pistons.clone());
        assert!(aviate::ground(&mut w, p, level, pos, radial, PISTON, false));
        assert_eq!(w.held, creative.then_some(pistons.clone()));
        assert_eq!(
            sublevel::number(&w.contents[&pos], "EngineCylinders"),
            Some(5)
        );
        w.held = Some(item_stack(&w, RATCHET));
        assert!(aviate::ground(
            &mut w, p, level, pos, radial, RATCHET, false
        ));
        assert_eq!(w.returned.pop(), (!creative).then_some(pistons));
        assert_eq!(
            sublevel::number(&w.contents[&pos], "EngineCylinders"),
            Some(3)
        );
    }
    clear();
}

#[test]
fn piston_refunds_keep_the_item_family_used_for_the_refit() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let radial = "create_aviate:radial_engine";
    let (mut w, p, level, pos) = fixture(radial, PISTON);
    let mut pistons = item_stack(&w, PISTON);
    pistons.grow(1).unwrap();
    w.held = Some(pistons.clone());
    assert!(aviate::ground(&mut w, p, level, pos, radial, PISTON, false));
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EnginePistons"),
        Some(2)
    );
    w.held = Some(item_stack(&w, RATCHET));
    assert!(aviate::ground(
        &mut w, p, level, pos, radial, RATCHET, false
    ));
    assert_eq!(w.returned, [pistons]);
    clear();
}

#[test]
fn radial_pistons_change_onboard_capacity_only_after_a_successful_exchange() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let radial = "create_aviate:radial_engine";
    let (mut w, p, level, pos) = fixture(radial, PISTON);
    w.contents
        .get_mut(&pos)
        .unwrap()
        .insert("EngineCylinders".into(), Tag::Int(10));
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    let hit = hit_at_origin(id, radial);
    let cylinders = || {
        lock().vessels[&id].body.blocks[0]
            .machine
            .as_ref()
            .unwrap()
            .target
            .unwrap()
    };
    w.held.as_mut().unwrap().grow(2).unwrap();
    assert!(aviate::onboard(&mut w, p, DIM, &hit, PISTON, false));
    assert_eq!(cylinders(), 10);
    assert_eq!(w.held.as_ref().unwrap().count(), 3);
    w.held.as_mut().unwrap().grow(2).unwrap();
    w.refuse_save = true;
    assert!(aviate::onboard(&mut w, p, DIM, &hit, PISTON, false));
    assert_eq!(cylinders(), 10);
    assert_eq!(w.held.as_ref().unwrap().count(), 5);
    w.refuse_save = false;
    assert!(aviate::onboard(&mut w, p, DIM, &hit, PISTON, false));
    assert_eq!(w.held, Some(item_stack(&w, PISTON)));
    clear();
    load(&w);
    assert_eq!(cylinders(), 14);
    w.held = Some(item_stack(&w, DIESEL_PISTON));
    w.held.as_mut().unwrap().grow(3).unwrap();
    assert!(aviate::onboard(&mut w, p, DIM, &hit, DIESEL_PISTON, false));
    assert!(w.held.is_none());
    assert_eq!(cylinders(), 18);
    w.held = Some(item_stack(&w, RATCHET));
    w.refuse_save = true;
    assert!(aviate::onboard(&mut w, p, DIM, &hit, RATCHET, false));
    assert!(w.returned.is_empty());
    assert_eq!(cylinders(), 18);
    w.refuse_save = false;
    assert!(aviate::onboard(&mut w, p, DIM, &hit, RATCHET, false));
    assert_eq!(cylinders(), 14);
    let mut refund = item_stack(&w, DIESEL_PISTON);
    refund.grow(3).unwrap();
    assert_eq!(w.returned, [refund]);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EngineCylinders"),
        Some(14)
    );
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EnginePistons"),
        Some(4)
    );
    assert!(aviate::ground(
        &mut w, p, level, pos, radial, RATCHET, false
    ));
    let mut original = item_stack(&w, PISTON);
    original.grow(3).unwrap();
    assert_eq!(w.returned.pop(), Some(original));
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EngineCylinders"),
        Some(10)
    );
    clear();
}

#[test]
fn factory_filters_cannot_be_farmed_and_creative_refits_are_free() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, pos) = fixture(ENGINE, RATCHET);
    assert!(aviate::ground(
        &mut w, p, level, pos, ENGINE, RATCHET, false
    ));
    assert!(w.contents[&pos].is_empty() && w.returned.is_empty());
    w.contents.get_mut(&pos).unwrap().extend([
        ("EngineOilFilter".into(), Tag::Byte(1)),
        ("EngineOilFilterGiven".into(), Tag::Byte(1)),
    ]);
    assert!(aviate::ground(
        &mut w, p, level, pos, ENGINE, RATCHET, false
    ));
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EngineOilFilter"),
        Some(1)
    );
    assert!(w.returned.is_empty());
    w.creative = true;
    assert!(aviate::ground(
        &mut w, p, level, pos, ENGINE, RATCHET, false
    ));
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EngineOilFilter"),
        Some(0)
    );
    assert!(w.returned.is_empty());
    w.held = Some(item_stack(&w, FILTER));
    assert!(aviate::ground(&mut w, p, level, pos, ENGINE, FILTER, false));
    assert_eq!(w.held, Some(item_stack(&w, FILTER)));
    assert_eq!(
        sublevel::number(&w.contents[&pos], "EngineOilFilter"),
        Some(1)
    );
    clear();
}

#[test]
fn reducing_throttle_unstalls_the_same_rotor_across_reload() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, pos) = fixture(ENGINE, FUEL);
    assert!(aviate::ground(&mut w, p, level, pos, ENGINE, FUEL, false));
    w.contents.get_mut(&pos).unwrap().extend([
        ("TachyonStart".into(), Tag::Int(77)),
        ("TachyonRPM".into(), Tag::Int(256)),
        ("AnalogSignal".into(), Tag::Int(15)),
    ]);
    let lever = [3, 65, 5];
    let hub = [4, 64, 5];
    w.blocks.extend([(lever, state(167)), (hub, state(168))]);
    w.contents
        .insert(lever, Compound::from([("State".into(), Tag::Int(15))]));
    let blades = (0..3)
        .map(|slot| {
            Tag::Compound(Compound::from([
                ("Slot".into(), Tag::Byte(slot)),
                ("id".into(), Tag::String(BLADE.into())),
                (
                    "components".into(),
                    Tag::Compound(Compound::from([(
                        "create_aviate:blade_size".into(),
                        Tag::String("large".into()),
                    )])),
                ),
            ]))
        })
        .collect();
    w.contents
        .insert(hub, Compound::from([("Items".into(), Tag::List(blades))]));
    lock()
        .glued_boxes
        .insert(DIM.into(), vec![[pos, [4, 65, 5]]]);
    let (id, count) = assemble_at(&mut w, DIM, pos, None).unwrap();
    assert_eq!(count, 3);
    let mut v = lock().vessels.remove(&id).unwrap();
    let source = v
        .body
        .blocks
        .iter()
        .position(|b| b.id == "create:analog_lever")
        .unwrap();
    let tick = |w: &mut World, v: &mut ActiveVessel| {
        aeronautics_physics::rapier_world::prepare_onboard(&mut v.body, None);
        let rpm = v.body.onboard.drives[&[1, 0, 0]];
        sublevel::Batch::capture(v)
            .tick(w, &mut v.body)
            .unwrap()
            .apply(v);
        rpm
    };
    assert_eq!(tick(&mut w, &mut v), 0.);
    sublevel::configure(&mut v.body.blocks[source], &mut v.cargo[source], 4).unwrap();
    // The old load still stalls this solve. The new request must survive a save.
    assert_eq!(tick(&mut w, &mut v), 0.);
    lock().vessels.insert(id, v);
    save(&w);
    clear();
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    assert_eq!(tick(&mut w, &mut v), 64.);
    assert_eq!(tick(&mut w, &mut v), 64.);
    lock().vessels.insert(id, v);
    disassemble_vessel(&mut w, id, None).unwrap();
    let data = &w.contents[&pos];
    let Tag::Compound(tank) = &data[&"EngineFuel".into()] else {
        panic!()
    };
    assert_eq!(sublevel::number(tank, "amount"), Some(999));
    assert_eq!(sublevel::number(data, "TachyonBurn20"), Some(12));
    clear();
}

#[test]
fn filling_consumes_one_bucket_and_a_full_tank_rejects_a_second() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, pos) = fixture(ENGINE, FUEL);
    let filled = w.held.clone();
    assert!(aviate::ground(&mut w, p, level, pos, ENGINE, FUEL, false));
    assert_eq!(w.held.as_ref().unwrap().item().id(&w), "minecraft:bucket");
    let original = w.contents[&pos].clone();
    w.held = filled.clone();
    assert!(aviate::ground(&mut w, p, level, pos, ENGINE, FUEL, false));
    assert_eq!(w.held, filled);
    assert_eq!(w.contents[&pos], original);
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.contents[&pos], original);
    clear();
}
