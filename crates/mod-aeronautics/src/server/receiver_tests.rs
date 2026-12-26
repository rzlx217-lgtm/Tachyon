//! End-to-end checks using the Create network, real NBT and the transfer host.
use super::*;
use crate::interact::VesselHit;

const POS: Pos = [10, 65, 10];
const SUPPORT: Pos = [10, 65, 11];
const TX: Pos = [10, 65, -26];
const FIRST: &str = "offroad:tire";
const LAST: &str = "create:flywheel";

fn data() -> Compound {
    let slot = |id: &str| {
        Tag::Compound(Compound::from([
            ("id".into(), Tag::String(id.into())),
            ("count".into(), Tag::Int(1)),
        ]))
    };
    Compound::from([
        ("FrequencyFirst".into(), slot(FIRST)),
        ("FrequencyLast".into(), slot(LAST)),
        ("Marker".into(), Tag::Int(17)),
    ])
}

fn emitted(w: &World, face: api::Direction, direct: bool) -> i32 {
    let mut event = api::BlockSignalEvent {
        dimension: api::LevelDimension::Overworld,
        pos: api::BlockPos::new(10, 65, 10),
        state: w.blocks[&POS],
        face,
        direct,
        signal: -1,
    };
    let kind = if w.blocks[&POS] == state(112) {
        receiver::DIRECTIONAL
    } else {
        receiver::MODULATING
    };
    api::BlockPart::block_signal(&receiver::Receiver(kind), w, &mut event);
    event.signal
}

#[test]
fn both_receivers_accept_only_the_ordered_pair_in_this_level_and_power_the_support_directly() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for (off, on, strength) in [(111, 112, 15), (113, 114, 8)] {
        let mut w = World::default();
        w.blocks.extend([(POS, state(off)), (SUPPORT, state(1))]);
        load(&w);
        let mut nbt = data();
        mod_create::manual_entry_add(1, FIRST, LAST, TX);
        mod_create::manual_entry_add(0, LAST, FIRST, TX);
        receiver::tick_world(&mut w, POS, &mut nbt);
        mod_create::manual_entry_remove(0, LAST, FIRST, TX);
        mod_create::manual_entry_remove(1, FIRST, LAST, TX);
        assert_eq!(w.blocks[&POS], state(off));
        assert_eq!(receiver::output(&nbt), 0);
        w.neighbor_updates.clear();
        mod_create::manual_entry_add(0, FIRST, LAST, TX);
        let changed = receiver::tick_world(&mut w, POS, &mut nbt);
        let repeated = receiver::tick_world(&mut w, POS, &mut nbt);
        mod_create::manual_entry_remove(0, FIRST, LAST, TX);
        assert!(changed && !repeated);
        assert_eq!(w.blocks[&POS], state(on));
        assert_eq!(w.neighbor_updates, [POS, SUPPORT]);
        let kind = if on == 112 {
            receiver::DIRECTIONAL
        } else {
            receiver::MODULATING
        };
        let part = receiver::Receiver(kind);
        for state_id in [off, on] {
            let mut event = api::IsSignalSourceEvent {
                state: state(state_id),
                source: state_id == off,
            };
            api::BlockPart::is_signal_source(&part, &w, &mut event);
            assert_eq!(event.source, state_id == on);
        }
        for direction in api::Direction::ALL.into_iter().map(Some).chain([None]) {
            let mut event = api::ShouldRedstoneWireConnectToEvent {
                dimension: api::LevelDimension::Overworld,
                pos: api::BlockPos::new(10, 65, 10),
                state: state(on),
                direction,
                connected: direction.is_none(),
            };
            api::BlockPart::should_redstone_wire_connect_to(&part, &w, &mut event);
            assert_eq!(event.connected, direction.is_some());
        }
        for face in api::Direction::ALL {
            assert_eq!(emitted(&w, face, false), strength);
            assert_eq!(
                emitted(&w, face, true),
                if face == api::Direction::South {
                    strength
                } else {
                    0
                }
            );
        }
        assert!(receiver::tick_world(&mut w, POS, &mut nbt));
        assert_eq!(w.blocks[&POS], state(off));
        assert_eq!(emitted(&w, api::Direction::South, true), 0);
        assert_eq!(nbt[&"Marker".into()], Tag::Int(17));
        clear();
    }
}

#[test]
fn a_lost_support_breaks_the_receiver_and_clears_power_but_unloaded_cells_wait() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for on in [112, 114] {
        let mut w = World::default();
        w.blocks.insert(POS, state(on));
        let mut nbt = data();
        nbt.insert("Receive".into(), Tag::Int(9));
        w.contents.insert(POS, nbt.clone());
        load(&w);
        let level = EntitiesHost::level(&w, DIM).unwrap();
        receiver::transferred(&mut w, level, &[(POS, state(on))]);
        assert_eq!(emitted(&w, api::Direction::East, false), 9);
        let far = [512, 65, 10];
        w.blocks.insert(far, state(on));
        assert!(!receiver::tick_world(&mut w, far, &mut nbt));
        assert_eq!(w.blocks[&far], state(on));
        assert!(!receiver::tick_world(&mut w, POS, &mut nbt));
        assert_eq!(w.blocks[&POS], state(0));
        assert!(!w.contents.contains_key(&POS));
        w.blocks.insert(POS, state(on));
        assert_eq!(emitted(&w, api::Direction::East, false), 0);
        clear();
    }
}

fn step(w: &mut World, v: &mut ActiveVessel) {
    aeronautics_physics::rapier_world::prepare_onboard(&mut v.body, None);
    sublevel::Batch::capture(v)
        .tick(w, &mut v.body)
        .unwrap()
        .apply(v);
}

#[test]
fn rotating_a_receiver_changes_the_observed_angle_and_landing_restores_its_output() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.extend([(POS, state(111)), (SUPPORT, state(1))]);
    w.contents.insert(POS, data());
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    assert_eq!(
        v.body.blocks.len(),
        2,
        "a lifted receiver carries its support"
    );
    let i = v
        .body
        .blocks
        .iter()
        .position(|b| b.id == receiver::DIRECTIONAL)
        .unwrap();
    mod_create::manual_entry_add(0, FIRST, LAST, TX);
    let initial = v.body.orientation;
    let signal = |v: &ActiveVessel| v.body.blocks[i].machine.as_ref().unwrap().signal;
    step(&mut w, &mut v);
    let forward = signal(&v);
    v.body.orientation = aeronautics_physics::math::quat_from_euler(std::f64::consts::PI, 0., 0.);
    step(&mut w, &mut v);
    let away = signal(&v);
    v.body.orientation = initial;
    step(&mut w, &mut v);
    mod_create::manual_entry_remove(0, FIRST, LAST, TX);
    assert_eq!((forward, away, signal(&v)), (15, 0, 15));
    assert!(v.body.blocks[i].powered);
    lock().vessels.insert(id, v);
    persist(&w, &lock()).unwrap();
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(112));
    assert_eq!(w.contents[&POS][&"Marker".into()], Tag::Int(17));
    assert_eq!(emitted(&w, api::Direction::South, true), 15);
    clear();
}

#[test]
fn ground_clicks_prioritize_frequency_slots_then_open_only_the_modulating_receiver() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut w = World::default();
    w.online.push(player);
    w.blocks.extend([(POS, state(113)), (SUPPORT, state(1))]);
    w.contents.insert(POS, data());
    load(&w);
    let level = EntitiesHost::level(&w, DIM).unwrap();
    let use_block = |w: &mut World, point, item: Option<&ItemStack>| {
        let click = api::__private::parts_installation::block_click(
            api::LogicalSide::Server,
            api::LevelDimension::Overworld,
            POS,
            api::BlockHit::new(point, [0, 0, -1], false),
            Hand::Main,
            item,
            (7, 7),
        );
        receiver::interact_world(
            w,
            player,
            level,
            POS,
            &RightClickBlockEvent {
                click: &click,
                use_block: &mut api::TriState::Default,
                use_item: &mut api::TriState::Default,
                cancellation_result: &mut InteractionResult::Pass,
                cancelled: false,
            },
        )
    };
    let upper = [10.6875, 65.8125, 10.8125];
    let mut item = ItemStack::new(api::__private::parts_installation::item_key(4), 7).unwrap();
    item.set_damage(4);
    let center = [10.5, 65.5, 10.8125];
    w.feet = Some([10.5, 65., 8.5]);
    let typewriter = ItemStack::new(api::__private::parts_installation::item_key(10), 1).unwrap();
    assert!(!use_block(&mut w, center, Some(&typewriter)));
    w.blocks.insert(POS, state(111));
    assert!(!use_block(&mut w, center, None));
    w.blocks.insert(POS, state(113));
    w.deny_build = true;
    assert!(!use_block(&mut w, center, None));
    assert!(!use_block(&mut w, upper, Some(&item)));
    w.deny_build = false;
    w.sneaking = true;
    assert!(!use_block(&mut w, upper, Some(&item)));
    assert!(!use_block(&mut w, center, Some(&item)));
    w.sneaking = false;
    assert!(w.sent.is_empty());
    for held in [None, Some(&item)] {
        assert!(use_block(&mut w, center, held));
        let (uuid, packet) = w.sent.pop().unwrap();
        assert_eq!(uuid, 7);
        assert_eq!(
            ServerMsg::decode(&packet.0),
            Some(ServerMsg::OpenReceiverRange {
                dimension: DIM.into(),
                pos: POS,
                range: [8, 64],
                closest: 256.,
            })
        );
    }
    assert_eq!(w.contents[&POS], data());
    w.held = Some(item.clone());
    assert!(use_block(&mut w, upper, Some(&item)));
    assert_eq!(w.held, Some(item));
    let Tag::Compound(copy) = &w.contents[&POS][&"FrequencyFirst".into()] else {
        panic!()
    };
    let filter = ItemStack::from_nbt(&w, copy).unwrap();
    assert_eq!((filter.count(), filter.damage()), (1, 4));
    assert_eq!(
        w.contents[&POS][&"FrequencyLast".into()],
        data()[&"FrequencyLast".into()]
    );
    w.held = None;
    assert!(use_block(&mut w, upper, None));
    assert_eq!(
        w.contents[&POS][&"FrequencyFirst".into()],
        Tag::Compound(Compound::new())
    );
    assert_eq!(w.synced, [POS, POS]);
    assert!(w.sent.is_empty());
    clear();
}

#[test]
fn changing_a_vessel_slot_rolls_back_on_refused_save_then_persists_across_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    w.online.push(player);
    w.blocks.extend([(POS, state(113)), (SUPPORT, state(1))]);
    w.contents.insert(POS, data());
    load(&w);
    // Follow the same attachment in reverse. A block touching the side stays put.
    let side = [9, 65, 10];
    w.blocks.insert(side, state(2));
    let (id, _) = assemble_at(&mut w, DIM, SUPPORT, None).unwrap();
    assert_eq!(w.blocks[&side], state(2));
    let (index, local) = {
        let guard = lock();
        assert_eq!(guard.vessels[&id].body.blocks.len(), 2);
        let (i, cell) = guard.vessels[&id]
            .body
            .blocks
            .iter()
            .enumerate()
            .find(|(_, b)| b.id == receiver::MODULATING)
            .unwrap();
        (i, cell.local)
    };
    let hit = VesselHit {
        vessel_id: id,
        block_index: index,
        local,
        local_point: v_add(local.map(f64::from), [0.6875, 0.1875, 0.8125]),
        hit_face: Some(Dir::North),
        block_id: receiver::MODULATING.into(),
        distance: 1.,
    };
    w.sent.clear();
    w.sounds.clear();
    w.refuse_save = true;
    assert!(receiver::onboard(&mut w, player, DIM, &hit));
    let old = lock().vessels[&id].cargo[index].data().unwrap().unwrap();
    assert_eq!(
        old[&"FrequencyLast".into()],
        data()[&"FrequencyLast".into()]
    );
    assert!(w.sent.is_empty() && w.sounds.is_empty());
    w.refuse_save = false;
    assert!(receiver::onboard(&mut w, player, DIM, &hit));
    let Some(ServerMsg::ReceiverVisuals { vessel_id, visuals }) =
        ServerMsg::decode(&w.sent.pop().unwrap().1.0)
    else {
        panic!()
    };
    assert_eq!(vessel_id, id);
    assert_eq!(visuals[&local].items[0].as_ref().unwrap().id, FIRST);
    assert!(visuals[&local].items[1].is_none());
    assert!(w.sent.is_empty(), "slot edits do not resend the hull");
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    let saved = &w.contents[&POS];
    assert_eq!(
        saved[&"FrequencyLast".into()],
        Tag::Compound(Compound::new())
    );
    assert_eq!(
        saved[&"FrequencyFirst".into()],
        data()[&"FrequencyFirst".into()]
    );
    clear();
}

#[test]
fn ground_range_checks_authority_and_squared_reach_before_a_single_save() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut w = World::default();
    w.online.push(player);
    w.blocks.extend([(POS, state(113)), (SUPPORT, state(1))]);
    w.contents.insert(POS, data());
    load(&w);
    let packet = |pos, range| {
        ClientMsg::SetReceiverRange {
            dimension: DIM.into(),
            pos,
            range,
        }
        .encode()
    };
    let edit = |w: &mut World, range| on_client_packet(w, 7, &packet(POS, range));
    let range = [1, 256];
    // Two vertical blocks and four horizontal blocks from the bottom centre.
    w.feet = Some([14.5, 67.001, 10.5]);
    edit(&mut w, range);
    w.feet = Some([14.5, 67., 10.5]);
    w.deny_build = true;
    edit(&mut w, range);
    w.deny_build = false;
    on_client_packet(&mut w, 8, &packet(POS, range));
    let stale = ClientMsg::SetReceiverRange {
        dimension: "minecraft:the_nether".into(),
        pos: POS,
        range,
    };
    on_client_packet(&mut w, 7, &stale.encode());
    w.blocks.insert(POS, state(111));
    edit(&mut w, range);
    w.blocks.insert(POS, state(113));
    for invalid in [[0, 1], [1, 257], [65, 64]] {
        edit(&mut w, invalid);
    }
    w.refuse_receiver = true;
    edit(&mut w, range);
    w.refuse_receiver = false;
    let unloaded = [512, 65, 10];
    w.feet = Some([512.5, 65., 10.5]);
    w.blocks.insert(unloaded, state(113));
    w.contents.insert(unloaded, data());
    on_client_packet(&mut w, 7, &packet(unloaded, range));
    assert_eq!(w.contents[&unloaded], data());
    assert_eq!(w.contents[&POS], data());
    assert!(w.synced.is_empty());
    w.feet = Some([14.5, 67., 10.5]);
    edit(&mut w, range);
    edit(&mut w, range);
    assert_eq!(w.synced, [POS]);
    let mut expected = data();
    expected.insert("MinRange".into(), Tag::Int(1));
    expected.insert("MaxRange".into(), Tag::Int(256));
    assert_eq!(w.contents[&POS], expected);
    edit(&mut w, [36, 36]);
    assert_eq!(w.synced, [POS, POS]);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    edit(&mut w, range);
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    expected.insert("MinRange".into(), Tag::Int(36));
    expected.insert("MaxRange".into(), Tag::Int(36));
    assert_eq!(w.contents[&POS], expected);
    let mut saved = w.contents[&POS].clone();
    mod_create::manual_entry_add(0, FIRST, LAST, TX);
    receiver::tick_world(&mut w, POS, &mut saved);
    mod_create::manual_entry_remove(0, FIRST, LAST, TX);
    assert_eq!(receiver::output(&saved), 15);
    assert_eq!(receiver::closest(&saved), 36.);
    clear();
}

fn lifted_receiver() -> (World, VesselHit) {
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let mut w = World::default();
    w.online.push(player);
    w.feet = Some([10.5, 65.5 - 1.62, 8.5]);
    w.blocks.extend([(POS, state(113)), (SUPPORT, state(1))]);
    w.contents.insert(POS, data());
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    w.sent.clear();
    let (eye, look) = pilot::eye_and_look(&w, player).unwrap();
    let hit =
        crate::interact::raycast_vessel_blocks(&[(id, &lock().vessels[&id].body)], eye, look, 4.5)
            .unwrap();
    assert_eq!(hit.block_id, receiver::MODULATING);
    (w, hit)
}

fn open_lifted(w: &mut World) -> u64 {
    assert!(try_interact_vessel(w, 7, None, ""));
    let (uuid, packet) = w.sent.pop().unwrap();
    assert_eq!(uuid, 7);
    let Some(ServerMsg::OpenVesselReceiver {
        session,
        dimension,
        range,
        reading,
    }) = ServerMsg::decode(&packet.0)
    else {
        panic!()
    };
    assert_eq!(dimension, DIM);
    assert_eq!(range, [8, 64]);
    assert_eq!((reading.closest, reading.powered), (256., false));
    session
}

fn edit_lifted(w: &mut World, session: u64, range: Option<[i32; 2]>) {
    on_client_packet(
        w,
        7,
        &ClientMsg::VesselReceiverRange { session, range }.encode(),
    );
}

#[test]
fn vessel_receiver_uses_the_raycast_and_updates_only_its_viewer_then_lands_with_both_limits() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, hit) = lifted_receiver();
    let (id, i) = (hit.vessel_id, hit.block_index);
    let player = w.online[0];
    w.held = ItemStack::new(api::__private::parts_installation::item_key(10), 1);
    assert!(!receiver::onboard(&mut w, player, DIM, &hit));
    w.held = None;
    w.sneaking = true;
    assert!(!receiver::onboard(&mut w, player, DIM, &hit));
    w.sneaking = false;
    w.deny_build = true;
    assert!(!receiver::onboard(&mut w, player, DIM, &hit));
    w.deny_build = false;
    assert!(w.sent.is_empty());
    let session = open_lifted(&mut w);
    w.refuse_save = true;
    edit_lifted(&mut w, session, Some([1, 256]));
    assert_eq!(lock().vessels[&id].cargo[i].data().unwrap(), Some(data()));
    assert_eq!(
        ServerMsg::decode(&w.sent.pop().unwrap().1.0),
        Some(ServerMsg::VesselReceiverUpdate {
            session,
            reading: None
        })
    );
    w.refuse_save = false;
    let session = open_lifted(&mut w);
    w.online.push(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 8),
        8,
    ));
    edit_lifted(&mut w, session, Some([36, 36]));
    edit_lifted(&mut w, session, Some([36, 36]));
    assert_eq!(w.sent.len(), 2, "each player gets one plate update");
    for (uuid, packet) in w.sent.drain(..) {
        assert!(matches!(uuid, 7 | 8));
        let Some(ServerMsg::ReceiverVisuals { vessel_id, visuals }) = ServerMsg::decode(&packet.0)
        else {
            panic!()
        };
        assert_eq!(vessel_id, id);
        assert_eq!(visuals[&hit.local].range, Some([36, 36]));
    }
    let mut v = lock().vessels.remove(&id).unwrap();
    mod_create::manual_entry_add(0, FIRST, LAST, TX);
    step(&mut w, &mut v);
    mod_create::manual_entry_remove(0, FIRST, LAST, TX);
    assert_eq!(v.body.blocks[i].machine.as_ref().unwrap().signal, 15);
    lock().vessels.insert(id, v);
    receiver::sync_editors(&mut w, DIM);
    receiver::sync_editors(&mut w, DIM);
    assert_eq!(w.sent.len(), 1);
    assert_eq!(w.sent[0].0, 7);
    assert_eq!(
        ServerMsg::decode(&w.sent[0].1.0),
        Some(ServerMsg::VesselReceiverUpdate {
            session,
            reading: Some(crate::net::ReceiverReading {
                closest: 36.,
                powered: true
            }),
        })
    );
    edit_lifted(&mut w, session, None);
    edit_lifted(&mut w, session, Some([1, 2]));
    assert_eq!(
        lock().vessels[&id].cargo[i].data().unwrap().unwrap()[&"MinRange".into()],
        Tag::Int(36)
    );
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    edit_lifted(&mut w, session, Some([1, 2]));
    let mut expected = data();
    expected.insert("MinRange".into(), Tag::Int(36));
    expected.insert("MaxRange".into(), Tag::Int(36));
    assert_eq!(w.contents[&POS], expected);
    clear();
}

#[test]
fn stale_vessel_edits_cannot_follow_a_replaced_cell_another_player_or_a_new_world() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, hit) = lifted_receiver();
    let (id, i) = (hit.vessel_id, hit.block_index);
    let old = open_lifted(&mut w);
    clear();
    load(&w);
    let fresh = open_lifted(&mut w);
    assert_ne!(old, fresh);
    let changed = Some([4, 9]);
    edit_lifted(&mut w, old, changed);
    w.online.push(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 8),
        8,
    ));
    on_client_packet(
        &mut w,
        8,
        &ClientMsg::VesselReceiverRange {
            session: fresh,
            range: changed,
        }
        .encode(),
    );
    for invalid in [[0, 1], [2, 257], [4, 3]] {
        edit_lifted(&mut w, fresh, Some(invalid));
    }
    w.deny_build = true;
    edit_lifted(&mut w, fresh, changed);
    w.deny_build = false;
    assert_eq!(lock().vessels[&id].cargo[i].data().unwrap(), Some(data()));
    for fault in 0..7 {
        let session = open_lifted(&mut w);
        let mut vessel = lock().vessels.remove(&id).unwrap();
        let before = vessel.clone();
        match fault {
            0 => vessel.body.blocks[i].local[0] += 1,
            1 => vessel.body.blocks[i].id = receiver::DIRECTIONAL.into(),
            2 => {
                vessel.body.blocks[i].facing = Facing::South;
                vessel.cargo[i].state = vessel.cargo[i].state.replace("north", "south");
            }
            3 => vessel.cargo[i].state = STATES[111].into(),
            4 => vessel.dimension = "minecraft:the_nether".into(),
            5 => vessel.body.position[0] += 7.,
            _ => vessel.body.id += 1,
        }
        lock().vessels.insert(id, vessel);
        edit_lifted(&mut w, session, changed);
        let rejected = lock().vessels.insert(id, before).unwrap();
        assert_eq!(rejected.cargo[i].data().unwrap(), Some(data()));
        assert_eq!(
            ServerMsg::decode(&w.sent.pop().unwrap().1.0),
            Some(ServerMsg::VesselReceiverUpdate {
                session,
                reading: None
            })
        );
        edit_lifted(&mut w, session, changed);
        assert_eq!(lock().vessels[&id].cargo[i].data().unwrap(), Some(data()));
    }
    let session = open_lifted(&mut w);
    disassemble_vessel(&mut w, id, None).unwrap();
    edit_lifted(&mut w, session, changed);
    assert_eq!(w.contents[&POS], data());
    clear();
}

#[test]
fn edits_follow_rotated_bottom_centre_and_require_loaded_terrain() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, hit) = lifted_receiver();
    let (id, i) = (hit.vessel_id, hit.block_index);
    let session = open_lifted(&mut w);
    let mut vessel = lock().vessels.remove(&id).unwrap();
    vessel.body.position = [31., 80., -10.];
    vessel.body.orientation = aeronautics_physics::math::quat_from_euler(0.25, 0.7, 0.4);
    let [x, y, z] = hit.local.map(f64::from);
    let bottom = vessel.body.local_to_world([x + 0.5, y, z + 0.5]);
    lock().vessels.insert(id, vessel);
    let current =
        || lock().vessels[&id].cargo[i].data().unwrap().unwrap()[&"MaxRange".into()].clone();
    w.feet = Some(v_add(bottom, [3.999, 2., 0.]));
    edit_lifted(&mut w, session, Some([8, 72]));
    assert_eq!(current(), Tag::Int(72));
    w.feet = Some(v_add(bottom, [4.001, 2., 0.]));
    edit_lifted(&mut w, session, Some([8, 89]));
    assert_eq!(current(), Tag::Int(72));
    // When riding, entity coordinates can still report the last place on
    // solid ground. The transformed seat, even on a second hull, owns reach.
    let seat = [31, 80, -10];
    let second = [32, 80, -10];
    w.blocks.extend([(seat, state(14)), (second, state(14))]);
    lock().glued_boxes.insert(DIM.into(), vec![[seat, second]]);
    let (chair, _) = assemble_at(&mut w, DIM, seat, Some(8)).unwrap();
    lock().board(7, DIM, chair, [1, 0, 0]).unwrap();
    let player = w.online[0];
    w.feet = Some([0.; 3]);
    assert!(receiver::onboard(&mut w, player, DIM, &hit));
    let Some(ServerMsg::OpenVesselReceiver { session, .. }) =
        ServerMsg::decode(&w.sent.pop().unwrap().1.0)
    else {
        panic!()
    };
    edit_lifted(&mut w, session, Some([8, 88]));
    assert_eq!(current(), Tag::Int(88));
    assert_eq!(lock().passengers.remove(&7), Some((chair, [1, 0, 0])));
    w.feet = Some(bottom);
    assert!(receiver::onboard(&mut w, player, DIM, &hit));
    lock().vessels.get_mut(&id).unwrap().body.position[0] += 512.;
    w.feet = Some(v_add(bottom, [512., 0., 0.]));
    receiver::sync_editors(&mut w, DIM);
    assert!(matches!(
        ServerMsg::decode(&w.sent.pop().unwrap().1.0),
        Some(ServerMsg::VesselReceiverUpdate { reading: None, .. })
    ));
    assert!(!receiver::onboard(&mut w, player, DIM, &hit));
    clear();
}

#[test]
fn receiver_visuals_survive_login_tilt_and_grid_changes_without_transmitting_custom_data() {
    use crate::solid;
    let _server = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let _client = solid::SOLID_TEST_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    solid::clear();
    for state_id in [111, 113] {
        let mut w = World::default();
        w.online.push(api::__private::game::player_ref(
            api::EntityRef::new(api::WorldEpoch::new(1), 7),
            7,
        ));
        w.blocks
            .extend([(POS, state(state_id)), (SUPPORT, state(1))]);
        let mut nbt = data();
        let Tag::Compound(item) = nbt.get_mut(&"FrequencyFirst".into()).unwrap() else {
            panic!()
        };
        item.insert(
            "components".into(),
            Tag::Compound(Compound::from([
                ("minecraft:dyed_color".into(), Tag::Int(0x42a9e3)),
                (
                    "minecraft:custom_name".into(),
                    Tag::String("private-name".into()),
                ),
            ])),
        );
        w.contents.insert(POS, nbt);
        load(&w);
        let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
        let initial = w
            .sent
            .iter()
            .find_map(|(_, packet)| {
                matches!(
                    ServerMsg::decode(&packet.0),
                    Some(ServerMsg::ReceiverVisuals { .. })
                )
                .then(|| packet.0.clone())
            })
            .unwrap();
        assert!(!initial.windows(12).any(|part| part == b"private-name"));
        w.sent.clear();
        clear();
        load(&w);
        player_logged_in(&mut w, 7);
        let mut messages = w
            .sent
            .iter()
            .filter_map(|(_, packet)| ServerMsg::decode(&packet.0));
        let Some(ServerMsg::Snapshot(mut snap)) = messages.next() else {
            panic!()
        };
        let Some(ServerMsg::ReceiverVisuals { vessel_id, visuals }) = messages.next() else {
            panic!()
        };
        assert_eq!(vessel_id, id);
        assert_eq!(w.sent[1].1.0, initial);
        assert_eq!(visuals.len(), 1);
        let (&local, visual) = visuals.first_key_value().unwrap();
        assert_eq!(visual.items[0].as_ref().unwrap().dyed_color, Some(0x42a9e3));
        assert_eq!(visual.items[1].as_ref().unwrap().id, LAST);
        assert_eq!(visual.range, (state_id == 113).then_some([8, 64]));
        solid::apply_snapshot(snap.clone());
        let first = solid::render_vessels(DIM, 0.).remove(0);
        assert!(solid::render_receivers(&first).is_none());
        let mut invalid = visuals.clone();
        invalid.insert([99, 99, 99], visual.clone());
        solid::set_receivers(id, invalid);
        assert!(solid::render_receivers(&first).is_none());
        solid::set_receivers(id, visuals.clone());
        assert_eq!(*solid::render_receivers(&first).unwrap(), visuals);
        snap.orientation = aeronautics_physics::math::quat_from_euler(0.25, 0.7, 0.4);
        snap.blocks.reverse();
        solid::apply_snapshot(snap.clone());
        assert!(solid::render_receivers(&first).is_none());
        let reordered = solid::render_vessels(DIM, 0.5).remove(0);
        assert_eq!(*solid::render_receivers(&reordered).unwrap(), visuals);
        snap.blocks.retain(|block| block.local != local);
        solid::apply_snapshot(snap);
        let removed = solid::render_vessels(DIM, 0.).remove(0);
        assert!(solid::render_receivers(&removed).is_none());
        solid::clear();
        clear();
    }
}
