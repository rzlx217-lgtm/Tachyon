use super::*;
use crate::interact::VesselHit;
use aeronautics_physics::aviate::HUB;

const BLADE: &str = "create_aviate:wooden_propeller_blade";
const ENGINE: &str = "create_aviate:inline_engine";
const FUEL: &str = "create_aviate:octanated_lava_bucket";
fn fixture(id: &str, item: &str) -> (World, PlayerRef, LevelRef, Pos) {
    let mut world = World::default();
    let pos = [3, 64, 5];
    let state = BlockStatesHost::block_state_id(&world, &format!("{id}[facing=east]")).unwrap();
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let level = EntitiesHost::level(&world, DIM).unwrap();
    world.held = Some(ItemStack::of(
        ItemsHost::item_key(&world, &api::Identifier::parse(item).unwrap()).unwrap(),
    ));
    world.online.push(player);
    world.blocks.insert(pos, state);
    world.contents.insert(pos, Compound::new());
    load(&world);
    (world, player, level, pos)
}
#[test]
fn blades_follow_the_airframe_and_a_failed_save_never_returns_a_duplicate() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, pos) = fixture(HUB, BLADE);
    let original = w.held.clone();
    w.deny_build = true;
    assert!(aviate::ground(&mut w, p, level, pos, HUB, BLADE, false));
    assert_eq!(w.held, original);
    assert!(w.contents[&pos].is_empty());
    w.deny_build = false;
    assert!(aviate::ground(&mut w, p, level, pos, HUB, BLADE, false));
    assert!(w.held.is_none());
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    clear();
    load(&w);
    let hit = VesselHit {
        vessel_id: id,
        block_index: 0,
        local: [0; 3],
        local_point: [1., 0.5, 0.5],
        hit_face: Some(Dir::East),
        block_id: HUB.into(),
        distance: 1.,
    };
    let thrust = || {
        lock().vessels[&id].body.blocks[0]
            .machine
            .as_deref()
            .unwrap()
            .rotor
            .unwrap()
            .thrust_per_rpm
    };
    assert_eq!(thrust(), 200. / 256.);
    w.refuse_save = true;
    w.sent.clear();
    assert!(aviate::onboard(&mut w, p, DIM, &hit, "", true));
    assert!(w.held.is_none() && w.sent.is_empty());
    assert_eq!(thrust(), 200. / 256.);
    w.refuse_save = false;
    assert!(aviate::onboard(&mut w, p, DIM, &hit, "", true));
    assert_eq!(w.held, original);
    assert_eq!(thrust(), 0.);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(sublevel::number(&w.contents[&pos], "BladeCount"), Some(0));
    clear();
}
#[test]
fn filling_consumes_one_bucket_and_a_full_tank_rejects_a_second() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, p, level, pos) = fixture(ENGINE, FUEL);
    let filled = w.held.clone();
    assert!(aviate::ground(&mut w, p, level, pos, ENGINE, FUEL, false));
    assert_eq!(w.held.as_ref().unwrap().item().id(&w), "minecraft:bucket");
    let original = w.contents[&pos].clone();
    w.held = filled.clone();
    assert!(aviate::ground(&mut w, p, level, pos, ENGINE, FUEL, false));
    assert_eq!(w.held, filled);
    assert_eq!(w.contents[&pos], original);
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.contents[&pos], original);
    clear();
}
