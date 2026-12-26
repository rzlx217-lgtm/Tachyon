use super::*;
use crate::interact::VesselHit;

fn fixture() -> (World, PlayerRef, LevelRef, Pos, ItemStack) {
    let mut world = World::default();
    let pos = [3, 64, 5];
    let mount =
        BlockStatesHost::block_state_id(&world, "offroad:wheel_mount[facing=east]").unwrap();
    let tire = ItemStack::of(
        ItemsHost::item_key(&world, &api::Identifier::parse("offroad:tire").unwrap()).unwrap(),
    );
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    let level = EntitiesHost::level(&world, DIM).unwrap();
    world.online.push(player);
    world.blocks.insert(pos, mount);
    world
        .contents
        .insert(pos, Compound::from([("ScrollValue".into(), Tag::Int(90))]));
    load(&world);
    (world, player, level, pos, tire)
}

#[test]
fn front_and_bottom_swap_one_tire_and_transfer_the_slot_with_its_components() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, mut tire) = fixture();
    tire.set_count(2).unwrap();
    tire.set_damage(3);
    w.held = Some(tire);
    for face in [Dir::West, Dir::North, Dir::South, Dir::Up] {
        assert!(!tires::ground(&mut w, player, level, pos, face.normal()));
    }
    w.deny_build = true;
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    assert!(w.sounds.is_empty());
    w.deny_build = false;
    w.refuse_tire = true;
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert_eq!(w.held.as_ref().unwrap().count(), 2);
    assert!(w.sounds.is_empty() && w.synced.is_empty());
    assert!(!w.contents[&pos].contains_key(&"Items".into()));
    w.refuse_tire = false;
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    let expected = w.contents[&pos].clone();
    assert_eq!(expected.get(&"ScrollValue".into()), Some(&Tag::Int(90)));
    assert!(expected.contains_key(&"Items".into()));
    assert_eq!(w.sounds, ["minecraft:entity.item_frame.add_item"]);
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    assert!(w.drops.is_empty());
    assert!(!w.contents.contains_key(&pos));
    assert_eq!(
        lock().vessels[&id].body.blocks[0].tire,
        Some(TireKind::Standard)
    );
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.contents[&pos], expected);
    assert!(!lock().mounted_tires.contains_key(&(DIM.into(), pos)));
    w.held = None;
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::Down.normal()
    ));
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    assert!(!w.contents[&pos].contains_key(&"Items".into()));
    assert_eq!(w.held.as_ref().unwrap().damage(), 3);
    assert_eq!(w.sounds.last().unwrap(), "minecraft:entity.item.pickup");
    w.held = None;
    assert!(!tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::Down.normal()
    ));
    clear();
}

#[test]
fn failed_vessel_save_rolls_back_consumption_returns_and_replication() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, _, pos, tire) = fixture();
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    let mut hit = VesselHit {
        vessel_id: id,
        block_index: 0,
        local: [0; 3],
        local_point: [1., 0.5, 0.5],
        hit_face: Some(Dir::North),
        block_id: tires::BLOCK.into(),
        distance: 1.,
    };
    w.held = Some(tire.clone());
    assert!(!tires::onboard(&mut w, player, DIM, &hit));
    hit.hit_face = Some(Dir::Down);
    w.refuse_save = true;
    w.sent.clear();
    assert!(tires::onboard(&mut w, player, DIM, &hit));
    assert!(w.sent.is_empty());
    assert_eq!(w.held, Some(tire.clone()));
    assert_eq!(lock().vessels[&id].body.blocks[0].tire, None);
    w.refuse_save = false;
    assert!(tires::onboard(&mut w, player, DIM, &hit));
    assert!(w.held.is_none());
    assert_eq!(
        lock().vessels[&id].body.blocks[0].tire,
        Some(TireKind::Standard)
    );
    w.refuse_save = true;
    assert!(tires::onboard(&mut w, player, DIM, &hit));
    assert!(w.held.is_none());
    clear();
    load(&w);
    w.refuse_save = false;
    assert!(tires::onboard(&mut w, player, DIM, &hit));
    assert_eq!(w.held, Some(tire));
    assert_eq!(lock().vessels[&id].body.blocks[0].tire, None);
    w.creative = true;
    assert!(tires::onboard(&mut w, player, DIM, &hit));
    assert_eq!(w.held.as_ref().unwrap().count(), 1);
    assert_eq!(
        lock().vessels[&id].body.blocks[0].tire,
        Some(TireKind::Standard)
    );
    clear();
}

#[test]
fn swapping_a_tire_for_a_create_flywheel_returns_the_original_stack_once() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, mut tire) = fixture();
    let flywheel = ItemStack::of(api::__private::parts_installation::item_key(9));
    let swap = |world: &mut World| tires::ground(world, player, level, pos, Dir::East.normal());
    tire.set_damage(7);
    w.held = Some(tire.clone());
    assert!(swap(&mut w));
    assert!(w.held.is_none());
    w.held = Some(flywheel.clone());
    assert!(swap(&mut w));
    assert_eq!(w.held, Some(tire));
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    assert_eq!(
        lock().vessels[&id].body.blocks[0].tire,
        Some(TireKind::Flywheel)
    );
    disassemble_vessel(&mut w, id, None).unwrap();
    w.held = None;
    assert!(swap(&mut w));
    assert_eq!(w.held, Some(flywheel));
    assert!(w.drops.is_empty());
    clear();
}

#[test]
fn legacy_landed_wheel_is_upgraded_once_without_creating_an_extra_tire() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, tire) = fixture();
    lock()
        .mounted_tires
        .insert((DIM.into(), pos), TireKind::Standard);
    let (id, _) = assemble_at(&mut w, DIM, pos, None).unwrap();
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert_eq!(w.held, Some(tire));
    w.held = None;
    assert!(!tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert!(w.held.is_none());
    clear();
}

#[test]
fn migrate_only_loaded_positions_and_clear_stale_wheels() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, player, level, pos, tire) = fixture();
    for p in [pos, [5, 64, 5], [512, 64, 5]] {
        lock()
            .mounted_tires
            .insert((DIM.into(), p), TireKind::Standard);
    }
    w.refuse_tire = true;
    tires::migrate_landed(&mut w, level, DIM);
    assert_eq!(lock().mounted_tires.len(), 3);
    assert!(w.synced.is_empty());
    w.refuse_tire = false;
    tires::migrate_landed(&mut w, level, DIM);
    assert_eq!(w.synced, [pos]);
    assert_eq!(lock().mounted_tires.len(), 1);
    clear();
    load(&w);
    assert!(
        lock()
            .mounted_tires
            .contains_key(&(DIM.into(), [512, 64, 5]))
    );
    assert!(tires::ground(
        &mut w,
        player,
        level,
        pos,
        Dir::East.normal()
    ));
    assert_eq!(w.held, Some(tire));
    clear();
}
