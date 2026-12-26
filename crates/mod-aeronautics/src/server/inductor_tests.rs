use super::*;

const POS: Pos = [10, 65, 10];
const REAR: Pos = [10, 65, 9];
const FRONT: Pos = [10, 65, 11];

fn emitted(w: &World, face: api::Direction, direct: bool) -> i32 {
    let mut event = api::BlockSignalEvent {
        dimension: api::LevelDimension::Overworld,
        pos: api::BlockPos::new(10, 65, 10),
        state: w.blocks[&POS],
        face,
        direct,
        signal: -1,
    };
    api::BlockPart::block_signal(&inductor::Inductor, w, &mut event);
    event.signal
}

#[test]
fn accumulator_charges_holds_discharges_and_inverts_on_the_output_face_only() {
    use api::Direction::{East, North, South, West};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    load(&w);
    w.blocks.insert(POS, state(99));
    w.signals.insert((REAR, North), 1);
    let mut data = Compound::from([("ScrollValue".into(), Tag::Int(2))]);
    for expected in [100, 100, 101, 101] {
        assert!(inductor::tick_world(&mut w, POS, &mut data));
        assert_eq!(w.blocks[&POS], state(expected));
    }
    assert_eq!(emitted(&w, South, true), 1);
    assert_eq!(emitted(&w, West, false), 0);
    assert_eq!(emitted(&w, North, true), 0);
    w.signals.insert(([9, 65, 10], West), 15);
    for _ in 0..5 {
        assert!(!inductor::tick_world(&mut w, POS, &mut data));
        assert_eq!(w.blocks[&POS], state(102));
        assert_eq!(data[&"DelayTicks".into()], Tag::Int(1));
    }
    w.signals.clear();
    w.signals.insert(([11, 65, 10], East), 3);
    for expected in [103, 104] {
        assert!(inductor::tick_world(&mut w, POS, &mut data));
        assert_eq!(w.blocks[&POS], state(expected));
    }
    assert_eq!(emitted(&w, South, true), 0);
    w.contents.insert(POS, data);
    let level = w.level(DIM).unwrap();
    assert!(inductor::interact_world(&mut w, level, POS, STATES[104]));
    assert_eq!(w.blocks[&POS], state(105));
    assert_eq!(emitted(&w, South, false), 15);
    clear();
}

#[test]
fn accumulator_resumes_the_saved_phase_aboard_and_lands_with_the_new_charge() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.extend([(POS, state(99)), (REAR, state(72))]);
    w.contents
        .insert(POS, Compound::from([("ScrollValue".into(), Tag::Int(2))]));
    load(&w);
    lock().glued_boxes.insert(DIM.into(), vec![[REAR, POS]]);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    for _ in 0..2 {
        step(&mut w, &mut v);
    }
    assert_eq!(v.cargo[0].state, STATES[100]);
    lock().vessels.insert(id, v);
    persist(&w, &lock()).unwrap();
    clear();
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    step(&mut w, &mut v);
    assert_eq!(v.cargo[0].state, STATES[101]);
    lock().vessels.insert(id, v);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(101));
    assert_eq!(emitted(&w, api::Direction::South, true), 1);
    assert_eq!(w.contents[&POS][&"DelayTicks".into()], Tag::Int(0));
    clear();
}

#[test]
fn ground_inductor_reads_only_the_rear_and_connects_wire_along_its_axis() {
    use api::Direction::{North, South, West};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World {
        signal: 15,
        ..Default::default()
    };
    load(&w);
    w.blocks.insert(POS, state(92));
    w.signals
        .extend([((REAR, North), 6), (([9, 65, 10], West), 15)]);
    let mut data = Compound::from([
        ("ScrollValue".into(), Tag::Int(0)),
        ("DelayTicks".into(), Tag::Int(3)),
    ]);
    assert!(inductor::tick_world(&mut w, POS, &mut data));
    assert_eq!(w.blocks[&POS], state(93));
    assert_eq!(data[&"OutputSignal".into()], Tag::Int(6));
    assert_eq!(w.neighbor_updates, [POS, FRONT]);
    for face in api::Direction::ALL {
        for direct in [true, false] {
            assert_eq!(emitted(&w, face, direct), if face == South { 9 } else { 0 });
        }
    }
    for direction in api::Direction::ALL.into_iter().map(Some).chain([None]) {
        let axial = matches!(direction, Some(North | South));
        let mut event = api::ShouldRedstoneWireConnectToEvent {
            dimension: api::LevelDimension::Overworld,
            pos: api::BlockPos::new(10, 65, 10),
            state: w.blocks[&POS],
            direction,
            connected: !axial,
        };
        api::BlockPart::should_redstone_wire_connect_to(&inductor::Inductor, &w, &mut event);
        assert_eq!(event.connected, axial);
    }
    assert_eq!(w.synced, [POS]);
    w.synced.clear();
    w.neighbor_updates.clear();
    w.signals.remove(&(REAR, North));
    for _ in 0..2 {
        assert!(inductor::tick_world(&mut w, POS, &mut data));
    }
    assert_eq!(w.blocks[&POS], state(92));
    assert!(w.neighbor_updates.is_empty());
    assert!(w.synced.is_empty());
    assert_eq!(emitted(&w, South, false), 9);
    assert!(inductor::tick_world(&mut w, POS, &mut data));
    assert_eq!(emitted(&w, South, false), 15);
    assert_eq!(w.synced, [POS]);
    assert_eq!(w.neighbor_updates, [POS, FRONT]);
    clear();
}

#[test]
fn failed_lift_restores_the_output_and_removal_leaves_no_power_behind() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    load(&w);
    w.blocks.insert(POS, state(90));
    let mut data = Compound::from([("OutputSignal".into(), Tag::Int(8))]);
    inductor::tick_world(&mut w, POS, &mut data);
    w.contents.insert(POS, data);
    w.refuse_save = true;
    assert!(assemble_at(&mut w, DIM, POS, None).is_err());
    assert_eq!(emitted(&w, api::Direction::South, false), 8);
    w.refuse_save = false;
    assemble_at(&mut w, DIM, POS, None).unwrap();
    let level = w.level(DIM).unwrap();
    level
        .set_block(&mut w, POS, state(90), BlockUpdateFlags::CLIENTS)
        .unwrap();
    assert_eq!(emitted(&w, api::Direction::South, false), 0);
    clear();
}

fn step(w: &mut World, v: &mut ActiveVessel) {
    aeronautics_physics::rapier_world::prepare_onboard(&mut v.body, None);
    sublevel::Batch::capture(v)
        .tick(w, &mut v.body)
        .unwrap()
        .apply(v);
}

#[test]
fn a_vessel_inductor_resumes_its_interval_after_reload_and_lands_with_its_output() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.extend([(POS, state(90)), (REAR, state(72))]);
    let mut data = Compound::new();
    data.insert("ScrollValue".into(), Tag::Int(2));
    data.insert("OutputSignal".into(), Tag::Int(4));
    data.insert("Custom".into(), Tag::Int(42));
    w.contents.insert(POS, data);
    load(&w);
    lock().glued_boxes.insert(DIM.into(), vec![[REAR, POS]]);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    let i = v
        .body
        .blocks
        .iter()
        .position(|c| c.id == inductor::BLOCK)
        .unwrap();
    step(&mut w, &mut v);
    assert!(v.body.blocks[i].powered);
    assert_eq!(v.cargo[i].state, STATES[91]);
    step(&mut w, &mut v);
    assert_eq!(
        v.cargo[i].data().unwrap().unwrap()[&"DelayTicks".into()],
        Tag::Int(2)
    );
    lock().vessels.insert(id, v);
    persist(&w, &lock()).unwrap();
    clear();
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    assert_eq!(v.body.blocks[i].machine.as_ref().unwrap().signal, 4);
    step(&mut w, &mut v);
    assert_eq!(v.body.blocks[i].machine.as_ref().unwrap().signal, 5);
    lock().vessels.insert(id, v);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(91));
    let landed = &w.contents[&POS];
    for (key, value) in [
        ("OutputSignal", 5),
        ("DelayTicks", 1),
        ("ScrollValue", 2),
        ("Custom", 42),
    ] {
        assert_eq!(landed[&key.into()], Tag::Int(value));
    }
    assert_eq!(emitted(&w, api::Direction::South, true), 5);
    w.signals.insert((REAR, api::Direction::North), 15);
    let mut data = w.contents.remove(&POS).unwrap();
    w.neighbor_updates.clear();
    inductor::tick_world(&mut w, POS, &mut data);
    assert!(w.neighbor_updates.is_empty());
    inductor::tick_world(&mut w, POS, &mut data);
    assert_eq!(emitted(&w, api::Direction::South, false), 6);
    assert_eq!(w.neighbor_updates, [POS, FRONT]);
    clear();
}

#[test]
fn a_loaded_inductor_exposes_the_coil_and_the_plate_to_vessel_rays() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.insert(POS, state(90));
    w.contents.insert(POS, Compound::new());
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    {
        let mut state = lock();
        // Simulate a ship assembled with the old full-cube template.
        state.vessels.get_mut(&id).unwrap().body.blocks[0].shape = None;
        persist(&w, &state).unwrap();
    }
    clear();
    load(&w);
    let vessel = lock().vessels.remove(&id).unwrap();
    let cast = |x, z| {
        let eye = vessel.body.local_to_world([x, 2., z]);
        crate::interact::raycast_vessel_blocks(&[(id, &vessel.body)], eye, [0., -1., 0.], 3.)
            .unwrap()
            .local_point[1]
    };
    assert_eq!(cast(0.5, 0.5), 0.375);
    assert_eq!(cast(0.28, 0.5), 0.375);
    assert_eq!(cast(0.5, 0.28), 0.125);
    clear();
}

#[test]
fn a_carried_inductor_switches_inversion_without_losing_facing_or_power() {
    let mut state = STATES[91].to_owned();
    for (inverted, pitch) in [(true, 0.6), (false, 0.5)] {
        let (next, active, sound, tone) =
            toggle_onboard_block_state(inductor::BLOCK, &state).unwrap();
        let parsed = CreateState::parse(&next);
        assert_eq!(parsed.flag("inverted"), inverted);
        assert_eq!(parsed.get("facing"), Some("north"));
        assert!(parsed.flag("powered"));
        assert_eq!(
            (active, sound, tone),
            (inverted, "minecraft:block.lever.click", pitch)
        );
        state = next;
    }
}

#[test]
fn only_builders_can_switch_a_vessel_inductor_inversion() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.insert(POS, state(90));
    w.contents.insert(POS, Compound::new());
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    w.online.push(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 42),
        42,
    ));
    w.feet = Some([10.5, 65.0625 - 1.62, 8.]);
    w.deny_build = true;
    assert!(!try_interact_vessel(&mut w, 42, None, ""));
    assert_eq!(lock().vessels[&id].cargo[0].state, STATES[90]);
    assert!(w.sent.is_empty() && w.sounds.is_empty());
    w.deny_build = false;
    assert!(!try_interact_vessel(&mut w, 42, None, "create:wrench"));
    w.sneaking = true;
    assert!(!try_interact_vessel(&mut w, 42, None, ""));
    assert!(w.sent.is_empty() && w.sounds.is_empty());
    w.sneaking = false;
    assert!(try_interact_vessel(&mut w, 42, None, ""));
    {
        let vessels = lock();
        let vessel = &vessels.vessels[&id];
        assert_eq!(
            vessel.cargo[0].state,
            STATES[90].replace("inverted=false", "inverted=true")
        );
        assert_eq!(
            vessel.body.blocks[0]
                .machine
                .as_ref()
                .unwrap()
                .get("inverted"),
            Some("true")
        );
    }
    assert_eq!(w.sounds, ["minecraft:block.lever.click"]);
    assert_eq!((w.sound_params[0].2, w.sound_params[0].3), (0.3, 0.6));
    clear();
}

#[test]
fn ground_use_switches_the_output_immediately_without_resetting_the_delay() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.online.push(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 42),
        42,
    ));
    w.blocks.insert(POS, state(91));
    let saved = Compound::from([
        ("OutputSignal".into(), Tag::Int(4)),
        ("DelayTicks".into(), Tag::Int(7)),
    ]);
    w.contents.insert(POS, saved.clone());
    load(&w);
    let use_block = |w: &mut World, stack: Option<&ItemStack>| {
        let click = api::__private::parts_installation::block_click(
            api::LogicalSide::Server,
            api::LevelDimension::Overworld,
            POS,
            api::BlockHit::new([10.5, 65.125, 10.5], [0, 1, 0], false),
            Hand::Main,
            stack,
            (42, 42),
        );
        let mut result = InteractionResult::Pass;
        let flow = right_click_block(
            w,
            &mut RightClickBlockEvent {
                click: &click,
                use_block: &mut api::TriState::Default,
                use_item: &mut api::TriState::Default,
                cancellation_result: &mut result,
                cancelled: false,
            },
        );
        (flow, result)
    };
    let pass = (Flow::Continue, InteractionResult::Pass);
    w.deny_build = true;
    assert_eq!(use_block(&mut w, None), pass);
    w.deny_build = false;
    w.sneaking = true;
    assert_eq!(use_block(&mut w, None), pass);
    w.sneaking = false;
    let wrench = ItemStack::new(api::__private::parts_installation::item_key(6), 1).unwrap();
    assert_eq!(use_block(&mut w, Some(&wrench)), pass);
    assert_eq!(w.blocks[&POS], state(91));
    assert!(w.sounds.is_empty() && w.neighbor_updates.is_empty());
    for (next, signal, pitch) in [(93, 11, 0.6), (91, 4, 0.5)] {
        assert_eq!(
            use_block(&mut w, None),
            (Flow::Cancel, InteractionResult::Consume)
        );
        assert_eq!(w.blocks[&POS], state(next));
        assert_eq!(emitted(&w, api::Direction::South, false), signal);
        assert_eq!(w.contents[&POS], saved);
        assert_eq!(w.neighbor_updates, [POS, FRONT]);
        w.neighbor_updates.clear();
        assert_eq!(
            w.sounds.pop().as_deref(),
            Some("minecraft:block.lever.click")
        );
        assert_eq!(
            w.sound_params.pop(),
            Some(([10.5, 65.5, 10.5], SoundSource::Blocks, 0.3, pitch))
        );
    }
    clear();
}

fn panel_world() -> World {
    let mut w = World {
        // The test clip resolves halfway along the 4.5-block ray at z = 10 + 5/16.
        feet: Some([10.5, 65.34375 - 1.62, 8.0625]),
        clip: Some(POS),
        ..Default::default()
    };
    w.online.push(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 42),
        42,
    ));
    w.blocks.insert(POS, state(91));
    w.contents.insert(
        POS,
        Compound::from([
            ("OutputSignal".into(), Tag::Int(4)),
            ("DelayTicks".into(), Tag::Int(7)),
        ]),
    );
    load(&w);
    w
}

fn panel_packet(id: u64, pos: Pos, selection: Option<(i32, i32)>) -> Vec<u8> {
    ClientMsg::Inductor {
        vessel_id: id,
        pos,
        settings: selection
            .map(|(row, value)| create_kinetics::rules::value_box_board::Settings { row, value }),
    }
    .encode()
}

#[test]
fn ground_panel_checks_the_ray_and_changes_only_the_interval() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = panel_world();
    let select = panel_packet(0, POS, Some((1, 4)));
    let send = |w: &mut World| on_client_packet(w, 42, &select);
    w.deny_build = true;
    send(&mut w);
    w.deny_build = false;
    w.sneaking = true;
    send(&mut w);
    w.sneaking = false;
    w.held = Some(ItemStack::new(api::__private::parts_installation::item_key(6), 1).unwrap());
    send(&mut w);
    w.held = None;
    w.clip = Some(REAR);
    send(&mut w);
    w.clip = Some(POS);
    w.feet.as_mut().unwrap()[0] = 10.2;
    send(&mut w);
    w.feet.as_mut().unwrap()[0] = 10.5;
    for choice in [(3, 1), (0, -1), (1, 61)] {
        on_client_packet(&mut w, 42, &panel_packet(0, POS, Some(choice)));
    }
    on_client_packet(&mut w, 42, &select[..22]);
    assert_eq!(w.contents[&POS].len(), 2);
    assert_eq!(w.blocks[&POS], state(91));
    assert!(w.synced.is_empty() && w.sounds.is_empty());
    send(&mut w);
    send(&mut w);
    let data = &w.contents[&POS];
    assert_eq!(data[&"ScrollValue".into()], Tag::Int(80));
    assert_eq!(data[&"DelayTicks".into()], Tag::Int(7));
    assert_eq!(emitted(&w, api::Direction::South, false), 4);
    assert_eq!(w.synced, [POS]);
    assert_eq!(w.neighbor_updates, [POS, FRONT]);
    assert_eq!(
        w.sounds,
        [
            "minecraft:entity.item_frame.add_item",
            "minecraft:block.note_block.iron_xylophone"
        ]
    );
    on_client_packet(&mut w, 42, &panel_packet(0, POS, None));
    assert_eq!(emitted(&w, api::Direction::South, false), 11);
    assert_eq!(w.contents[&POS][&"ScrollValue".into()], Tag::Int(80));
    clear();
}

#[test]
fn ship_panel_rejects_hidden_or_stale_targets_and_syncs_only_committed_intervals() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = panel_world();
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    w.sent.clear();
    w.sounds.clear();
    let select = panel_packet(id, [0; 3], Some((2, 60)));
    let send = |w: &mut World| on_client_packet(w, 42, &select);
    w.feet.as_mut().unwrap()[2] = 7.5;
    w.clip = Some(REAR);
    send(&mut w);
    w.clip = None;
    w.feet.as_mut().unwrap()[2] = 3.;
    send(&mut w);
    w.feet.as_mut().unwrap()[2] = 8.;
    on_client_packet(&mut w, 42, &panel_packet(id, [1, 0, 0], Some((0, 20))));
    on_client_packet(&mut w, 42, &panel_packet(id + 1, [0; 3], Some((0, 20))));
    w.refuse_save = true;
    send(&mut w);
    assert!(w.sounds.is_empty() && w.sent.is_empty());
    assert_eq!(
        lock().vessels[&id].snapshot(None).blocks[0].inductor_interval,
        Some(10)
    );
    w.refuse_save = false;
    send(&mut w);
    assert_eq!(w.sent.len(), 1);
    let Some(ServerMsg::Snapshot(snap)) = ServerMsg::decode(&w.sent[0].1.0) else {
        panic!("missing ship snapshot")
    };
    assert_eq!(snap.blocks[0].inductor_interval, Some(72_000));
    assert_eq!(snap.blocks[0].state.as_deref(), Some(STATES[91]));
    on_client_packet(&mut w, 42, &panel_packet(id, [0; 3], None));
    on_client_packet(&mut w, 42, &panel_packet(id, [0; 3], Some((0, 0))));
    clear();
    load(&w);
    assert_eq!(
        lock().vessels[&id].snapshot(None).blocks[0].inductor_interval,
        Some(0)
    );
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(93));
    let data = &w.contents[&POS];
    assert_eq!(data[&"ScrollValue".into()], Tag::Int(0));
    assert_eq!(data[&"DelayTicks".into()], Tag::Int(7));
    assert_eq!(data[&"OutputSignal".into()], Tag::Int(4));
    clear();
}
