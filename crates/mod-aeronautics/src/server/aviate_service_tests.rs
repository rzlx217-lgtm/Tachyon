use super::*;
use crate::server::aviate::service::provide;

const POS: Pos = [3, 64, 5];
const INLINE: &str = "create_aviate:inline_engine";
const FUEL: &str = "create_aviate:octanated_lava";
const OIL: &str = "create_aviate:castor_oil";
const WATER: &str = "minecraft:water";

fn setup(block: &str) -> (World, api::BlockSide) {
    let mut w = World::default();
    load(&w);
    let level = w.level(DIM).unwrap();
    let state = BlockStatesHost::block_state_id(&w, &format!("{block}[facing=east]")).unwrap();
    w.level_set_block(level, POS, state, BlockUpdateFlags::CLIENTS)
        .unwrap();
    (
        w,
        api::BlockSide {
            level,
            pos: POS,
            side: Some(api::Direction::West),
        },
    )
}

fn fluid(w: &World, id: &str) -> api::FluidResource {
    api::FluidResource::of(&api::FluidStack::new(w.fluid_key(id).unwrap(), 1))
}

fn saved(id: &str, amount: i32) -> Tag {
    Tag::Compound(Compound::from([
        ("id".into(), Tag::String(id.into())),
        ("amount".into(), Tag::Int(amount)),
    ]))
}

#[test]
fn serviced_engine_cools_on_its_own_grid_after_lift_and_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, at) = setup(INLINE);
    let p = provide(&mut w, at).unwrap();
    w.contents.insert(
        POS,
        Compound::from([
            ("EngineManifold".into(), Tag::Byte(1)),
            ("EngineHeat".into(), Tag::Float(125_f32.to_bits())),
            ("EngineOil".into(), Tag::Compound(Compound::new())),
            ("TachyonStart".into(), Tag::Int(77)),
            ("TachyonRPM".into(), Tag::Int(256)),
            ("TachyonCoolantDebt".into(), Tag::Float(0.95_f32.to_bits())),
        ]),
    );
    let fuel = fluid(&w, FUEL);
    let oil = fluid(&w, OIL);
    let brine = fluid(&w, "test:brine");
    w.transaction(|h, tx| {
        assert_eq!(p.insert_any(h, tx, &fuel, 700), 700);
        assert_eq!(p.insert_any(h, tx, &oil, 10), 10);
        assert_eq!(p.insert_any(h, tx, &brine, 90), 90);
        Ok::<_, ()>(())
    })
    .unwrap();
    let adjacent = [3, 64, 6];
    // A pre-hose save has a plain radiator without a block entity.
    w.blocks.extend([
        (adjacent, state(172)),
        ([4, 64, 6], state(172)),
        ([6, 64, 6], state(172)),
        ([15, 68, 5], state(173)),
        ([16, 64, 5], state(173)),
    ]);
    w.signal = 15;
    let mut data = w.contents.remove(&POS).unwrap();
    assert_eq!(aviate::tick_world(&mut w, POS, &mut data), Some(true));
    assert_eq!(sublevel::number(&data, "EngineRadiators"), Some(3));
    assert_eq!(data[&"EngineCoolant".into()], saved("test:brine", 89));
    assert_eq!(data[&"EngineFuel".into()], saved(FUEL, 697));
    w.contents.insert(POS, data);
    lock().glued_boxes.insert(DIM.into(), vec![[POS, adjacent]]);
    let (id, count) = assemble_at(&mut w, DIM, POS, None).unwrap();
    assert_eq!(count, 2);
    clear();
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    // The local origin is due for its next sample on tick 40.
    w.clock = Some(40);
    sublevel::Batch::capture(&v)
        .tick(&mut w, &mut v.body)
        .unwrap()
        .apply(&mut v);
    lock().vessels.insert(id, v);
    disassemble_vessel(&mut w, id, None).unwrap();
    let landed = &w.contents[&POS];
    assert_eq!(sublevel::number(landed, "EngineRadiators"), Some(1));
    assert_eq!(landed[&"EngineFuel".into()], saved(FUEL, 697));
    assert!(landed.contains_key(&"TachyonOilDebt".into()));
    assert_eq!(landed[&"EngineCoolant".into()], saved("test:brine", 89));
    clear();
}

#[test]
fn service_routes_partial_fills_and_rolls_back_nested_transactions() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, at) = setup(INLINE);
    let p = provide(&mut w, at).unwrap();
    let fuel = fluid(&w, FUEL);
    let oil = fluid(&w, OIL);
    let water = fluid(&w, WATER);
    let lava = fluid(&w, "minecraft:lava");
    let before = Compound::from([
        ("EngineFuel".into(), saved(FUEL, 875)),
        ("EngineStarter".into(), Tag::Byte(1)),
    ]);
    w.contents.insert(POS, before.clone());
    assert_eq!(p.size(&mut w), 2);
    assert_eq!(p.capacity(&mut w, 0, &fuel), 1000);
    assert_eq!(p.capacity(&mut w, 1, &oil), 250);
    assert_eq!(p.capacity(&mut w, 2, &water), 0);
    let result = w.transaction(|h, outer| {
        assert_eq!(p.insert_any(h, outer, &lava, 1), 0);
        assert_eq!(p.insert(h, outer, 0, &oil, 1), 0);
        assert_eq!(p.insert(h, outer, 2, &water, 1), 0);
        assert_eq!(p.insert_any(h, outer, &fuel, u32::MAX), 125);
        h.transaction(|h, inner| {
            assert_eq!(p.insert_any(h, outer, &oil, 1), 0);
            assert_eq!(p.insert_any(h, inner, &oil, 300), 250);
            Ok::<_, ()>(())
        })?;
        assert_eq!(p.amount(h, 0), 1000);
        assert_eq!(p.amount(h, 1), 250);
        assert_eq!(p.extract_any(h, outer, &oil, 250), 0);
        assert_eq!(p.extract_any(h, outer, &fuel, 1000), 0);
        Err::<(), _>(())
    });
    assert!(result.is_err());
    assert_eq!(w.contents[&POS], before);
    assert_eq!(p.resource(&mut w, 1), None);
    w.refuse_service = true;
    w.transaction(|h, tx| {
        assert_eq!(p.insert_any(h, tx, &oil, 200), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(w.contents[&POS], before);
    clear();
}

#[test]
fn ground_refit_hides_coolant_without_emptying_it_or_allowing_mixtures() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, at) = setup(INLINE);
    let p = provide(&mut w, at).unwrap();
    let player =
        api::__private::game::player_ref(api::EntityRef::new(api::WorldEpoch::new(1), 7), 7);
    w.online.push(player);
    let refit = |w: &mut World, item: &str| {
        let key = ItemsHost::item_key(w, &api::Identifier::parse(item).unwrap()).unwrap();
        w.held = Some(ItemStack::of(key));
        assert!(aviate::ground(
            w, player, at.level, POS, INLINE, item, false
        ));
    };
    let manifold = "create_aviate:cooling_manifold";
    let water = fluid(&w, WATER);
    let antifreeze = fluid(&w, "create_aviate:antifreeze");
    refit(&mut w, manifold);
    assert_eq!(p.size(&mut w), 3);
    assert_eq!(p.capacity(&mut w, 2, &water), 500);
    assert_eq!(p.capacity(&mut w, 2, &antifreeze), 500);
    w.transaction(|h, tx| {
        assert_eq!(p.insert_any(h, tx, &water, 140), 140);
        assert_eq!(p.insert_any(h, tx, &antifreeze, 1), 0);
        assert_eq!(p.extract_any(h, tx, &water, 1), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    refit(&mut w, "create_aviate:ratchet_wrench");
    assert_eq!(p.size(&mut w), 2);
    assert_eq!(p.resource(&mut w, 2), None);
    w.transaction(|h, tx| {
        assert_eq!(p.insert(h, tx, 2, &water, 360), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    refit(&mut w, manifold);
    assert_eq!(p.resource(&mut w, 2), Some(water.clone()));
    w.transaction(|h, tx| {
        assert_eq!(p.insert_any(h, tx, &water, 500), 360);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(w.contents[&POS][&"EngineCoolant".into()], saved(WATER, 500));
    clear();
}

#[test]
fn rotary_service_survives_lift_reload_and_landing_but_old_port_expires() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, mut at) = setup("create_aviate:rotary_engine");
    at.side = None;
    let p = provide(&mut w, at).unwrap();
    w.contents
        .get_mut(&POS)
        .unwrap()
        .insert("EngineManifold".into(), Tag::Byte(1));
    let fuel = fluid(&w, "create_aviate:flowing_octanated_lava");
    let oil = fluid(&w, "create_aviate:flowing_castor_oil");
    let coolant = fluid(&w, "create_aviate:flowing_profreeze");
    w.transaction(|h, tx| {
        assert_eq!(p.insert_any(h, tx, &fuel, 700), 700);
        assert_eq!(p.insert_any(h, tx, &oil, 1500), 1000);
        assert_eq!(p.insert_any(h, tx, &coolant, 90), 90);
        Ok::<_, ()>(())
    })
    .unwrap();
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(p.size(&mut w), 0);
    let fresh = provide(&mut w, at).unwrap();
    let profreeze = fluid(&w, "create_aviate:profreeze");
    assert_eq!(fresh.resource(&mut w, 2), Some(profreeze.clone()));
    w.transaction(|h, tx| {
        assert_eq!(p.insert(h, tx, 0, &fuel, 1), 0);
        assert_eq!(fresh.insert(h, tx, 2, &profreeze, 1), 1);
        Ok::<_, ()>(())
    })
    .unwrap();
    let data = &w.contents[&POS];
    assert_eq!(data[&"EngineFuel".into()], saved(FUEL, 700));
    assert_eq!(data[&"EngineOil".into()], saved(OIL, 1000));
    assert_eq!(
        data[&"EngineCoolant".into()],
        saved("create_aviate:profreeze", 91)
    );
    clear();
}

#[test]
fn service_preserves_invalid_stacks_and_rejects_component_loss() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, at) = setup(INLINE);
    let p = provide(&mut w, at).unwrap();
    let mut stack = api::FluidStack::new(w.fluid_key(OIL).unwrap(), 1);
    let patch = Compound::from([(
        "minecraft:custom_data".into(),
        Tag::Compound(Compound::new()),
    )]);
    stack.components = Some(Box::new(patch.into()));
    let special = api::FluidResource::of(&stack);
    let oil = fluid(&w, OIL);
    let brine = fluid(&w, "test:brine");
    w.contents
        .get_mut(&POS)
        .unwrap()
        .insert("EngineManifold".into(), Tag::Byte(1));
    w.transaction(|h, tx| {
        assert_eq!(p.insert_any(h, tx, &special, 10), 0);
        assert_eq!(p.insert_any(h, tx, &brine, 10), 10);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(
        w.contents[&POS][&"EngineCoolant".into()],
        saved("test:brine", 10)
    );
    let Tag::Compound(mut extra) = saved(OIL, 100) else {
        unreachable!()
    };
    extra.insert("components".into(), Tag::Compound(Compound::new()));
    for bad in [
        saved(OIL, -1),
        saved(OIL, 251),
        saved(WATER, 1),
        Tag::Compound(extra),
    ] {
        w.contents
            .get_mut(&POS)
            .unwrap()
            .insert("EngineOil".into(), bad);
        let before = w.contents[&POS].clone();
        w.transaction(|h, tx| {
            assert_eq!(p.insert_any(h, tx, &oil, 1), 0);
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(w.contents[&POS], before);
    }
    w.level_set_block(at.level, POS, state(168), BlockUpdateFlags::CLIENTS)
        .unwrap();
    assert!(provide(&mut w, at).is_none());
    clear();
}

const RAD: Pos = [5, 64, 5];
const TANK: &str = "TachyonHoseTank";

fn connected_radiator() -> (World, api::BlockSide) {
    use aviate::hose::{Kind, connect};
    let (mut w, mut at) = setup(INLINE);
    at.pos = RAD;
    w.level_set_block(at.level, RAD, state(172), BlockUpdateFlags::CLIENTS)
        .unwrap();
    let mut engine = Compound::from([("EngineManifold".into(), Tag::Byte(1))]);
    let mut rad = Compound::new();
    assert!(connect(
        (&mut engine, POS, Kind::Engine, 7),
        (&mut rad, RAD, Kind::Radiator, 1)
    ));
    w.contents.insert(POS, engine);
    w.contents.insert(RAD, rad);
    (w, at)
}

fn transfer(w: &mut World) -> bool {
    let mut data = w.contents.remove(&RAD).unwrap();
    let moved = aviate::hose_flow::ground(w, RAD, &mut data);
    w.contents.insert(RAD, data);
    moved
}

#[test]
fn hose_activity_expires_after_three_dry_ticks_without_exposing_tank_data() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, _) = connected_radiator();
    let mut data = w.contents.remove(&RAD).unwrap();
    data.insert(TANK.into(), saved(WATER, 12));
    for (changed, visible) in [
        (true, true),
        (true, true),
        (true, true),
        (true, false),
        (false, false),
    ] {
        assert_eq!(
            aviate::hose_flow::tick_ground(&mut w, RAD, &mut data),
            changed
        );
        let tag = crate::hose_visual::tag(RAD, &data);
        assert!(!tag.contains_key(&TANK.into()));
        assert_eq!(tag.contains_key(&"TachyonHoseFlow".into()), visible);
        // Water keeps its colour through the dry ticks, then leaves with the flow.
        assert_eq!(
            tag.get(&"TachyonHoseFluid".into()),
            visible.then_some(&Tag::Byte(1))
        );
    }
    assert_eq!(w.contents[&POS][&"EngineCoolant".into()], saved(WATER, 12));
    clear();
}

#[test]
fn radiator_feeds_only_available_manifold_space_and_keeps_remainder() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, at) = connected_radiator();
    let p = aviate::hose_tank::provide(&mut w, at).unwrap();
    let water = fluid(&w, WATER);
    w.transaction(|h, tx| {
        assert_eq!(p.insert_any(h, tx, &water, 650), 500);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert!(transfer(&mut w));
    assert_eq!(w.contents[&POS][&"EngineCoolant".into()], saved(WATER, 81));
    assert_eq!(p.amount(&mut w, 0), 419);
    w.contents
        .get_mut(&POS)
        .unwrap()
        .insert("EngineCoolant".into(), saved(WATER, 493));
    assert!(transfer(&mut w));
    assert_eq!(w.contents[&POS][&"EngineCoolant".into()], saved(WATER, 500));
    assert_eq!(p.amount(&mut w, 0), 412);
    assert!(!transfer(&mut w));
    assert_eq!(w.contents[&RAD][&TANK.into()], saved(WATER, 412));
    clear();
}

#[test]
fn failed_hose_deliveries_leave_both_endpoints_unchanged() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, _) = connected_radiator();
    let rejected = |w: &mut World, stack: Tag| {
        w.contents.get_mut(&RAD).unwrap().insert(TANK.into(), stack);
        let before = w.contents.clone();
        assert!(!transfer(w));
        assert_eq!(w.contents, before);
    };
    rejected(&mut w, saved(FUEL, 100));
    rejected(&mut w, saved(WATER, 501));
    rejected(&mut w, saved("test:missing", 20));
    w.refuse_service = true;
    rejected(&mut w, saved(OIL, 70));
    w.refuse_service = false;
    assert!(transfer(&mut w));
    assert_eq!(w.contents[&POS][&"EngineOil".into()], saved(OIL, 70));
    assert!(!w.contents[&RAD].contains_key(&TANK.into()));
    w.contents
        .get_mut(&POS)
        .unwrap()
        .insert("EngineCoolant".into(), saved(WATER, 1));
    rejected(&mut w, saved("create_aviate:antifreeze", 30));
    w.contents
        .get_mut(&POS)
        .unwrap()
        .remove(&"TachyonHose7".into());
    rejected(&mut w, saved(WATER, 100));
    w.contents.remove(&POS);
    rejected(&mut w, saved(WATER, 100));
    clear();
}

#[test]
fn connector_port_rolls_back_extraction_and_expires_on_replacement() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut w, at) = connected_radiator();
    let p = aviate::hose_tank::provide(&mut w, at).unwrap();
    let oil = fluid(&w, OIL);
    let flowing = fluid(&w, "create_aviate:flowing_castor_oil");
    let water = fluid(&w, WATER);
    w.transaction(|h, tx| {
        assert_eq!(p.insert_any(h, tx, &flowing, 110), 110);
        assert_eq!(p.insert_any(h, tx, &water, 10), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    let before = w.contents[&RAD].clone();
    assert!(
        w.transaction(|h, tx| {
            assert_eq!(p.extract_any(h, tx, &oil, 70), 70);
            assert_eq!(p.amount(h, 0), 40);
            Err::<(), _>(())
        })
        .is_err()
    );
    assert_eq!(w.contents[&RAD], before);
    w.level_set_block(at.level, RAD, state(169), BlockUpdateFlags::CLIENTS)
        .unwrap();
    assert_eq!(p.size(&mut w), 0);
    w.transaction(|h, tx| {
        assert_eq!(p.insert_any(h, tx, &oil, 1), 0);
        Ok::<_, ()>(())
    })
    .unwrap();
    clear();
}
