use super::*;
use crate::interact::VesselHit;

fn fixture() -> (World, PlayerRef, LevelRef, Pos, ItemStack) {
    let mut world = World::default();
    let pos = [3, 64, 5];
    let mount =
        BlockStatesHost::block_state_id(&world, "offroad:wheel_mount[facing=east]").unwrap();
    let tire = ItemStack::of(
        ItemsHost::item_key(&world, &api::Identifier::parse("offroad:tire").unwrap()).unwrap(),
    );
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let level = EntitiesHost::level(&world, DIM).unwrap();
    world.online.push(player);
    world.blocks.insert(pos, mount);
    world
        .contents
        .insert(pos, Compound::from([("ScrollValue".into(), Tag::Int(90))]));
    load(&world);
    (world, player, level, pos, tire)
}

#[test]
fn front_and_bottom_swap_one_tire_and_transfer_the_slot_with_its_components() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, mut tire) = fixture();
    tire.set_count(2).unwrap();
    tire.set_damage(3);
    w.held = Some(tire);
    for face in [Dir::West, Dir::North, Dir::South, Dir::Up] {
        assert!(!tires::ground(&mut w, player, level, pos, face.normal()));
    }
    w.deny_build = true;
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    assert!(w.sounds.is_empty());
    w.deny_build = false;
    w.refuse_tire = true;
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    assert!(w.sounds.is_empty() && w.synced.is_empty());
    assert!(!w.contents[&pos].contains_key(&"Items".into()));
    w.refuse_tire = false;
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    let expected = w.contents[&pos].clone();
    assert_eq!(expected.get(&"ScrollValue".into()), Some(&Tag::Int(90)));
    assert!(expected.contains_key(&"Items".into()));
    assert_eq!(w.sounds, ["minecraft:entity.item_frame.add_item"]);
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    assert!(w.drops.is_empty());
    assert!(!w.contents.contains_key(&pos));
    assert_eq!(
        lock().vessels[&id].body.blocks[0].tire,
        Some(TireKind::Standard)
    );
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.contents[&pos], expected);
    assert!(!lock().mounted_tires.contains_key(&(DIM.into(), pos)));
    w.held = None;
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::Down.normal()
    ));
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    assert!(!w.contents[&pos].contains_key(&"Items".into()));
    assert_eq!(w.held.as_ref().unwrap().damage(), 3);
    assert_eq!(w.sounds.last().unwrap(), "minecraft:entity.item.pickup");
    w.held = None;
    assert!(!tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::Down.normal()
    ));
    clear();
}

#[test]
fn failed_vessel_save_rolls_back_consumption_returns_and_replication() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, _, pos, tire) = fixture();
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    let mut hit = VesselHit {
        vessel_id: id,
        block_index: 0,
        local: [0; 3],
        local_point: [1., 0.5, 0.5],
        hit_face: Some(Dir::North),
        block_id: tires::BLOCK.into(),
        distance: 1.,
    };
    w.held = Some(tire.clone());
    assert!(!tires::onboard(&mut w, player, DIM, &hit));
    hit.hit_face = Some(Dir::Down);
    w.refuse_save = true;
    w.sent.clear();
    assert!(tires::onboard(&mut w, player, DIM, &hit));
    assert!(w.sent.is_empty());
    assert_eq!(w.held, Some(tire.clone()));
    assert_eq!(lock().vessels[&id].body.blocks[0].tire, None);
    w.refuse_save = false;
    assert!(tires::onboard(&mut w, player, DIM, &hit));
    assert!(w.held.is_none());
    assert_eq!(
        lock().vessels[&id].body.blocks[0].tire,
        Some(TireKind::Standard)
    );
    w.refuse_save = true;
    assert!(tires::onboard(&mut w, player, DIM, &hit));
    assert!(w.held.is_none());
    clear();
    load(&w);
    w.refuse_save = false;
    assert!(tires::onboard(&mut w, player, DIM, &hit));
    assert_eq!(w.held, Some(tire));
    assert_eq!(lock().vessels[&id].body.blocks[0].tire, None);
    w.creative = true;
    assert!(tires::onboard(&mut w, player, DIM, &hit));
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    assert_eq!(
        lock().vessels[&id].body.blocks[0].tire,
        Some(TireKind::Standard)
    );
    clear();
}

#[test]
fn swapping_a_tire_for_a_create_flywheel_returns_the_original_stack_once() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, mut tire) = fixture();
    let flywheel = ItemStack::of(api::__private::parts_installation::item_key(9));
    let swap = |world: &mut World| tires::ground(world, player, level, pos, Dir::East.normal());
    tire.set_damage(7);
    w.held = Some(tire.clone());
    assert!(swap(&mut w));
    assert!(w.held.is_none());
    w.held = Some(flywheel.clone());
    assert!(swap(&mut w));
    assert_eq!(w.held, Some(tire));
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    assert_eq!(
        lock().vessels[&id].body.blocks[0].tire,
        Some(TireKind::Flywheel)
    );
    disassemble_vessel(&mut w, id, None).unwrap();
    w.held = None;
    assert!(swap(&mut w));
    assert_eq!(w.held, Some(flywheel));
    assert!(w.drops.is_empty());
    clear();
}

#[test]
fn legacy_landed_wheel_is_upgraded_once_without_creating_an_extra_tire() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, tire) = fixture();
    lock()
        .mounted_tires
        .insert((DIM.into(), pos), TireKind::Standard);
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert_eq!(w.held, Some(tire));
    w.held = None;
    assert!(!tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert!(w.held.is_none());
    clear();
}

#[test]
fn migrate_only_loaded_positions_and_clear_stale_wheels() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, tire) = fixture();
    for p in [pos, [5, 64, 5], [512, 64, 5]] {
        lock()
            .mounted_tires
            .insert((DIM.into(), p), TireKind::Standard);
    }
    w.refuse_tire = true;
    tires::migrate_landed(&mut w, level, DIM);
    assert_eq!(lock().mounted_tires.len(), 3);
    assert!(w.synced.is_empty());
    w.refuse_tire = false;
    tires::migrate_landed(&mut w, level, DIM);
    assert_eq!(w.synced, [pos]);
    assert_eq!(lock().mounted_tires.len(), 1);
    clear();
    load(&w);
    assert!(
        lock()
            .mounted_tires
            .contains_key(&(DIM.into(), [512, 64, 5]))
    );
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert_eq!(w.held, Some(tire));
    clear();
}

#[test]
fn all_wheels_restore_the_slot_model_and_return_the_same_stack_on_both_grids() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for (name, kind) in [
        ("offroad:small_tire", TireKind::Small),
        ("offroad:tire", TireKind::Standard),
        ("offroad:large_tire", TireKind::Large),
        ("offroad:monstrous_tire", TireKind::Monstrous),
        ("create:crushing_wheel", TireKind::CrushingWheel),
        ("create:water_wheel", TireKind::WaterWheel),
        ("create:flywheel", TireKind::Flywheel),
        ("create:large_water_wheel", TireKind::LargeWaterWheel),
        ("offroad:rockcutting_wheel", TireKind::RockcuttingWheel),
        ("create:mechanical_roller", TireKind::MechanicalRoller),
    ] {
        let (mut w, player, level, pos, _) = fixture();
        let original = Compound::from([
            ("id".into(), Tag::String(name.into())),
            ("count".into(), Tag::Int(1)),
            (
                "components".into(),
                Tag::Compound(Compound::from([(
                    "minecraft:custom_name".into(),
                    Tag::String("Front axle".into()),
                )])),
            ),
        ]);
        let wheel = ItemStack::from_nbt(&w, &original).unwrap();
        w.held = Some(wheel.clone());
        assert!(tires::ground(
            &mut w,
            player,
            level,
            pos,
            Dir::East.normal()
        ));
        assert!(w.held.is_none());
        assert_eq!(
            w.contents[&pos][&"MountedTire".into()],
            Tag::String(name.into())
        );
        // A stale render hint from another stack must not override the physical slot.
        w.contents.get_mut(&pos).unwrap().insert(
            "MountedTire".into(),
            Tag::String("offroad:old_model".into()),
        );
        let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
        load(&w);
        assert_eq!(lock().vessels[&id].body.blocks[0].tire, Some(kind));
        disassemble_vessel(&mut w, id, None).unwrap();
        assert_eq!(
            w.contents[&pos][&"MountedTire".into()],
            Tag::String(name.into())
        );
        let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
        let hit = VesselHit {
            vessel_id: id,
            block_index: 0,
            local: [0; 3],
            local_point: [1., 0.5, 0.5],
            hit_face: Some(Dir::Down),
            block_id: tires::BLOCK.into(),
            distance: 1.,
        };
        w.sent.clear();
        assert!(tires::onboard(&mut w, player, DIM, &hit));
        assert_eq!(w.held, Some(wheel.clone()));
        assert!(tires::onboard(&mut w, player, DIM, &hit));
        assert!(w.held.is_none());
        let visuals: Vec<_> = w
            .sent
            .iter()
            .filter_map(|(_, bytes)| match ServerMsg::decode(&bytes.0)? {
                ServerMsg::Snapshot(s) if s.id == id => Some(s.blocks[0].tire),
                _ => None,
            })
            .collect();
        assert_eq!(visuals, [None, Some(kind)]);
        load(&w);
        disassemble_vessel(&mut w, id, None).unwrap();
        assert!(tires::ground(
            &mut w,
            player,
            level,
            pos,
            Dir::Down.normal()
        ));
        assert_eq!(w.held, Some(wheel));
        assert_eq!(
            w.contents[&pos],
            Compound::from([("ScrollValue".into(), Tag::Int(90))])
        );
        assert!(w.drops.is_empty());
    }
    clear();
}

#[test]
fn chunk_load_repairs_only_a_stale_wheel_hint_and_retries_failed_writes() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, mut tire) = fixture();
    let holder = w.block_entity(level, pos).unwrap();
    tire.set_damage(3);
    w.held = Some(tire);
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    w.synced.clear();
    let original = w.contents[&pos].clone();
    w.contents
        .get_mut(&pos)
        .unwrap()
        .remove(&"MountedTire".into());
    w.refuse_tire = true;
    tires::loaded(&mut w, holder);
    assert!(w.synced.is_empty());
    w.refuse_tire = false;
    tires::loaded(&mut w, holder);
    tires::loaded(&mut w, holder);
    assert_eq!(w.synced, [pos]);
    assert_eq!(w.contents[&pos], original);
    let mut bad = original.clone();
    bad.insert("Items".into(), Tag::Int(3));
    w.contents.insert(pos, bad.clone());
    tires::loaded(&mut w, holder);
    assert_eq!(w.contents[&pos], bad);
    assert_eq!(w.synced, [pos]);
    w.contents.get_mut(&pos).unwrap().remove(&"Items".into());
    tires::loaded(&mut w, holder);
    assert!(!w.contents[&pos].contains_key(&"MountedTire".into()));
    assert_eq!(w.synced, [pos, pos]);
    clear();
}

#[test]
fn strength_survives_refused_writes_reload_landing_and_reassembly() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, mut tire) = fixture();
    w.feet = Some([3.5, 64., 5.]);
    tire.set_damage(5);
    w.held = Some(tire);
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::Down.normal()
    ));
    let mut expected = w.contents[&pos].clone();
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    let kind = crate::interact::VALUE_WHEEL_STIFFNESS;
    let current = |id| value_box_bounds(kind, &lock().vessels[&id].body.blocks[0]);
    let set = |world: &mut World, value| {
        on_client_packet(
            world,
            7,
            &ClientMsg::SetBlockSetting {
                vessel_id: id,
                block_index: 0,
                kind,
                value,
            }
            .encode(),
        )
    };
    assert_eq!(current(id), Some((90, 5, 180, 1)));
    w.sent.clear();
    w.sounds.clear();
    for value in [4, 181, 90] {
        set(&mut w, value);
    }
    w.deny_build = true;
    set(&mut w, 15);
    w.deny_build = false;
    w.refuse_save = true;
    set(&mut w, 180);
    assert!(w.sent.is_empty() && w.sounds.is_empty());
    assert_eq!(current(id), Some((90, 5, 180, 1)));
    w.refuse_save = false;
    for value in [5, 180, 137] {
        set(&mut w, value);
        assert_eq!(current(id), Some((value, 5, 180, 1)));
    }
    clear();
    load(&w);
    assert_eq!(current(id), Some((137, 5, 180, 1)));
    disassemble_vessel(&mut w, id, None).unwrap();
    expected.insert("ScrollValue".into(), Tag::Int(137));
    assert_eq!(w.contents[&pos], expected);
    let (again, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    assert_eq!(current(again), Some((137, 5, 180, 1)));
    clear();
}

#[test]
fn top_panel_uses_default_strength_and_rechecks_the_ground_target() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, _, _, pos, _) = fixture();
    w.contents
        .get_mut(&pos)
        .unwrap()
        .remove(&"ScrollValue".into());
    w.clip = Some(pos);
    w.feet = Some([3.3125, 65. - 1.62, 5.5 - 2.25]);
    w.held = Some(ItemStack::of(api::__private::parts_installation::item_key(
        6,
    )));
    let stack = w.held.clone();
    let click = api::__private::parts_installation::block_click(
        api::LogicalSide::Server,
        api::LevelDimension::Overworld,
        pos,
        api::BlockHit::new([3.3125, 65., 5.5], [0, 1, 0], false),
        Hand::Main,
        stack.as_ref(),
        (7, 7),
    );
    let mut result = InteractionResult::Pass;
    let flow = right_click_block(
        &mut w,
        &mut RightClickBlockEvent {
            click: &click,
            use_block: &mut api::TriState::Default,
            use_item: &mut api::TriState::Default,
            cancellation_result: &mut result,
            cancelled: false,
        },
    );
    assert_eq!((flow, result), (Flow::Cancel, InteractionResult::Consume));
    let Some(ServerMsg::OpenGroundValueBox {
        dimension,
        kind,
        current,
        ..
    }) = ServerMsg::decode(&w.sent[0].1.0)
    else {
        panic!("missing wheel panel")
    };
    assert_eq!(
        (kind, current),
        (crate::interact::VALUE_WHEEL_STIFFNESS, 10)
    );
    let set = |w: &mut World, value| {
        on_client_packet(
            w,
            7,
            &ClientMsg::SetGroundSetting {
                dimension: dimension.clone(),
                pos,
                kind,
                value,
            }
            .encode(),
        )
    };
    set(&mut w, 181);
    w.feet.as_mut().unwrap()[0] = 3.75;
    set(&mut w, 30);
    assert!(w.synced.is_empty());
    w.feet.as_mut().unwrap()[0] = 3.3125;
    set(&mut w, 180);
    set(&mut w, 180);
    assert_eq!(w.synced, [pos]);
    assert_eq!(w.contents[&pos][&"ScrollValue".into()], Tag::Int(180));
    clear();
}

fn java_wheel() -> Compound {
    Compound::from([
        ("id".into(), Tag::String("offroad:tire".into())),
        (
            "components".into(),
            Tag::Compound(Compound::from([(
                "minecraft:custom_name".into(),
                Tag::String("Rear axle".into()),
            )])),
        ),
    ])
}

#[test]
fn java_wheel_is_carried_once_even_if_assembled_before_chunk_repair() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, _) = fixture();
    let mut wheel = java_wheel();
    wheel.insert("count".into(), Tag::Int(1));
    let expected = ItemStack::from_nbt(&w, &wheel).unwrap();
    w.contents
        .get_mut(&pos)
        .unwrap()
        .insert("CurrentStack".into(), Tag::Compound(wheel));
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    clear();
    load(&w);
    assert_eq!(
        lock().vessels[&id].body.blocks[0].tire,
        Some(TireKind::Standard)
    );
    disassemble_vessel(&mut w, id, None).unwrap();
    assert!(!w.contents[&pos].contains_key(&"CurrentStack".into()));
    assert_eq!(w.contents[&pos][&"ScrollValue".into()], Tag::Int(90));
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::Down.normal()
    ));
    assert_eq!(w.held.take(), Some(expected));
    assert!(!tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::Down.normal()
    ));
    assert!(w.drops.is_empty());
    clear();
}

#[test]
fn java_slot_migration_retries_a_refused_write_and_merges_only_matching_copies() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, _) = fixture();
    let holder = w.block_entity(level, pos).unwrap();
    let key = "CurrentStack";
    let stack = Tag::Compound(java_wheel());
    w.contents
        .get_mut(&pos)
        .unwrap()
        .insert(key.into(), stack.clone());
    w.refuse_tire = true;
    tires::loaded(&mut w, holder);
    assert!(w.synced.is_empty());
    assert_eq!(w.contents[&pos][&key.into()], stack);
    w.refuse_tire = false;
    tires::loaded(&mut w, holder);
    let canonical = w.contents[&pos].clone();
    assert!(!canonical.contains_key(&key.into()));
    assert_eq!(
        canonical[&"MountedTire".into()],
        Tag::String("offroad:tire".into())
    );
    w.contents.get_mut(&pos).unwrap().insert(key.into(), stack);
    lock()
        .mounted_tires
        .insert((DIM.into(), pos), TireKind::Small);
    tires::migrate_landed(&mut w, level, DIM);
    assert!(!lock().mounted_tires.contains_key(&(DIM.into(), pos)));
    assert_eq!(w.contents[&pos], canonical);
    assert_eq!(w.synced, [pos, pos]);
    let mut conflict = java_wheel();
    conflict.remove(&"components".into());
    w.contents
        .get_mut(&pos)
        .unwrap()
        .insert(key.into(), Tag::Compound(conflict));
    let before = w.contents[&pos].clone();
    tires::loaded(&mut w, holder);
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::Down.normal()
    ));
    assert!(assemble_at(&mut w, DIM, pos, None).is_err());
    assert!(w.held.is_none() && w.sounds.is_empty());
    assert_eq!(w.contents[&pos], before);
    clear();
}

#[test]
fn direct_java_swap_rejects_malformed_stacks_and_accepts_an_empty_mount() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, tire) = fixture();
    let swap = |w: &mut World| tires::ground(w, player, level, pos, Dir::East.normal());
    w.held = Some(tire.clone());
    for (field, value) in [
        ("id", Tag::String("minecraft:stone".into())),
        ("count", Tag::Byte(2)),
        ("Slot", Tag::Int(1)),
        ("components", Tag::List(vec![])),
    ] {
        let mut bad = java_wheel();
        bad.insert(field.into(), value);
        w.contents
            .get_mut(&pos)
            .unwrap()
            .insert("CurrentStack".into(), Tag::Compound(bad));
        let before = w.contents[&pos].clone();
        assert!(swap(&mut w));
        assert_eq!(w.contents[&pos], before);
        assert_eq!(w.held, Some(tire.clone()));
        assert!(w.synced.is_empty());
    }
    w.contents
        .get_mut(&pos)
        .unwrap()
        .insert("CurrentStack".into(), Tag::Compound(Compound::new()));
    assert!(swap(&mut w));
    assert!(w.held.is_none());
    assert!(swap(&mut w));
    assert_eq!(w.held.take(), Some(tire));
    w.contents
        .get_mut(&pos)
        .unwrap()
        .insert("CurrentStack".into(), Tag::Compound(java_wheel()));
    assert!(swap(&mut w));
    assert!(w.held.take().is_some());
    assert!(!swap(&mut w));
    clear();
}

#[test]
fn wheel_fx_follow_a_banked_tires_only_contact_and_stop_after_liftoff() {
    use aeronautics_physics::{BlockCell, Facing, RigidContraption};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    clear();
    let _ = crate::fx::SMOKE.set(api::__private::parts_installation::particle_key(1));
    let mut w = World::default();
    let level = EntitiesHost::level(&w, DIM).unwrap();
    let mut wheel = BlockCell::new([0; 3], tires::BLOCK, Facing::East);
    wheel.tire = Some(TireKind::Standard);
    let mut body = RigidContraption::from_blocks(1, [3., 65., 5.], vec![wheel]);
    // A quarter roll puts the hub one block above the mount. Only the
    // positive Z ray meets the wall, 1.5 blocks along world +X.
    let s = std::f64::consts::FRAC_1_SQRT_2;
    body.orientation = [s, 0., 0., s];
    body.velocity = [0., 0., 6.];
    body.step(0.01, Default::default(), |p| p == [5, 66, 6]);
    crate::fx::tick_vessel_fx(&mut w, level, &body, 11);
    assert_eq!(w.sounds, ["minecraft:block.gravel.step"]);
    assert_eq!(w.particles.len(), 1);
    for at in [w.sound_params[0].0, w.particles[0].0] {
        for (got, want) in at.into_iter().zip([5., 66.5, 6.5]) {
            assert!((got - want).abs() < 1e-6, "{at:?}");
        }
    }
    body.step(0.01, Default::default(), |_| false);
    crate::fx::tick_vessel_fx(&mut w, level, &body, 23);
    assert_eq!((w.sounds.len(), w.particles.len()), (1, 1));
}

#[test]
fn stationary_mount_steers_and_coasts_on_a_rear_shaft_without_per_tick_updates() {
    use api::Direction::{North, South, Up};
    use create_kinetics::{Kind, Node};
    use tires::ground_motion::{pose, tick, update_tag};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, tire) = fixture();
    w.held = Some(tire);
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    let mut data = w.contents[&pos].clone();
    let original = data.clone();
    let drive = |world: &World, data: &mut Compound, side: Dir| {
        tick(world, pos, data, |_, mount, node| {
            let motor = Node {
                generated: 60.,
                capacity: 16.,
                ..Node::passive(Kind::Motor(side.opposite()))
            };
            let at = [0, 1, 2].map(|i| mount[i] + side.normal()[i]);
            let network = create_kinetics::solve(&[(mount, node), (at, motor)].into());
            (network.speeds[&mount], false)
        })
    };
    assert!(!drive(&w, &mut data, Dir::East));
    assert_eq!(data, original);
    w.signals.insert(([3, 64, 6], South), 15);
    assert!(drive(&w, &mut data, Dir::West));
    let initial = update_tag(&data);
    assert_eq!(initial.len(), 2);
    assert_eq!(
        initial[&"MountedTire".into()],
        Tag::String("offroad:tire".into())
    );
    assert!(!initial.contains_key(&"Items".into()));
    // During tick 10, the mount turns -12 degrees and the rim turns -3.6.
    assert_eq!(pose(&initial, 10, 0.5), (-6., 358.2));
    assert_eq!(pose(&initial, 11, 0.), (-12., 356.4));
    w.clock = Some(12);
    assert!(!drive(&w, &mut data, Dir::West));
    assert_eq!(update_tag(&data), initial);
    // A late joiner reconstructs the same two steps from the initial tag.
    assert_eq!(pose(&update_tag(&data), 12, 0.), (-19.2, 349.92));
    w.signals.insert(([3, 64, 4], North), 15);
    w.signals.insert(([3, 65, 5], Up), 15);
    assert!(drive(&w, &mut data, Dir::West));
    let braking = update_tag(&data);
    assert_eq!(pose(&braking, 12, 0.), pose(&initial, 12, 0.));
    assert_eq!(pose(&braking, 13, 0.), (-11.52, 344.736));
    assert_eq!(pose(&braking, 1012, 0.), (0., 324.));
    // No stationary animation data may be carried onto a vessel and back.
    w.contents.insert(pos, data);
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.contents[&pos], original);
    clear();
}
