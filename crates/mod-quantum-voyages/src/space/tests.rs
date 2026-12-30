use super::*;
use std::collections::BTreeMap;

fn at(route: Route, seed: u64, x: i32, z: i32) -> BTreeMap<i32, Material> {
    let mut out = BTreeMap::new();
    column(route, seed, x, z, |y, block| {
        assert!((0..SPACE_HEIGHT).contains(&y));
        out.insert(y, block);
    });
    out
}

#[test]
fn pads_have_an_unbroken_floor_two_blocks_of_headroom_and_an_emergency_exit() {
    for seed in [0, 1, 5, 129, u64::MAX] {
        for route in [Route::Moon, Route::Belt] {
            for x in 6..=10 {
                for z in 6..=10 {
                    let pad = at(route, seed, x, z);
                    assert_eq!(pad[&64], Material::Pad);
                    assert!(!pad.contains_key(&65));
                    assert!(!pad.contains_key(&66));
                }
            }
            assert_eq!(at(route, seed, 8, 5)[&65], Material::Relay);
        }
    }
}

#[test]
fn the_heavy_berth_and_catwalk_are_clear_of_terrain_in_both_worlds() {
    let [cx, _, cz] = crate::rocket::blueprint::BERTH;
    for route in [Route::Moon, Route::Belt] {
        for x in -8_i32..=8 {
            for z in -8..=8 {
                let col = at(route, 27, cx + x, cz + z);
                assert!(matches!(col[&64], Material::Pad | Material::Light));
                assert!(col.range(65..).next().is_none());
            }
        }
        for z in cz..LANDING[2] - 4 {
            assert!(matches!(
                at(route, 5, cx, z)[&64],
                Material::Pad | Material::Light
            ));
        }
    }
}

#[test]
fn charts_locate_real_outcrops_on_both_sides_of_the_origin() {
    for seed in [0, 7, 154, u64::MAX] {
        for x in [-29_999_810, -99, -14, 0, 8, 73, 29_999_765] {
            for (route, material) in [
                (Route::Moon, Material::Prism),
                (Route::Belt, Material::Star),
            ] {
                let [a, b] = survey(route, x, 10 - x);
                assert!((a - x).abs() <= 32 && (b + x - 10).abs() <= 32);
                assert!(at(route, seed, a, b).values().any(|m| *m == material));
            }
        }
    }
}

#[test]
fn world_seed_changes_terrain_and_the_belt_has_open_space() {
    let heights = |seed| {
        (-100..100)
            .map(|x| moon_height(seed, x, 32))
            .collect::<Vec<_>>()
    };
    let first = heights(85);
    assert_eq!(first, heights(85));
    assert_ne!(first, heights(86));
    assert!(first.iter().max().unwrap() - first.iter().min().unwrap() > 8);
    assert!(at(Route::Belt, 10, 24, 24).is_empty());
    assert_eq!(at(Route::Moon, 10, 24, 24)[&0], Material::Bedrock);
}

#[test]
fn registered_dimensions_clear_max_height_vehicles_in_orbit_and_on_departure() {
    use mod_api::__private as api;
    let addon = crate::entry(|_, _, _| unreachable!("registration must not tick machines"));
    mod_api::testing::with_mods(vec![addon].into(), || {
        api::install_parts(api::mods(), &api::part_tests::rule_schema(), |s| {
            s.min_y == 0 && s.height % 16 == 0 && s.logical_height == s.height
        })
        .unwrap();
        let dimensions = api::dimension_declarations();
        assert_eq!(dimensions.len(), 3);
        let generators = api::chunk_generator_declarations();
        for id in [MOON, BELT, crate::rocket::blueprint::ORBIT] {
            let (_, settings) = dimensions.iter().find(|(name, _)| name == id).unwrap();
            assert!(
                generators
                    .iter()
                    .any(|(name, _, _)| name == &settings.generator)
            );
            use crate::rocket::{MAX_HEIGHT, blueprint as b};
            let highest_required = if id == b::ORBIT {
                // A cockpit three blocks above the pad, the rest of the nose
                // above it, and one block of drift at parking altitude.
                b::PARK[1] + MAX_HEIGHT - 3 + 1
            } else {
                // Cockpit at the very tip, including room for the pilot.
                b::BERTH[1] + MAX_HEIGHT + 2 + b::VACUUM_CLIMB + 6
            };
            assert!(highest_required < settings.min_y + settings.height);
            assert!(!settings.has_ender_dragon_fight);
            assert_eq!(settings.bed_can_set_spawn, "never");
        }
    });
}
