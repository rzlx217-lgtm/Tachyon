//! Additional loot from the JAR's global modifiers. Vanilla drops stay intact
//! except for the explicit pumpkin replacement when the knife lacks Silk Touch.
use super::{Deserialize, HashMap, RECIPES};

#[derive(Deserialize)]
struct Rule(String, u32, f32, Option<String>, bool, Option<String>);

#[derive(Deserialize)]
pub(super) struct Tables {
    chests: HashMap<String, String>,
    blocks: HashMap<String, Rule>,
}

pub fn chest(id: &str) -> Option<&'static str> {
    RECIPES.loot.chests.get(id).map(String::as_str)
}

#[derive(Debug, PartialEq)]
pub struct Harvest {
    pub item: &'static str,
    pub count: u32,
    pub replace: Option<&'static str>,
}

/// Called for a successful knife harvest, with the state before removal.
pub fn harvest(
    id: &str,
    age: Option<&str>,
    bites: Option<&str>,
    silk: bool,
    roll: impl FnOnce() -> f32,
) -> Option<Harvest> {
    let Rule(item, count, chance, mature, pastry, replace) = RECIPES.loot.blocks.get(id)?;
    if (silk && replace.is_some())
        || (mature.is_some() && mature.as_deref() != age)
        || (*chance < 1.0 && roll() >= *chance)
    {
        return None;
    }
    let eaten = if *pastry {
        bites.unwrap_or("0").parse().ok()?
    } else {
        0
    };
    let count = count.checked_sub(eaten)?;
    (count > 0).then_some(Harvest {
        item,
        count,
        replace: replace.as_deref(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knife_chances_stages_silk_touch_and_leftover_slices() {
        let always = || panic!("guaranteed drops must not draw random numbers");
        for (crop, age) in [
            ("minecraft:wheat", "7"),
            ("farmersdelight:rice_panicles", "3"),
        ] {
            assert!(harvest(crop, Some("2"), None, false, always).is_none());
            assert_eq!(
                harvest(crop, Some(age), None, false, always).unwrap().item,
                "farmersdelight:straw"
            );
        }
        for (block, p) in [
            ("minecraft:short_grass", 0.2),
            ("minecraft:tall_grass", 0.2),
            ("farmersdelight:sandy_shrub", 0.3),
        ] {
            assert!(harvest(block, None, None, false, || p).is_none());
            assert_eq!(
                harvest(block, None, None, false, || p - 0.001)
                    .unwrap()
                    .count,
                1
            );
        }
        assert!(harvest("minecraft:pumpkin", None, None, true, always).is_none());
        assert_eq!(
            harvest("minecraft:pumpkin", None, None, false, always),
            Some(Harvest {
                item: "farmersdelight:pumpkin_slice",
                count: 4,
                replace: Some("minecraft:pumpkin")
            })
        );
        assert_eq!(
            harvest("minecraft:red_candle_cake", None, None, false, always)
                .unwrap()
                .count,
            7
        );
        for (id, max) in [
            ("minecraft:cake", 7),
            ("farmersdelight:apple_pie", 4),
            ("farmersdelight:chocolate_pie", 4),
            ("farmersdelight:pumpkin_pie", 4),
            ("farmersdelight:sweet_berry_cheesecake", 4),
        ] {
            for n in 0..max {
                assert_eq!(
                    harvest(id, None, Some(&n.to_string()), false, always)
                        .unwrap()
                        .count,
                    max - n
                );
            }
            assert!(harvest(id, None, Some("8"), false, always).is_none());
        }
    }

    #[test]
    fn chest_targets_are_exact_and_never_recursive() {
        assert_eq!(RECIPES.loot.chests.len(), 14);
        assert_eq!(
            chest("minecraft:chests/village/village_butcher"),
            Some("farmersdelight:chests/fd_village_butcher")
        );
        assert!(chest("minecraft:chests/stronghold_library").is_none());
        for extra in RECIPES.loot.chests.values() {
            assert!(chest(extra).is_none());
        }
    }
}
