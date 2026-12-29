//! Exercise the actual UI payloads and Create Redstone Link network.
use super::*;

const HERE: Pos = [10, 65, 10];
const OTHER: Pos = [12, 65, 10];
const ITEM: &str = "create:flywheel";
const DING: &str = "simulated:block.linked_typewriter.ding";

fn setup() -> (World, u64) {
    with_keys(Compound::new())
}

fn with_keys(data: Compound) -> (World, u64) {
    let mut w = World {
        feet: Some([10.5, 63.50, 8.5]),
        online: [7, 8]
            .map(|id| {
                api::__private::game::player_ref(
                    api::EntityRef::new(api::WorldEpoch::new(1), id),
                    id as u128,
                )
            })
            .into(),
        held: ItemStack::new(api::__private::parts_installation::item_key(9), 1),
        blocks: [(HERE, state(165))].into(),
        contents: [(HERE, data)].into(),
        ..Default::default()
    };
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, HERE, None).unwrap();
    w.sent.clear();
    w.sounds.clear();
    w.sound_params.clear();
    assert!(try_interact_vessel(&mut w, 7, None, ITEM));
    assert!(
        matches!(ServerMsg::decode(&w.sent[0].1.0),Some(ServerMsg::OpenLinkedTypewriter {vessel_id, block_index: 0, ..}) if vessel_id == id)
    );
    (w, id)
}

fn key(w: &mut World, uuid: u128, id: u64, key: u8, pressed: bool) {
    on_client_packet(
        w,
        uuid,
        &ClientMsg::TypewriterKey {
            vessel_id: id,
            block_index: 0,
            key,
            pressed,
        }
        .encode(),
    );
}
fn bind(w: &mut World, uuid: u128, id: u64, key: u8, item: &str) {
    on_client_packet(
        w,
        uuid,
        &ClientMsg::SetTypewriterFrequency {
            vessel_id: id,
            block_index: 0,
            key,
            slot: 0,
            item_id: item.into(),
        }
        .encode(),
    );
}
fn close(w: &mut World, uuid: u128, id: u64) {
    on_client_packet(
        w,
        uuid,
        &ClientMsg::CloseTypewriter {
            vessel_id: id,
            block_index: 0,
        }
        .encode(),
    );
}
fn transmissions() -> Vec<(Pos, i32)> {
    let mut entries = mod_create::link_transmitters(0, (ITEM, -1), ("", -1));
    entries.sort();
    entries
}

#[test]
fn only_the_controller_can_edit_press_or_end_a_session() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, id) = setup();
    assert!(try_interact_vessel(&mut w, 8, None, ITEM));
    assert_eq!(w.sent.len(), 1);
    bind(&mut w, 8, id, 0, ITEM);
    bind(&mut w, 7, id, 0, "minecraft:stone");
    assert!(
        lock().vessels[&id].body.blocks[0]
            .typewriter_frequencies
            .is_empty()
    );
    bind(&mut w, 7, id, 0, ITEM);
    key(&mut w, 8, id, 0, true);
    assert!(transmissions().is_empty());
    key(&mut w, 7, id, 0, true);
    key(&mut w, 8, id, 0, false);
    close(&mut w, 8, id);
    player_logged_out(&mut w, 8);
    assert_eq!(transmissions(), [(HERE, 15)]);
    assert_eq!(
        w.sounds,
        [
            "create:controller_put",
            "simulated:block.linked_typewriter.tap"
        ]
    );
    close(&mut w, 7, id);
    close(&mut w, 7, id);
    key(&mut w, 7, id, 0, true);
    assert!(transmissions().is_empty());
    assert!(
        lock().vessels[&id].body.blocks[0]
            .typewriter_pressed
            .is_empty()
    );
    assert_eq!(w.sounds[2..], [DING]);
    for i in [0, 2] {
        let (at, source, volume, pitch) = w.sound_params[i];
        assert_eq!(at, [10.5, 65.5, 10.5]);
        assert_eq!(source, api::SoundSource::Blocks);
        assert_eq!(volume, 1.0);
        assert!((0.95..=1.05).contains(&pitch));
    }
    assert!(try_interact_vessel(&mut w, 8, None, ITEM));
    key(&mut w, 8, id, 0, true);
    assert_eq!(transmissions(), [(HERE, 15)]);
    player_logged_out(&mut w, 8);
    assert!(transmissions().is_empty());
    clear();
}

#[test]
fn shared_frequencies_follow_the_hull_until_the_last_key_or_the_reach_boundary() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, id) = setup();
    key(&mut w, 7, id, 0, true);
    bind(&mut w, 7, id, 0, ITEM);
    bind(&mut w, 7, id, 1, ITEM);
    key(&mut w, 7, id, 1, true);
    key(&mut w, 7, id, 0, false);
    assert_eq!(transmissions(), [(HERE, 15)]);
    bind(&mut w, 7, id, 1, "");
    assert!(transmissions().is_empty());
    bind(&mut w, 7, id, 1, ITEM);
    lock().vessels.get_mut(&id).unwrap().body.position[0] += 2.0;
    typewriter::tick(&mut w, DIM);
    assert_eq!(transmissions(), [(OTHER, 15)]);
    w.reach = Some(6.0);
    w.feet = Some([12.5, 63.88, 4.501]);
    typewriter::tick(&mut w, DIM);
    assert_eq!(transmissions(), [(OTHER, 15)]);
    w.feet = Some([12.5, 63.88, 4.5]);
    typewriter::tick(&mut w, DIM);
    assert!(transmissions().is_empty());
    assert_eq!(w.sounds.iter().filter(|s| s.as_str() == DING).count(), 1);
    assert_eq!(
        ServerMsg::decode(&w.sent.last().unwrap().1.0),
        Some(ServerMsg::CloseTypewriter {
            vessel_id: id,
            block_index: 0
        })
    );
    clear();
}

#[test]
fn switching_machines_and_landing_only_release_committed_changes() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, id) = setup();
    bind(&mut w, 7, id, 0, ITEM);
    key(&mut w, 7, id, 0, true);
    w.blocks.insert(OTHER, state(165));
    w.contents.insert(OTHER, Compound::new());
    let (other, _) = assemble_at(&mut w, DIM, OTHER, None).unwrap();
    w.feet = Some([12.5, 63.50, 8.5]);
    assert!(try_interact_vessel(&mut w, 7, None, ITEM));
    assert!(transmissions().is_empty());
    assert!(
        lock().vessels[&id].body.blocks[0]
            .typewriter_pressed
            .is_empty()
    );
    close(&mut w, 7, id);
    bind(&mut w, 7, other, 0, ITEM);
    key(&mut w, 7, other, 0, true);
    w.refuse_save = true;
    assert!(disassemble_vessel(&mut w, other, None).is_err());
    assert_eq!(transmissions(), [(OTHER, 15)]);
    w.refuse_save = false;
    disassemble_vessel(&mut w, other, None).unwrap();
    assert!(transmissions().is_empty());
    assert_eq!(w.sounds.iter().filter(|s| s.as_str() == DING).count(), 2);
    clear();
}

#[test]
fn reloading_a_world_keeps_bindings_but_releases_keys_and_ownership() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, id) = setup();
    bind(&mut w, 7, id, 0, ITEM);
    key(&mut w, 7, id, 0, true);
    save(&w);
    load(&w);
    assert!(transmissions().is_empty());
    assert!(
        lock().vessels[&id].body.blocks[0]
            .typewriter_pressed
            .is_empty()
    );
    assert!(try_interact_vessel(&mut w, 8, None, ITEM));
    key(&mut w, 8, id, 0, true);
    assert_eq!(transmissions(), [(HERE, 15)]);
    clear();
    assert!(transmissions().is_empty());
}

#[test]
fn landing_keeps_foreign_keys_and_untouched_stacks_through_a_rebuild() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let foreign = Tag::Compound(Compound::from([
        ("GLFWKey".into(), Tag::Int(342)),
        ("Extra".into(), Tag::Int(37)),
    ]));
    let dyed = Tag::Compound(Compound::from([
        ("id".into(), Tag::String("minecraft:leather_helmet".into())),
        (
            "components".into(),
            Tag::Compound(Compound::from([(
                "minecraft:dyed_color".into(),
                Tag::Int(0x123456),
            )])),
        ),
    ]));
    let q = Tag::Compound(Compound::from([
        ("GLFWKey".into(), Tag::Int(81)),
        ("FirstItem".into(), Tag::Compound(Compound::new())),
        ("SecondItem".into(), dyed.clone()),
    ]));
    let (mut w, id) = with_keys(Compound::from([
        ("Keys".into(), Tag::List(vec![foreign.clone(), q])),
        ("CurrentUser".into(), Tag::IntArray(vec![1, 2, 3, 4])),
        ("typedEntry".into(), Tag::String("saved".into())),
    ]));
    let Some(ServerMsg::OpenLinkedTypewriter { frequencies, .. }) =
        ServerMsg::decode(&w.sent[0].1.0)
    else {
        panic!()
    };
    assert_eq!(frequencies[10], ["", "minecraft:leather_helmet"]);
    bind(&mut w, 7, id, 10, ITEM);
    key(&mut w, 7, id, 10, true);
    let helmet =
        |rgb| mod_create::link_transmitters(0, (ITEM, -1), ("minecraft:leather_helmet", rgb));
    assert_eq!(helmet(0x123456), [(HERE, 15)]);
    assert!(helmet(-1).is_empty());
    key(&mut w, 7, id, 10, false);
    assert!(helmet(0x123456).is_empty());
    bind(&mut w, 7, id, 36, ITEM);
    key(&mut w, 7, id, 36, true);
    w.refuse_save = true;
    bind(&mut w, 7, id, 36, "");
    assert_eq!(transmissions(), [(HERE, 15)]);
    w.refuse_save = false;
    w.refuse_keys = true;
    assert!(disassemble_vessel(&mut w, id, None).is_err());
    assert_eq!(w.blocks[&HERE], state(0));
    assert!(!w.contents.contains_key(&HERE));
    assert_eq!(transmissions(), [(HERE, 15)]);
    w.refuse_keys = false;
    disassemble_vessel(&mut w, id, None).unwrap();
    let data = &w.contents[&HERE];
    assert!(!data.contains_key(&"CurrentUser".into()));
    assert_eq!(data[&"typedEntry".into()], Tag::String("saved".into()));
    let Tag::List(keys) = &data[&"Keys".into()] else {
        panic!()
    };
    assert_eq!(keys[0], foreign);
    let Tag::Compound(q) = &keys[1] else { panic!() };
    assert_eq!(q[&"SecondItem".into()], dyed);
    let Tag::Compound(space) = &keys[2] else {
        panic!()
    };
    assert_eq!(space[&"GLFWKey".into()], Tag::Int(32));
    assert_eq!(
        space[&"FirstItem".into()],
        Tag::Compound(Compound::from([
            ("id".into(), Tag::String(ITEM.into())),
            ("count".into(), Tag::Int(1))
        ]))
    );
    let (new, _) = assemble_at(&mut w, DIM, HERE, None).unwrap();
    assert!(try_interact_vessel(&mut w, 8, None, ITEM));
    key(&mut w, 8, new, 36, true);
    assert_eq!(transmissions(), [(HERE, 15)]);
    bind(&mut w, 8, new, 36, "");
    assert!(transmissions().is_empty());
    disassemble_vessel(&mut w, new, None).unwrap();
    let Tag::List(keys) = &w.contents[&HERE][&"Keys".into()] else {
        panic!()
    };
    assert_eq!(keys.len(), 2);
    clear();
}

#[test]
fn ships_saved_before_the_block_entity_upgrade_land_their_number_keys() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, id) = setup();
    {
        let mut guard = lock();
        let v = guard.vessels.get_mut(&id).unwrap();
        v.cargo[0] = Cell::empty(state(165)).pack(&w).unwrap();
        v.body.blocks[0].typewriter_frequencies = vec![[String::new(), ITEM.into()]];
    }
    save(&w);
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    let Tag::List(keys) = &w.contents[&HERE][&"Keys".into()] else {
        panic!()
    };
    let Tag::Compound(first) = &keys[0] else {
        panic!()
    };
    assert_eq!(first[&"GLFWKey".into()], Tag::Int(49));
    assert_eq!(first[&"FirstItem".into()], Tag::Compound(Compound::new()));
    let Tag::Compound(second) = &first[&"SecondItem".into()] else {
        panic!()
    };
    assert_eq!(second[&"id".into()], Tag::String(ITEM.into()));
    clear();
}

fn ground_world() -> World {
    let (mut w, id) = setup();
    disassemble_vessel(&mut w, id, None).unwrap();
    w.sent.clear();
    w.sounds.clear();
    w.comparator_updates.clear();
    w.offhand = w.held.take();
    w
}

fn click_ground(w: &mut World, uuid: u128) -> Flow {
    let stack = w.held.clone();
    let click = api::__private::parts_installation::block_click(
        api::LogicalSide::Server,
        api::LevelDimension::Overworld,
        HERE,
        api::BlockHit::new([10.5, 65.2, 10.], [0, 0, -1], false),
        Hand::Main,
        stack.as_ref(),
        (uuid, uuid as i32),
    );
    right_click_block(
        w,
        &mut RightClickBlockEvent {
            click: &click,
            use_block: &mut api::TriState::Default,
            use_item: &mut api::TriState::Default,
            cancellation_result: &mut InteractionResult::Pass,
            cancelled: false,
        },
    )
}

fn ground_session(w: &mut World, uuid: u128) -> u32 {
    assert_eq!(click_ground(w, uuid), Flow::Cancel);
    let Some(ServerMsg::OpenLinkedTypewriter {
        vessel_id: 0,
        block_index,
        held_item,
        ..
    }) = ServerMsg::decode(&w.sent.last().unwrap().1.0)
    else {
        panic!()
    };
    assert_eq!(held_item, ITEM);
    block_index
}

fn ground_key(w: &mut World, uuid: u128, session: u32, pressed: bool) {
    on_client_packet(
        w,
        uuid,
        &ClientMsg::TypewriterKey {
            vessel_id: 0,
            block_index: session,
            key: 10,
            pressed,
        }
        .encode(),
    );
}
fn ground_bind(w: &mut World, session: u32, item: &str) {
    on_client_packet(
        w,
        7,
        &ClientMsg::SetTypewriterFrequency {
            vessel_id: 0,
            block_index: session,
            key: 10,
            slot: 0,
            item_id: item.into(),
        }
        .encode(),
    );
}
fn comparator(w: &World) -> i32 {
    let mut event = api::AnalogOutputEvent {
        dimension: api::LevelDimension::Overworld,
        pos: api::BlockPos::new(10, 65, 10),
        state: w.blocks[&HERE],
        face: api::Direction::East,
        output: -1,
    };
    api::BlockPart::analog_output(&typewriter::Keyboard, w, &mut event);
    event.output
}

#[test]
fn a_ground_session_drives_the_comparator_and_persists_only_accepted_bindings() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = ground_world();
    w.held = w.offhand.clone();
    assert_eq!(click_ground(&mut w, 7), Flow::Continue);
    w.held = None;
    w.refuse_block = Some(HERE);
    click_ground(&mut w, 7);
    assert!(w.sent.is_empty());
    w.refuse_block = None;
    let session = ground_session(&mut w, 7);
    assert_eq!(comparator(&w), 15);
    assert_eq!(click_ground(&mut w, 8), Flow::Cancel);
    assert_eq!(w.sent.len(), 1);
    ground_bind(&mut w, session, ITEM);
    ground_key(&mut w, 8, session, true);
    assert!(transmissions().is_empty());
    ground_key(&mut w, 7, session, true);
    assert_eq!(transmissions(), [(HERE, 15)]);
    w.refuse_keys = true;
    ground_bind(&mut w, session, "");
    assert_eq!(transmissions(), [(HERE, 15)]);
    w.refuse_keys = false;
    ground_key(&mut w, 7, session, false);
    assert!(transmissions().is_empty());
    assert_eq!(comparator(&w), 15);
    w.refuse_block = Some(HERE);
    assert_eq!(click_ground(&mut w, 7), Flow::Cancel);
    w.refuse_block = None;
    typewriter::tick(&mut w, "minecraft:the_nether");
    assert_eq!(comparator(&w), 15);
    typewriter::tick(&mut w, DIM);
    assert_eq!(comparator(&w), 0);
    assert_eq!(w.comparator_updates, [HERE, HERE]);
    let next = ground_session(&mut w, 7);
    ground_key(&mut w, 7, session, true);
    assert!(transmissions().is_empty());
    ground_key(&mut w, 7, next, true);
    assert_eq!(transmissions(), [(HERE, 15)]);
    player_logged_out(&mut w, 7);
    assert_eq!(comparator(&w), 0);
    assert!(transmissions().is_empty());
    clear();
}

#[test]
fn an_undelivered_screen_leaves_the_ground_keyboard_free_and_unpowered() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = ground_world();
    w.refuse_payload = true;
    click_ground(&mut w, 7);
    assert!(w.sounds.is_empty());
    assert_eq!(comparator(&w), 0);
    w.refuse_payload = false;
    ground_session(&mut w, 8);
    assert_eq!(comparator(&w), 15);
    clear();
}

#[test]
fn lifting_a_controlled_keyboard_moves_the_keys_and_only_ends_control_on_commit() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = ground_world();
    let session = ground_session(&mut w, 7);
    ground_bind(&mut w, session, ITEM);
    ground_key(&mut w, 7, session, true);
    w.refuse_save = true;
    assert!(assemble_at(&mut w, DIM, HERE, None).is_err());
    typewriter::tick(&mut w, DIM);
    assert_eq!(transmissions(), [(HERE, 15)]);
    assert_eq!(comparator(&w), 15);
    w.refuse_save = false;
    let (id, _) = assemble_at(&mut w, DIM, HERE, None).unwrap();
    assert!(transmissions().is_empty());
    assert_eq!(w.sounds.iter().filter(|s| s.as_str() == DING).count(), 1);
    assert_eq!(
        lock().vessels[&id].body.blocks[0].typewriter_frequencies[10],
        [ITEM, ""]
    );
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(comparator(&w), 0);
    let session = ground_session(&mut w, 8);
    ground_key(&mut w, 8, session, true);
    assert_eq!(transmissions(), [(HERE, 15)]);
    let level = w.level(DIM).unwrap();
    for s in [0, 165] {
        w.level_set_block(level, HERE, state(s), BlockUpdateFlags::CLIENTS)
            .unwrap();
    }
    typewriter::tick(&mut w, DIM);
    assert!(transmissions().is_empty());
    assert_eq!(comparator(&w), 0);
    assert!(w.contents[&HERE].is_empty());
    clear();
}

#[test]
fn dye_is_bound_from_the_opening_stack_and_survives_ground_to_ship_transfer() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = ground_world();
    let coloured = |w: &World, rgb| {
        ItemStack::from_nbt(
            w,
            &Compound::from([
                ("id".into(), Tag::String(ITEM.into())),
                ("count".into(), Tag::Int(4)),
                (
                    "components".into(),
                    Tag::Compound(Compound::from([
                        (
                            "minecraft:dyed_color".into(),
                            Tag::Compound(Compound::from([("rgb".into(), Tag::Int(rgb))])),
                        ),
                        (
                            "minecraft:custom_name".into(),
                            Tag::String("private-name".into()),
                        ),
                    ])),
                ),
            ]),
        )
        .unwrap()
    };
    let tx = |rgb| mod_create::link_transmitters(0, (ITEM, rgb), ("", -1));
    w.offhand = Some(coloured(&w, 0xa03c11));
    let session = ground_session(&mut w, 7);
    w.offhand = Some(coloured(&w, 0x225588));
    ground_bind(&mut w, session, ITEM);
    ground_key(&mut w, 7, session, true);
    assert_eq!(tx(0xa03c11), [(HERE, 15)]);
    assert!(tx(0x225588).is_empty() && transmissions().is_empty());
    let (id, _) = assemble_at(&mut w, DIM, HERE, None).unwrap();
    assert!(tx(0xa03c11).is_empty());
    w.held = w.offhand.take();
    assert!(try_interact_vessel(&mut w, 8, None, ITEM));
    key(&mut w, 8, id, 10, true);
    assert_eq!(tx(0xa03c11), [(HERE, 15)]);
    w.refuse_save = true;
    bind(&mut w, 8, id, 10, ITEM);
    assert_eq!(tx(0xa03c11), [(HERE, 15)]);
    w.refuse_save = false;
    bind(&mut w, 8, id, 10, ITEM);
    assert!(tx(0xa03c11).is_empty());
    assert_eq!(tx(0x225588), [(HERE, 15)]);
    assert!(
        w.sent
            .iter()
            .all(|(_, packet)| !packet.0.windows(12).any(|s| s == b"private-name"))
    );
    disassemble_vessel(&mut w, id, None).unwrap();
    assert!(tx(0x225588).is_empty());
    let Tag::List(entries) = &w.contents[&HERE][&"Keys".into()] else {
        panic!()
    };
    let Tag::Compound(pair) = &entries[0] else {
        panic!()
    };
    let Tag::Compound(first) = &pair[&"FirstItem".into()] else {
        panic!()
    };
    assert_eq!(first[&"count".into()], Tag::Int(1));
    assert_eq!(w.held.as_ref().unwrap().count(), 4);
    w.offhand = w.held.take();
    let session = ground_session(&mut w, 7);
    ground_key(&mut w, 7, session, true);
    assert_eq!(tx(0x225588), [(HERE, 15)]);
    clear();
    assert!(tx(0x225588).is_empty());
}
