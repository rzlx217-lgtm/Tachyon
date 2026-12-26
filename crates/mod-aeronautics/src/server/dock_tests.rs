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
    tick(&mut w);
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
    tick(&mut w);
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
fn lift_and_landing_commit_together_with_the_extension_index() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    tick(&mut w);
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
#[test]
fn ship_relocks_after_reload_shows_the_tip_to_a_late_joiner_and_falls_when_released() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let power = [14, 65, 10];
    place(&mut w, power, 72);
    lock().glued_boxes.insert(DIM.into(), vec![[OTHER, power]]);
    let (id, n) = assemble(&mut w, DIM, OTHER, None, None).unwrap();
    assert_eq!(n, 2);
    w.sounds.clear();
    tick(&mut w);
    assert_eq!(reading(&w), 15);
    assert_eq!(
        w.sounds
            .iter()
            .filter(|s| *s == "simulated:block.docking_connector.extend")
            .count(),
        2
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
    assert_eq!(snapshot.blocks.len(), 3);
    assert_eq!(snapshot.blocks[2].state.as_deref(), Some(STATES[71]));
    assert_eq!(snapshot.blocks[2].local, [-1, 0, 0]);
    assert_eq!(lock().vessels[&id].cargo.len(), 2);
    w.signal = 0;
    tick(&mut w);
    assert_eq!(reading(&w), 0);
    assert!(lock().vessels[&id].body.velocity[1] < -0.2);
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
