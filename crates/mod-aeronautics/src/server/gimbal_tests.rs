use super::*;

const POS: Pos = [10, 65, 10];
const PLAYER: u128 = 42;

fn panel_world() -> World {
    let mut w = World {
        feet: Some([10.5, 64., 8.]),
        clip: Some(POS),
        held: Some(ItemStack::new(api::__private::parts_installation::item_key(6), 1).unwrap()),
        ..Default::default()
    };
    w.online.push(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 42),
        PLAYER,
    ));
    w.blocks.insert(POS, state(131));
    let mut data = gimbal::new_data();
    gimbal::configure(&mut data, Axis::X, Dir::North, -25);
    gimbal::configure(&mut data, Axis::X, Dir::East, 62);
    data.insert("Custom".into(), Tag::Int(77));
    data.insert(
        "Powers".into(),
        Tag::Compound(Compound::from([("north".into(), Tag::Int(4))])),
    );
    w.contents.insert(POS, data);
    load(&w);
    w
}

fn click(w: &mut World) -> (Flow, InteractionResult) {
    let stack = w.held.clone();
    let click = api::__private::parts_installation::block_click(
        api::LogicalSide::Server,
        api::LevelDimension::Overworld,
        POS,
        api::BlockHit::new([10.5, 65.62, 10.], [0, 0, -1], false),
        Hand::Main,
        stack.as_ref(),
        (PLAYER, 42),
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
}

fn set(w: &mut World, dimension: &str, pos: Pos, face: Dir, value: i32) {
    on_client_packet(
        w,
        PLAYER,
        &ClientMsg::SetGroundGimbalSetting {
            dimension: dimension.into(),
            pos,
            kind: crate::interact::gimbal_kind(face),
            value,
        }
        .encode(),
    );
}

#[test]
fn ground_gimbal_opens_with_a_wrench_and_persists_the_selected_limit() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = panel_world();
    let pass = (Flow::Continue, InteractionResult::Pass);
    w.deny_build = true;
    assert_eq!(click(&mut w), pass);
    w.deny_build = false;
    w.sneaking = true;
    assert_eq!(click(&mut w), pass);
    w.sneaking = false;
    let wrench = w.held.take();
    assert_eq!(click(&mut w), pass);
    w.held = wrench;
    assert!(w.sent.is_empty() && w.sounds.is_empty());
    assert_eq!(click(&mut w), (Flow::Cancel, InteractionResult::Consume));
    assert_eq!(w.sent.len(), 1);
    assert_eq!(w.sent[0].0, PLAYER);
    let Some(ServerMsg::OpenGroundGimbalValueBox {
        dimension,
        pos,
        kind,
        current,
    }) = ServerMsg::decode(&w.sent[0].1.0)
    else {
        panic!("expected ground Gimbal ValueBox");
    };
    assert_eq!((dimension.as_str(), pos, current), (DIM, POS, -25));
    assert_eq!(crate::interact::gimbal_face(kind), Some(Dir::North));
    w.sounds.clear();
    let mut expected = w.contents[&POS].clone();
    expected.insert("ScrollValue1".into(), Tag::Int(-90));
    set(&mut w, DIM, POS, Dir::North, -90);
    set(&mut w, DIM, POS, Dir::North, -90);
    assert_eq!(w.contents[&POS], expected);
    assert_eq!(w.synced, [POS]);
    assert_eq!(w.sounds, ["minecraft:block.lever.click"]);
    w.blocks.insert(POS, state(132));
    expected.insert("ScrollValue2".into(), Tag::Int(75));
    set(&mut w, DIM, POS, Dir::North, 75);
    assert_eq!(w.contents[&POS], expected);
    assert_eq!(w.synced, [POS, POS]);
    clear();
}

#[test]
fn ground_gimbal_rejects_invalid_targets_and_failed_entity_writes() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = panel_world();
    let original = w.contents[&POS].clone();
    let send = |w: &mut World| set(w, DIM, POS, Dir::North, 30);
    set(&mut w, "minecraft:the_nether", POS, Dir::North, 30);
    set(&mut w, DIM, [512, 65, 10], Dir::North, 30);
    set(&mut w, DIM, POS, Dir::East, 30);
    set(&mut w, DIM, POS, Dir::North, 91);
    w.deny_build = true;
    send(&mut w);
    w.deny_build = false;
    w.sneaking = true;
    send(&mut w);
    w.sneaking = false;
    let wrench = w.held.take();
    send(&mut w);
    w.held = wrench;
    w.clip = Some([10, 65, 9]);
    send(&mut w);
    w.clip = Some(POS);
    w.feet = Some([10.5, 64., 4.]);
    send(&mut w);
    w.feet = Some([10.5, 64., 8.]);
    w.blocks.insert(POS, state(1));
    send(&mut w);
    w.blocks.insert(POS, state(131));
    w.refuse_gimbal = true;
    send(&mut w);
    assert_eq!(w.contents[&POS], original);
    assert!(w.synced.is_empty() && w.sounds.is_empty());
    clear();
}
