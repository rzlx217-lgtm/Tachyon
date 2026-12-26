use super::*;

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

    world.signal = 0;
    burner::queue(DIM, POS);
    burner::tick(&mut world, level, DIM);
    assert_eq!(world.blocks[&POS], state(115));
    assert!(!lock().burner_heat.contains_key(&(DIM.into(), POS)));
    assert_eq!(world.sounds[1], "minecraft:block.fire.extinguish");

    world.blocks.insert(POS, state(1));
    burner::queue(DIM, POS);
    burner::tick(&mut world, level, DIM);
    assert!(!lock().burner_heat.contains_key(&(DIM.into(), POS)));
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
