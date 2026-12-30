use super::*;
use mod_api::UseItemOnEvent;

const POS: Pos = [10, 65, 10];

#[test]
fn burner_panel_survives_assembly_rejected_edits_and_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let kind = crate::interact::VALUE_HOT_AIR;
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut world = World {
        blocks: [(POS, state(115))].into(),
        contents: [(POS, burner::initial())].into(),
        feet: Some([10.5, 65.3125 - 1.62, 7.75]),
        clip: Some(POS),
        online: vec![player],
        ..Default::default()
    };
    load(&world);
    let submit = |w: &mut World, value| {
        on_client_packet(
            w,
            7,
            &ClientMsg::SetGroundSetting {
                dimension: DIM.into(),
                pos: POS,
                kind,
                value,
            }
            .encode(),
        )
    };
    for invalid in [0, 6, 501] {
        submit(&mut world, invalid);
    }
    assert!(world.synced.is_empty());
    submit(&mut world, 25);
    assert_eq!(world.synced, [POS]);
    world.clip = None;
    let (id, _) = assemble_at(&mut world, DIM, POS, None).unwrap();
    world.sent.clear();
    assert!(try_interact_vessel(&mut world, 7, None, ""));
    assert!(matches!(
        ServerMsg::decode(&world.sent[0].1.0),
        Some(ServerMsg::OpenValueBox {
            kind: crate::interact::VALUE_HOT_AIR,
            current: 25,
            min: 5,
            max: 500,
            step: 5,
            ..
        })
    ));
    let edit = |w: &mut World, kind, value| {
        on_client_packet(
            w,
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
    edit(&mut world, crate::interact::VALUE_STEAM, 100);
    edit(&mut world, kind, 24);
    world.refuse_save = true;
    edit(&mut world, kind, 5);
    world.refuse_save = false;
    assert_eq!(
        value_box_bounds(kind, &lock().vessels[&id].body.blocks[0]),
        Some((25, 5, 500, 5))
    );
    edit(&mut world, kind, 5);
    clear();
    load(&world);
    assert_eq!(
        value_box_bounds(kind, &lock().vessels[&id].body.blocks[0]),
        Some((5, 5, 500, 5))
    );
    disassemble_vessel(&mut world, id, None).unwrap();
    assert_eq!(
        sublevel::number(&world.contents[&POS], "ScrollValue"),
        Some(5)
    );
    clear();
}

#[test]
fn vessel_power_uses_independent_burners_and_keeps_the_pilot_setting() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let lever = [9, 65, 10];
    let right = [11, 65, 10];
    let mut w = World {
        signal: 15,
        blocks: [(POS, state(116)), (right, state(118)), (lever, state(167))].into(),
        ..Default::default()
    };
    w.contents
        .insert(lever, Compound::from([("State".into(), Tag::Int(9))]));
    load(&w);
    lock().glued_boxes.insert(DIM.into(), vec![[lever, right]]);
    let (id, n) = assemble_at(&mut w, DIM, POS, None).unwrap();
    assert_eq!(n, 3);
    let mut vessel = lock().vessels.remove(&id).unwrap();
    assert_eq!(vessel.body.burner_heat, 0);
    let index = |p| {
        vessel
            .body
            .blocks
            .iter()
            .position(|b| b.local == p)
            .unwrap()
    };
    let (l, r, source) = (index([0; 3]), index([1, 0, 0]), index([-1, 0, 0]));
    for (signal, pilot) in [(9, 0), (4, 3), (0, 3)] {
        vessel.cargo[source]
            .replace_data(&Compound::from([("State".into(), Tag::Int(signal))]))
            .unwrap();
        sublevel::project(&mut vessel.body.blocks[source], &vessel.cargo[source]).unwrap();
        vessel.body.burner_heat = pilot;
        let batch = sublevel::Batch::capture(&vessel);
        aeronautics_physics::rapier_world::prepare_onboard(&mut vessel.body, None);
        batch
            .tick(&mut w, &mut vessel.body)
            .unwrap()
            .apply(&mut vessel);
        assert_eq!(vessel.body.blocks[l].heat, signal as u8);
        assert_eq!(vessel.body.blocks[r].heat, 0);
        assert_eq!(vessel.body.burner_heat, pilot);
        assert_eq!(
            vessel.cargo[l].state,
            STATES[if signal > 0 { 116 } else { 115 }]
        );
        assert_eq!(vessel.cargo[r].state, STATES[117]);
        let snap = vessel.snapshot(None);
        assert_eq!(
            snap.blocks[l].burner_heat(pilot),
            if signal > 0 { 15 } else { pilot }
        );
        assert_eq!(snap.blocks[r].burner_heat(pilot), pilot);
        assert!(!snap.blocks[l].soulful_burner(pilot));
        assert!(snap.blocks[r].soulful_burner(pilot));
    }
    lock().vessels.insert(id, vessel);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(115));
    assert_eq!(w.blocks[&right], state(117));
    clear();
}

#[test]
fn ground_redstone_tracks_analog_heat_and_only_sounds_on_power_edges() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World {
        blocks: [(POS, state(115))].into(),
        ..Default::default()
    };
    load(&world);
    let level = world.level(DIM).unwrap();

    world.signal = 6;
    burner::queue(DIM, POS);
    burner::tick(&mut world, level, DIM);
    assert_eq!(world.blocks[&POS], state(116));
    assert_eq!(lock().burner_heat[&(DIM.into(), POS)], 6);
    assert_eq!(world.sounds, ["minecraft:item.firecharge.use"]);

    world.signal = 13;
    burner::queue(DIM, POS);
    burner::tick(&mut world, level, DIM);
    assert_eq!(world.blocks[&POS], state(116));
    assert_eq!(lock().burner_heat[&(DIM.into(), POS)], 13);
    assert_eq!(world.sounds.len(), 1);
    load(&world);
    assert_eq!(lock().burner_heat[&(DIM.into(), POS)], 13);

    world.signal = 0;
    burner::queue(DIM, POS);
    burner::tick(&mut world, level, DIM);
    assert_eq!(world.blocks[&POS], state(115));
    assert!(!lock().burner_heat.contains_key(&(DIM.into(), POS)));
    assert_eq!(world.sounds[1], "minecraft:block.fire.extinguish");
    load(&world);
    assert!(!lock().burner_heat.contains_key(&(DIM.into(), POS)));

    world.signal = 11;
    burner::queue(DIM, POS);
    burner::tick(&mut world, level, DIM);

    world.blocks.insert(POS, state(1));
    burner::queue(DIM, POS);
    burner::tick(&mut world, level, DIM);
    load(&world);
    assert!(!lock().burner_heat.contains_key(&(DIM.into(), POS)));
    clear();
}

#[test]
fn ground_analog_heat_retries_after_a_failed_save_and_survives_reload() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World {
        blocks: [(POS, state(115))].into(),
        signal: 9,
        ..Default::default()
    };
    load(&world);
    let level = world.level(DIM).unwrap();

    world.refuse_save = true;
    burner::queue(DIM, POS);
    burner::tick(&mut world, level, DIM);
    assert!(!lock().burner_heat.contains_key(&(DIM.into(), POS)));

    world.refuse_save = false;
    burner::tick(&mut world, level, DIM);
    assert_eq!(lock().burner_heat[&(DIM.into(), POS)], 9);
    load(&world);
    assert_eq!(lock().burner_heat[&(DIM.into(), POS)], 9);
    assert_eq!(world.sounds, ["minecraft:item.firecharge.use"]);
    world.signal_unavailable = true;
    let (id, _) = assemble_at(&mut world, DIM, POS, None).unwrap();
    assert_eq!(lock().vessels[&id].body.blocks[0].heat, 9);
    clear();
}

#[test]
fn burner_variant_and_live_redstone_heat_survive_assembly_and_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World {
        blocks: [(POS, state(118))].into(),
        signal: 12,
        ..Default::default()
    };
    load(&world);
    let (id, count) = assemble_at(&mut world, DIM, POS, None).unwrap();
    assert_eq!(count, 1);
    {
        let state = lock();
        let vessel = &state.vessels[&id];
        assert_eq!(vessel.body.blocks[0].heat, 12);
        assert_eq!(vessel.cargo[0].state, STATES[118]);
    }
    disassemble_vessel(&mut world, id, None).unwrap();
    assert_eq!(world.blocks[&POS], state(118));
    clear();
}
#[test]
fn burner_variant_changes_require_build_permission() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut world = World::default();
    load(&world);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    assert!(burner::may_change_variant(&world, player));
    world.deny_build = true;
    assert!(!burner::may_change_variant(&world, player));
    clear();
}

fn use_variant(world: &mut World, hand: Hand) -> Option<InteractionResult> {
    let stack = match hand {
        Hand::Main => world.held.clone(),
        Hand::Off => world.offhand.clone(),
    };
    let click = api::__private::parts_installation::block_click(
        api::LogicalSide::Server,
        api::LevelDimension::Overworld,
        POS,
        api::BlockHit::new([10.5, 65.5, 10.5], [0, 1, 0], false),
        hand,
        stack.as_ref(),
        (7, 7),
    );
    let mut event = UseItemOnEvent {
        state: world.blocks[&POS],
        click: &click,
    };
    burner::use_item_on(world, &mut event)
}

#[test]
fn ground_variant_only_rejects_actual_changes_and_keeps_both_stacks() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut world = World {
        blocks: [(POS, state(1))].into(),
        deny_build: true,
        online: vec![player],
        ..Default::default()
    };
    load(&world);
    let stack = |id, count| {
        ItemStack::new(
            world
                .item_key(&api::Identifier::parse(id).unwrap())
                .unwrap(),
            count,
        )
        .unwrap()
    };
    let coal = stack("minecraft:coal_block", 2);
    let soul = stack("minecraft:soul_sand", 3);
    let other = stack("minecraft:cobblestone", 1);
    world.offhand = Some(soul.clone());
    assert_eq!(use_variant(&mut world, Hand::Off), None);
    world.blocks.insert(POS, state(116));
    assert_eq!(use_variant(&mut world, Hand::Main), None);
    world.held = Some(other);
    assert_eq!(use_variant(&mut world, Hand::Main), None);
    world.held = Some(coal.clone());
    assert_eq!(use_variant(&mut world, Hand::Main), None);
    assert_eq!(
        use_variant(&mut world, Hand::Off),
        Some(InteractionResult::Fail)
    );
    world.deny_build = false;
    world.refuse_block = Some(POS);
    assert_eq!(
        use_variant(&mut world, Hand::Off),
        Some(InteractionResult::Fail)
    );
    assert!(world.sounds.is_empty());
    assert_eq!(world.blocks[&POS], state(116));
    world.refuse_block = None;
    for creative in [false, true] {
        world.creative = creative;
        for (hand, next, sound) in [
            (Hand::Off, 118, "minecraft:block.soul_sand.place"),
            (Hand::Main, 116, "minecraft:block.netherrack.place"),
        ] {
            assert_eq!(
                use_variant(&mut world, hand),
                Some(InteractionResult::Success)
            );
            assert_eq!(world.blocks[&POS], state(next));
            assert_eq!(world.sounds, [sound]);
            world.sounds.clear();
            assert_eq!(world.held.as_ref().unwrap().count(), coal.count());
            assert_eq!(world.offhand.as_ref().unwrap().count(), soul.count());
            assert_eq!(use_variant(&mut world, hand), None);
            assert!(world.sounds.is_empty());
        }
    }
    clear();
}

#[test]
fn steam_vent_changes_finish_with_tagged_plates_or_native_sheets_without_spending_the_item() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut world = World {
        blocks: [(POS, state(161))].into(),
        online: vec![player],
        deny_build: true,
        ..Default::default()
    };
    let stack = |id| ItemStack::new(api::__private::parts_installation::item_key(id), 3).unwrap();
    let data = Compound::from([("SignalStrength".into(), Tag::Int(12))]);
    world.contents.insert(POS, data.clone());
    world.held = Some(stack(13));
    assert_eq!(use_variant(&mut world, Hand::Main), None);
    world.held = Some(stack(33));
    assert_eq!(
        use_variant(&mut world, Hand::Main),
        Some(InteractionResult::Fail)
    );
    world.deny_build = false;
    world.refuse_block = Some(POS);
    assert_eq!(
        use_variant(&mut world, Hand::Main),
        Some(InteractionResult::Fail)
    );
    assert!(world.sounds.is_empty());
    world.refuse_block = None;
    for (gold, iron) in [(33, 34), (35, 36)] {
        world.held = Some(stack(gold));
        world.offhand = Some(stack(iron));
        for (hand, next) in [(Hand::Main, 162), (Hand::Off, 161)] {
            assert_eq!(
                use_variant(&mut world, hand),
                Some(InteractionResult::Success)
            );
            assert_eq!(world.blocks[&POS], state(next));
            assert_eq!(world.contents[&POS], data);
            assert_eq!(world.held.as_ref().unwrap().count(), 3);
            assert_eq!(world.offhand.as_ref().unwrap().count(), 3);
            assert_eq!(use_variant(&mut world, hand), None);
            assert_eq!(world.sounds, ["minecraft:block.copper.place"]);
            world.sounds.clear();
        }
    }
}

#[test]
fn offhand_selectors_respect_terrain_and_do_not_cycle_the_pilot_heat() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    for (start, finish, selector) in [(115, 117, 14), (160, 163, 33)] {
        let held = api::__private::parts_installation::item_key(selector);
        let mut w = World {
            feet: Some([10.5, 65.5 - 1.62, 8.5]),
            blocks: [(POS, state(start))].into(),
            online: vec![player],
            offhand: ItemStack::new(held, 3),
            ..Default::default()
        };
        if start == 160 {
            w.contents.insert(POS, steam_vent::initial());
        }
        load(&w);
        let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
        w.sounds.clear();
        assert!(!burner::offhand(&mut w, 7, held, Some([10.5, 65.5, 9.])));
        assert_eq!(lock().vessels[&id].cargo[0].state, STATES[start as usize]);
        assert!(burner::offhand(&mut w, 7, held, Some([10.5, 65.5, 11.])));
        assert!(try_interact_vessel(&mut w, 7, None, ""));
        assert_eq!(w.sounds.len(), 1);
        assert_eq!(lock().vessels[&id].body.burner_heat, 0);
        assert_eq!(lock().vessels[&id].cargo[0].state, STATES[finish]);
        assert_eq!(w.offhand.as_ref().unwrap().count(), 3);
        disassemble_vessel(&mut w, id, None).unwrap();
        assert_eq!(w.blocks[&POS], state(finish as u32));
        clear();
    }
}

#[test]
fn vessel_finishes_commit_before_sound_and_snapshot_without_changing_heat_or_inventory() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    for (start, finish, selector, sound) in [
        (161, 162, 33, "minecraft:block.copper.place"),
        (163, 160, 36, "minecraft:block.copper.place"),
        (116, 118, 14, "minecraft:block.soul_sand.place"),
        (117, 115, 13, "minecraft:block.netherrack.place"),
    ] {
        let data = Compound::from([
            ("SignalStrength".into(), Tag::Int(12)),
            ("ScrollValue".into(), Tag::Int(66)),
        ]);
        let mut w = World {
            feet: Some([10.5, 65.5 - 1.62, 8.5]),
            blocks: [(POS, state(start))].into(),
            held: ItemStack::new(api::__private::parts_installation::item_key(selector), 3),
            online: vec![player],
            signal: 9,
            ..Default::default()
        };
        if start >= 160 {
            w.contents.insert(POS, data.clone());
        }
        load(&w);
        let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
        w.sent.clear();
        w.sounds.clear();
        w.sound_params.clear();
        let held = held_item_id(&w, player);
        let click = |w: &mut World| assert!(try_interact_vessel(w, 7, None, &held));
        let heat = || {
            let s = lock();
            let body = &s.vessels[&id].body;
            (body.burner_heat, body.blocks[0].heat)
        };
        let initial_heat = heat();
        let saved = w.file.borrow().clone();
        w.deny_build = true;
        click(&mut w);
        w.deny_build = false;
        w.clip = Some([10, 65, 9]);
        click(&mut w);
        w.clip = None;
        w.refuse_save = true;
        click(&mut w);
        assert!(w.sounds.is_empty() && w.sent.is_empty());
        assert_eq!(*w.file.borrow(), saved);
        assert_eq!(lock().vessels[&id].cargo[0].state, STATES[start as usize]);
        w.refuse_save = false;
        click(&mut w);
        click(&mut w);
        assert_eq!(heat(), initial_heat);
        assert_eq!(w.held.as_ref().unwrap().count(), 3);
        assert_eq!(w.sounds, [sound]);
        assert_eq!(
            w.sound_params,
            [([10.5, 65.5, 10.5], SoundSource::Blocks, 1., 1.)]
        );
        let snapshots = w
            .sent
            .iter()
            .filter_map(|(_, bytes)| match ServerMsg::decode(&bytes.0) {
                Some(ServerMsg::Snapshot(s)) => Some(s),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(snapshots.len(), 1);
        assert_eq!(
            snapshots[0].blocks[0].state.as_deref(),
            Some(STATES[finish as usize])
        );
        clear();
        load(&w);
        disassemble_vessel(&mut w, id, None).unwrap();
        assert_eq!(w.blocks[&POS], state(finish));
        if start >= 160 {
            assert_eq!(w.contents[&POS], data);
        }
        clear();
    }
}
