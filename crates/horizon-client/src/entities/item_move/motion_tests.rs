//! Exercise the real ItemEntity move step and particle queue with in-memory resources.
use super::*;
use crate::entities::honey_slide_tests::falling_item;
use crate::items::{ItemInfo, Items};
use crate::particles::{ParticleEngine, ParticleLevel};
use horizon_assets::resource_source::{Resource, ResourceSource};
use horizon_world::{
    DATA_VERSION,
    collision::CachedCollisionRegistry,
    registry::{BlockRegistry, BlockStateId},
};
use std::sync::Arc;

fn with_air_level(run: impl FnOnce(&ParticleLevel<'_>)) {
    let air = BlockStateId(0);
    let states = || Tag::List(vec![Tag::String("minecraft:air".into())]);
    let registry = BlockRegistry::from_nbt(&Tag::compound([
        ("DataVersion", Tag::Int(DATA_VERSION)),
        ("states", states()),
        ("defaults", Tag::compound([("minecraft:air", Tag::Int(0))])),
    ]))
    .unwrap();
    let cached = CachedCollisionRegistry::from_nbt(
        &Tag::compound([
            ("DataVersion", Tag::Int(DATA_VERSION)),
            ("states", states()),
            ("shapes", Tag::List(vec![])),
            ("cached_shapes", Tag::IntArray(vec![-1])),
        ]),
        &registry,
    )
    .unwrap();
    let collision = BlockCollisionRegistry::new(Arc::new(cached)).unwrap();
    let facts = BlockFacts {
        states: vec![],
        air,
        woods: Default::default(),
        sign_texts: Default::default(),
    };
    let world = World::new(air, 0);
    run(&ParticleLevel {
        world: &world,
        facts: &facts,
        collision: &collision,
        player: None,
        cached_chunk: Default::default(),
    });
}

fn levitating(id: &str, value: serde_json::Value) -> Items {
    let mut items = Items::empty();
    let component = crate::scoreboard::json_to_tag(&value);
    items.items.insert(
        id.into(),
        ItemInfo {
            id: id.into(),
            custom_components: [("aeronautics:levitating".to_owned(), component)].into(),
            ..Default::default()
        },
    );
    items
}

fn move_drop(
    item: &mut ItemEntity,
    items: &Items,
    level: &ParticleLevel<'_>,
    heights: (f64, f64),
) -> ItemStep {
    item.tick_move_before_block_effects(
        level.world,
        level.facts,
        level.collision,
        true,
        None,
        heights,
        Some(items),
        &[],
        None,
        None,
        crate::test_resources::server_loop_context(),
    )
}

#[test]
fn dropped_powder_damps_motion_after_water_or_lava_buoyancy_and_before_vanilla_drag() {
    let id = "aeronautics:end_stone_powder";
    let items = levitating(id, serde_json::json!({"drag_fraction":0.85}));
    with_air_level(|level| {
        for (heights, drag, lift) in [
            ((0., 0.), 1.0_f32, 0.0_f32),
            ((f64::from(0.1_f32), 0.), 1., 0.),
            ((0.5, 0.), 0.99, 0.0005),
            ((0., 0.5), 0.95, 0.0005),
            ((0.5, 0.5), 0.99, 0.0005),
        ] {
            let mut item = falling_item(0., 0., 0., 1., 0., -1.);
            item.stack = ItemStack::new(id, 4);
            let displacement = Vec3::new(f64::from(drag), f64::from(lift), -f64::from(drag));
            let step = move_drop(&mut item, &items, level, heights);
            assert_eq!(step.movement, Some(displacement));
            assert_eq!(item.position, displacement);
            assert_eq!(item.velocity, displacement.scale(f64::from(0.85_f32)));
        }
        let mut plain = falling_item(0., 0., 0., 0., 0., 0.);
        plain.stack = ItemStack::new(id, 4);
        plain.stack.data_mut().set_other(
            "!aeronautics:levitating",
            Some(Tag::Compound(Default::default())),
        );
        move_drop(&mut plain, &items, level, (0., 0.));
        assert_eq!(plain.position.y, -ITEM_GRAVITY);
    });
}

#[test]
fn levitite_sparkle_follows_the_drops_previous_position_then_stays_lit_until_expiry() {
    let id = "aeronautics:levitite";
    let items = levitating(
        id,
        serde_json::json!({"drag_fraction":0.93,
        "particle":{"type":"aeronautics:levitite_sparkle", "color":0x8fcc96}}),
    );
    let frames: Vec<_> = (1..=8)
        .map(|i| format!("aeronautics:levitite{i}"))
        .collect();
    let source = ResourceSource::indexed(
        [(
            "assets/aeronautics/particles/levitite_sparkle.json".to_owned(),
            Resource::bytes(serde_json::to_vec(&serde_json::json!({"textures":frames})).unwrap()),
        )]
        .into(),
    );
    let mut engine = ParticleEngine::new(&source, &Default::default(), &Default::default());
    engine.seed_randoms(0, 0, 0); // first level roll 0.731, below 54/64
    with_air_level(|level| {
        let mut item = falling_item(0., 0., 0., 2., 1., -2.);
        item.stack = ItemStack::new(id, 64);
        let step = move_drop(&mut item, &items, level, (0., 0.));
        assert_eq!(item.position, Vec3::new(2., 1., -2.));
        assert_eq!(item.velocity, item.position.scale(f64::from(0.93_f32)));
        step.levitite_sparkle(&mut item, &items, &mut engine);
        for age in 1..=16 {
            engine.tick(level);
            assert_eq!(engine.len(), 1);
            let p = engine.snapshot(engine.live().next().unwrap());
            assert_eq!((p.age, p.lifetime), (age, 16));
            assert_eq!((p.velocity, p.previous), ([0.; 3], p.position));
            let [x, y, z] = p.position;
            assert!(x.abs() <= 0.401 && (y - 0.3).abs() <= 0.401 && z.abs() <= 0.401);
            let quad = p.quad.unwrap();
            assert_eq!(quad.light, 0xf000f0);
            assert_eq!(quad.rgba, [143. / 255., 204. / 255., 150. / 255., 1.]);
            let variants = match age {
                1..=4 => [6, 7],
                5..=8 => [4, 5],
                9..=12 => [2, 3],
                _ => [1, 1],
            };
            assert!(
                variants
                    .iter()
                    .any(|i| quad.sprite == format!("aeronautics:particle/levitite{i}"))
            );
        }
        engine.tick(level);
        assert!(engine.is_empty());
        // Neither a skipped move nor a removed component consumes a sparkle roll.
        let before = engine.level_random().clone().next_long();
        ItemStep {
            movement: None,
            ..step
        }
        .levitite_sparkle(&mut item, &items, &mut engine);
        item.stack.data_mut().set_other(
            "!aeronautics:levitating",
            Some(Tag::Compound(Default::default())),
        );
        step.levitite_sparkle(&mut item, &items, &mut engine);
        assert_eq!(engine.level_random().next_long(), before);
        engine.tick(level);
        assert!(engine.is_empty());
    });
}
