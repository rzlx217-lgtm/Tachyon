use super::*;
use mod_api::UseItemOnEvent;

const POS: Pos = [10, 65, 10];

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
