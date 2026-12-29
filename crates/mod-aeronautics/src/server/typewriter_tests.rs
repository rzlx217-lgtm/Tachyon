//! Exercise the actual UI payloads and Create Redstone Link network.
use super::*;

const HERE: Pos = [10, 65, 10];
const OTHER: Pos = [12, 65, 10];
const ITEM: &str = "create:flywheel";
const DING: &str = "simulated:block.linked_typewriter.ding";

fn setup() -> (World, u64) {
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
