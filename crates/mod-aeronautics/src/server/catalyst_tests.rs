use super::*;
const SOURCE: Pos = [10, 65, 10];
fn setup(item: u32, n: u32) -> (World, PlayerRef) {
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let w = World {
        blocks: [(SOURCE, state(150))].into(),
        feet: Some([10.5, 63.88, 7.5]),
        online: vec![player],
        held: ItemStack::new(api::__private::parts_installation::item_key(item), n),
        ..Default::default()
    };
    load(&w);
    (w, player)
}
fn use_item(w: &mut World, p: PlayerRef) -> bool {
    let id = held_item_id(w, p);
    items::catalyze(w, p, &id)
}
fn grow(w: &mut World) -> BlockState {
    let level = w.level(DIM).unwrap();
    for _ in 0..250 {
        items::tick(w, level, DIM, -64, 384);
        if w.blocks[&SOURCE] != state(150) {
            break;
        }
    }
    w.blocks[&SOURCE]
}
#[test]
fn catalyst_spends_one_charge_only_after_the_source_and_save_succeed() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p) = setup(21, 3);
    w.clip = Some([10, 65, 8]);
    assert!(!use_item(&mut w, p));
    w.clip = None;
    w.blocks.insert([10, 65, 9], state(16));
    assert!(!use_item(&mut w, p));
    w.blocks.insert([10, 65, 9], state(151));
    w.blocks.insert(SOURCE, state(151));
    assert!(!use_item(&mut w, p));
    w.blocks.insert(SOURCE, state(150));
    w.deny_build = true;
    assert!(use_item(&mut w, p));
    w.deny_build = false;
    w.refuse_save = true;
    assert!(use_item(&mut w, p));
    assert_eq!(w.held.as_ref().unwrap().count(), 3);
    assert!(w.sounds.is_empty());
    assert!(lock().blend_crystals.is_empty());
    w.refuse_save = false;
    assert!(use_item(&mut w, p));
    assert!(use_item(&mut w, p));
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    assert_eq!(w.sounds, ["minecraft:block.fire.extinguish"]);
    load(&w);
    assert_eq!(grow(&mut w), state(152));
    assert_eq!(w.blocks[&[10, 65, 9]], state(151));
    clear();
}
#[test]
fn catalyst_uses_soul_or_weighted_context_without_consuming_a_torch_or_campfire() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for (id, neighbour, expected) in [(22, 0, 153), (24, 155, 153), (22, 154, 152)] {
        let (mut w, p) = setup(id, 2);
        if neighbour != 0 {
            w.blocks.insert([11, 65, 10], state(neighbour));
        }
        assert!(use_item(&mut w, p));
        assert_eq!(w.held.as_ref().unwrap().count(), 2);
        assert_eq!(grow(&mut w), state(expected));
        clear();
    }
}
#[test]
fn catalyst_respects_tool_breakage_and_creative_inventory() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    for (creative, damage) in [(false, 12), (false, 63), (true, 63)] {
        let (mut w, p) = setup(23, 1);
        w.creative = creative;
        w.held.as_mut().unwrap().set_damage(damage);
        w.refuse_save = true;
        assert!(use_item(&mut w, p));
        assert_eq!(w.held.as_ref().unwrap().damage(), damage);
        assert!(lock().blend_crystals.is_empty());
        w.refuse_save = false;
        assert!(use_item(&mut w, p));
        assert_eq!(
            w.held.as_ref().map(ItemStack::damage),
            if creative {
                Some(63)
            } else if damage == 63 {
                None
            } else {
                Some(13)
            }
        );
        assert_eq!(grow(&mut w), state(152));
        clear();
    }
}

#[test]
fn the_current_server_rule_controls_mould_breakage_at_formation() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let config = crate::config::server_file();
    let mut file = api::ConfigFile::from(api::__private::built::ConfigFile {
        mod_id: config.mod_id,
        file: config.file,
        kind: config.kind,
        text: config.default,
    });
    let positions = [[9, 65, 10], [11, 65, 10], [10, 66, 10], [10, 64, 10]];
    let shared = [12, 65, 10];
    let prepare = || {
        let (mut w, p) = setup(22, 1);
        for (n, pos) in positions.into_iter().enumerate() {
            w.blocks.insert(pos, state(156 + n as u32));
        }
        w.blocks.insert(shared, state(150));
        assert!(use_item(&mut w, p));
        w
    };
    crate::config::read(&file);
    let mut w = prepare();
    file.text = "[blocks]\nbreak_blocks_on_levitite_crystallize = false # keep moulds".into();
    crate::config::read(&file);
    file.text = "[blocks]\nbreak_blocks_on_levitite_crystallize = 'oops'".into();
    crate::config::read(&file);
    assert_eq!(grow(&mut w), state(153));
    assert_eq!(
        positions.map(|p| w.blocks[&p]),
        [156, 157, 158, 159].map(state)
    );
    assert_eq!(
        w.sounds,
        [
            "minecraft:block.fire.extinguish",
            "aeronautics:fluid.levitite_blend.crystallize"
        ]
    );
    assert_eq!(
        w.sound_params[1],
        ([10.5, 65.5, 10.5], api::SoundSource::Blocks, 1., 1.)
    );
    clear();
    crate::config::unload(&file);
    let mut w = prepare();
    assert_eq!(grow(&mut w), state(153));
    assert_eq!(positions.map(|p| w.blocks[&p]), [0, 157, 0, 0].map(state));
    assert_eq!(w.blocks[&shared], state(150));
    clear();
}
