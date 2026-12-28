//! A state's `PathType` follows the `isPathfindable(LAND)` answer a mod part gave (arismoko/horizon#3179). The
//! expected types are vanilla 26.3's `WalkNodeEvaluator.getPathTypeFromState`: air and the
//! block-specific types come first, then `Blocked` when the state is not land-pathfindable, else
//! `Water` for a water state, else `Open`.
use super::{MobData, PartAnswers, PathComputationType, PathType};
use crate::blocks::BlockFacts;
use horizon_world::registry::{BlockRegistry, BlockStateId};

#[test]
fn stove_only_overrides_brick_paths_while_lit() {
    let registry = BlockRegistry::from_facts_json(
        &br#"{
        "states": [
            [0,false,false,0,{"id":"farmersdelight:stove","properties":{"lit":"false"}}],
            [0,false,false,0,{"id":"farmersdelight:stove","properties":{"lit":"true"}}],
            [0,false,false,0,{"id":"minecraft:furnace","properties":{"lit":"true"}}]
        ], "defaults":{"farmersdelight:stove":0,"minecraft:furnace":2}
    }"#[..],
    )
    .unwrap();
    let mut data = MobData::from_json(&serde_json::json!({
        "states": [["BLOCKED",0,1],["BLOCKED",0,1],["BLOCKED",0,1]]
    }));
    data.bind_farmers_delight_paths(&registry);
    assert_eq!(
        [0, 1, 2].map(|id| data.path_type(BlockStateId(id))),
        [PathType::Blocked, PathType::Fire, PathType::Blocked]
    );
    assert_eq!(
        super::vanilla_adjacent(data.path_type(BlockStateId(1))),
        Some(PathType::FireInNeighbor)
    );
}

#[test]
fn rope_paths_allow_all_movement_types_and_keep_water_nodes() {
    let registry = BlockRegistry::from_facts_json(
        &br#"{
        "states": [
            [0,false,false,0,{"id":"farmersdelight:rope","properties":{"waterlogged":"false","east":"true"}}],
            [0,false,false,0,{"id":"farmersdelight:rope","properties":{"waterlogged":"true","east":"false"}}],
            [0,false,false,0,{"id":"minecraft:iron_bars"}]
        ], "defaults":{"farmersdelight:rope":0,"minecraft:iron_bars":2}
    }"#[..],
    )
    .unwrap();
    let mut data = MobData::from_json(&serde_json::json!({
        "states": [["BLOCKED",640,1],["BLOCKED",512,1],["BLOCKED",640,1]]
    }));
    data.bind_farmers_delight_paths(&registry);
    let ids = [0, 1, 2].map(BlockStateId);
    for kind in PathComputationType::ALL {
        assert_eq!(
            ids.map(|id| data.pathfindable(id, kind)),
            [true, true, false]
        );
    }
    assert_eq!(
        ids.map(|id| data.path_type(id)),
        [PathType::Open, PathType::Water, PathType::Blocked]
    );
    assert_eq!(ids.map(|id| data.state(id).top), [0.0, 0.0, 1.0]);
}

/// The prepared 26.3 resources the game tests read: a missing folder fails the test.
fn load() -> (&'static BlockRegistry, BlockFacts, MobData) {
    let root = std::path::PathBuf::from(
        std::env::var_os("HORIZON_TEST_RESOURCES")
            .expect("HORIZON_TEST_RESOURCES names the prepared 26.3 resources"),
    );
    let registry = crate::assets::Assets::load(&root).unwrap().registry;
    let facts = BlockFacts::load(&root, registry).unwrap();
    let data = MobData::load(
        &horizon_assets::resource_source::ResourceRoot::directory(root),
        &facts,
    );
    (registry, facts, data)
}

#[test]
#[ignore = "daily"]
fn a_states_path_type_follows_the_land_answer_its_parts_gave() {
    let (registry, facts, data) = load();
    let state = |name: &str| registry.default_state(name).unwrap();
    let names = [
        "minecraft:glass",
        "minecraft:short_grass",
        "minecraft:seagrass",
        "minecraft:oak_fence",
        "minecraft:oak_leaves",
        "minecraft:air",
    ];
    let exported = names.map(|name| data.path_type(state(name)));
    assert_eq!(
        exported,
        [
            PathType::Blocked,
            PathType::Open,
            PathType::Water,
            PathType::Fence,
            PathType::Leaves,
            PathType::Open,
        ]
    );
    // Glass becomes land; grass, seagrass, the fence, the leaves and air stop being land.
    let glass = state("minecraft:glass");
    let land: Box<[u8]> = (0..data.states.len())
        .map(|i| {
            let id = BlockStateId(i as u32);
            PathComputationType::ALL
                .into_iter()
                .filter(|&kind| {
                    if kind == PathComputationType::Land {
                        id == glass
                    } else {
                        data.block_pathfindable(id, kind)
                    }
                })
                .fold(0, |bits, kind| bits | PartAnswers::pathfindable_bit(kind))
        })
        .collect();
    data.resolve_parts(
        &facts,
        &PartAnswers {
            pathfindable: Some(&land),
        },
    );
    assert_eq!(
        names.map(|name| data.path_type(state(name))),
        [
            PathType::Open,
            PathType::Blocked,
            PathType::Blocked,
            // Fences, leaves and air have types of their own, asked before `isPathfindable`.
            PathType::Fence,
            PathType::Leaves,
            PathType::Open,
        ]
    );
    // Adjacency is positional now; its fluid fallback is covered by native_path_types_tests.
    // Without the answers, every state is back to its exported type.
    data.resolve_parts(&facts, &PartAnswers::default());
    assert_eq!(names.map(|name| data.path_type(state(name))), exported);
    for (i, row) in data.states.iter().enumerate() {
        assert_eq!(data.path_type(BlockStateId(i as u32)), row.path);
    }
}
