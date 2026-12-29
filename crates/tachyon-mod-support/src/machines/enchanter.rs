//! Enchantment Industry 2.4.2 Blaze Enchanter, ordinary XP without a template.
//! The host owns the live tag, item properties, world RNG and fluid storage.
use super::{experience_for_next_level, lantern::XP};
use crate::{
    backpacked::Stack,
    industry::{Output, valid_id},
};
use serde_json::{Map, Value};
use std::ops::RangeInclusive;

const ENCHANTMENTS: &str = "minecraft:enchantments";
const BOOK: &str = "minecraft:book";
const TIME: i32 = 200;

/// One registry entry. Cache inclusive min_cost..=max_cost for each level
/// in ascending order, starting at level one, when the pack loads.
pub struct Enchantment<'a> {
    pub id: &'a str,
    pub weight: i32,
    pub costs: &'a [RangeInclusive<i32>],
}

/// Supply the effective normal dial setting (default maximum 30) and the
/// expanded blaze_enchanter/enchanting tag in registry traversal order.
pub struct Enchanting<'a> {
    pub level: u16,
    pub tag: &'a [Enchantment<'a>],
    /// Return None unless the single item passes ItemStack.isEnchantable.
    pub enchantability: &'a dyn Fn(&Stack) -> Option<u32>,
    pub primary: &'a dyn Fn(&Stack, &str) -> bool,
    pub compatible: &'a dyn Fn(&str, &str) -> bool,
}

#[derive(Clone, Copy)]
struct Offer<'a> {
    id: &'a str,
    level: u8,
    weight: i32,
}

impl Enchanting<'_> {
    fn cost(&self) -> Option<u32> {
        let mut xp = 0i32;
        for i in 0..self.level.div_ceil(10) {
            xp = xp.checked_add(experience_for_next_level(i32::from(self.level - i))?)?;
        }
        (xp > 0).then_some(xp as u32)
    }

    fn adjusted_level(&self, item: &Stack) -> Option<i32> {
        let patch = item.components.as_object()?;
        if matches!(
            item.id.as_str(),
            "minecraft:enchanted_book"
                | "create_enchantment_industry:enchanting_template"
                | "create_enchantment_industry:super_enchanting_template"
        ) || patch.contains_key("!minecraft:enchantments")
            || patch
                .get(ENCHANTMENTS)
                .is_some_and(|v| v.as_object().is_none_or(|levels| !levels.is_empty()))
            || (item.id == BOOK
                && [
                    "minecraft:stored_enchantments",
                    "!minecraft:stored_enchantments",
                    "minecraft:max_stack_size",
                    "!minecraft:max_stack_size",
                ]
                .iter()
                .any(|key| patch.contains_key(*key)))
        {
            return None;
        }
        let value = i32::try_from((self.enchantability)(item)?).ok()?;
        let bonus = if value > 0 { 1 + value / 4 } else { 0 };
        let base = (i32::from(self.level) + bonus) as f32;
        Some(((base + base * 0.15).round() as i32).max(1))
    }

    fn offers<'a>(&'a self, item: &'a Stack, adjusted: i32) -> impl Iterator<Item = Offer<'a>> {
        self.tag.iter().filter_map(move |entry| {
            if entry.weight <= 0
                || entry.costs.len() > 255
                || !valid_id(entry.id)
                || (item.id != BOOK && !(self.primary)(item, entry.id))
            {
                return None;
            }
            let index = entry
                .costs
                .iter()
                .rposition(|range| range.contains(&adjusted))?;
            Some(Offer {
                id: entry.id,
                weight: entry.weight,
                level: (index + 1) as u8,
            })
        })
    }

    fn select(
        &self,
        item: &Stack,
        mut level: i32,
        draw: &mut dyn FnMut(i32) -> i32,
    ) -> Option<Value> {
        let mut pool: Vec<_> = self.offers(item, level).collect();
        let mut chosen = Vec::new();
        while !pool.is_empty() {
            let bound = pool
                .iter()
                .try_fold(0i32, |sum, offer| sum.checked_add(offer.weight))?;
            let mut roll = draw(bound);
            if !(0..bound).contains(&roll) {
                return None;
            }
            let picked = *pool.iter().find(|offer| {
                roll -= offer.weight;
                roll < 0
            })?;
            if !chosen.is_empty() {
                level /= 2;
            }
            chosen.push(picked);
            // Even the last available choice consumes a continuation draw.
            let more = draw(50);
            if !(0..50).contains(&more) {
                return None;
            }
            if more > level {
                break;
            }
            pool.retain(|other| other.id != picked.id && (self.compatible)(other.id, picked.id));
        }
        if item.id == BOOK && chosen.len() > 1 {
            let index = draw(chosen.len() as i32) as usize;
            if index >= chosen.len() {
                return None;
            }
            chosen.remove(index);
        }
        let mut result = Map::new();
        for offer in chosen {
            result.insert(offer.id.into(), offer.level.into());
        }
        (!result.is_empty()).then_some(Value::Object(result))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum EnchanterTick {
    Idle,
    Working,
    InvalidSelection,
    Enchanted { spent: u32 },
}

#[derive(Debug)]
pub struct BlazeEnchanter {
    seed: i64,
    remaining: i32,
    held: Option<Stack>,
}

impl BlazeEnchanter {
    pub fn new(seed: i64) -> Self {
        Self {
            seed,
            remaining: -1,
            held: None,
        }
    }

    /// Save Seed, ProcessingTime and HeldItem together with the host tank.
    pub fn restore(seed: i64, remaining: i32, held: Option<Stack>) -> Option<Self> {
        if !(-1..=TIME).contains(&remaining)
            || (remaining >= 0 && held.is_none())
            || held
                .as_ref()
                .is_some_and(|item| item.count != 1 || !valid_stack(item))
        {
            return None;
        }
        Some(Self {
            seed,
            remaining,
            held,
        })
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }
    pub fn processing_time(&self) -> i32 {
        self.remaining
    }
    pub fn held_item(&self) -> Option<&Stack> {
        self.held.as_ref()
    }

    /// Split one item before querying enchantability, even for stacked books.
    pub fn insert(&mut self, source: &mut Option<Stack>, rules: &Enchanting<'_>) -> bool {
        let Some(stack) = source.as_mut() else {
            return false;
        };
        if self.held.is_some() || !valid_stack(stack) {
            return false;
        }
        let mut item = stack.clone();
        item.count = 1;
        let Some(level) = rules.adjusted_level(&item) else {
            return false;
        };
        if rules.offers(&item, level).next().is_none() {
            return false;
        }
        self.held = Some(item);
        stack.count -= 1;
        if stack.count == 0 {
            *source = None;
        }
        true
    }

    /// Automatic extraction is blocked only while ProcessingTime is positive.
    pub fn extract(&mut self, force: bool) -> Option<Stack> {
        if !force && self.remaining > 0 {
            return None;
        }
        self.remaining = -1;
        self.held.take()
    }

    /// Pass a factory for LegacyRandom(seed).next_int_bound and a separate
    /// world next_long callback. Neither RNG runs during the countdown.
    pub fn tick<R: FnMut(i32) -> i32>(
        &mut self,
        rules: &Enchanting<'_>,
        tank: &mut Output,
        random: impl FnOnce(i64) -> R,
        next_seed: impl FnOnce() -> i64,
    ) -> EnchanterTick {
        let Some(item) = self.held.as_mut() else {
            return EnchanterTick::Idle;
        };
        let capacity = tank.capacity;
        let ready = rules
            .adjusted_level(item)
            .zip(tank.contents.as_mut())
            .and_then(|(level, fluid)| {
                rules.offers(item, level).next()?;
                let cost = rules.cost()?;
                (fluid.id == XP && (cost..=capacity).contains(&fluid.amount))
                    .then_some((level, cost, fluid))
            });
        let Some((level, cost, fluid)) = ready else {
            self.remaining = -1;
            return EnchanterTick::Idle;
        };
        if self.remaining != 0 {
            self.remaining = if self.remaining < 0 {
                TIME
            } else {
                self.remaining - 1
            };
            return EnchanterTick::Working;
        }
        let Some(levels) = rules.select(item, level, &mut random(self.seed)) else {
            return EnchanterTick::InvalidSelection;
        };
        if item.id == BOOK {
            item.id = "minecraft:enchanted_book".into();
            item.max_size = 1;
            item.components["minecraft:stored_enchantments"] = levels;
        } else {
            item.components[ENCHANTMENTS] = levels;
        }
        fluid.amount -= cost;
        if fluid.amount == 0 {
            tank.contents = None;
        }
        self.seed = next_seed();
        self.remaining = -1;
        EnchanterTick::Enchanted { spent: cost }
    }
}

fn valid_stack(item: &Stack) -> bool {
    valid_id(&item.id)
        && (1..=99).contains(&item.max_size)
        && (1..=item.max_size).contains(&item.count)
        && item.components.is_object()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{industry::Product, machines::lantern::ExperienceLantern};
    use serde_json::json;

    const TAG: &[Enchantment<'static>] = &[
        Enchantment {
            id: "minecraft:sharpness",
            weight: 10,
            costs: &[1..=21, 12..=32, 23..=43, 34..=54, 45..=65],
        },
        Enchantment {
            id: "minecraft:smite",
            weight: 5,
            costs: &[5..=25, 13..=33, 21..=41, 29..=49, 37..=57],
        },
        Enchantment {
            id: "minecraft:unbreaking",
            weight: 5,
            costs: &[5..=55, 13..=63, 21..=71],
        },
    ];

    fn rules() -> Enchanting<'static> {
        Enchanting {
            level: 30,
            tag: TAG,
            enchantability: &|item| match (item.id.as_str(), item.count) {
                ("minecraft:diamond_sword", 1) => Some(10),
                (BOOK, 1) => Some(1),
                _ => None,
            },
            primary: &|stack, _| stack.id == "minecraft:diamond_sword",
            compatible: &|a, b| a == "minecraft:unbreaking" || b == "minecraft:unbreaking",
        }
    }

    fn sword() -> Stack {
        Stack {
            id: "minecraft:diamond_sword".into(),
            count: 1,
            max_size: 1,
            components: json!({"minecraft:damage":9,"test:mark":17}),
        }
    }

    fn tank(amount: u32) -> Output {
        Output {
            capacity: 4000,
            contents: Some(Product {
                id: XP.into(),
                amount,
            }),
        }
    }

    fn without_roll(
        machine: &mut BlazeEnchanter,
        rules: &Enchanting<'_>,
        tank: &mut Output,
    ) -> EnchanterTick {
        machine.tick(
            rules,
            tank,
            |_| |_| panic!("unexpected roll"),
            || panic!("unexpected seed"),
        )
    }

    #[test]
    fn lantern_pays_once_for_weighted_compatible_enchantments_after_reload() {
        // Dial 30 costs 112 + 107 + 102 XP. Diamond's 10 enchantability
        // gives round(33 + 33 * .15) = 38, qualifying for Smite V.
        let mut lamp = ExperienceLantern::default();
        lamp.tick(10, &mut [], &mut [330]);
        let mut xp = Output {
            capacity: 4000,
            contents: None,
        };
        assert_eq!(lamp.drain_into(&mut xp, 321), 321);
        let rules = rules();
        let mut machine = BlazeEnchanter::new(-4);
        let mut input = Some(sword());
        assert!(machine.insert(&mut input, &rules));
        assert!(input.is_none());
        assert_eq!(
            without_roll(&mut machine, &rules, &mut xp),
            EnchanterTick::Working
        );
        assert_eq!(machine.processing_time(), 200);
        assert!(machine.extract(false).is_none());
        for _ in 0..200 {
            assert_eq!(
                without_roll(&mut machine, &rules, &mut xp),
                EnchanterTick::Working
            );
        }
        assert_eq!(machine.processing_time(), 0);
        assert_eq!(xp, tank(321));
        assert_eq!(machine.held_item(), Some(&sword()));
        let mut machine = BlazeEnchanter::restore(
            machine.seed(),
            machine.processing_time(),
            machine.held_item().cloned(),
        )
        .unwrap();
        // First roll selects Smite, excluding Sharpness. The inclusive
        // continuation at 38 leaves only Unbreaking in the weighted pool.
        let mut draws = [(20, 10), (50, 38), (5, 4), (50, 49)].into_iter();
        let draw = |bound| {
            let (expected, value) = draws.next().unwrap();
            assert_eq!(expected, bound);
            value
        };
        let tick = machine.tick(
            &rules,
            &mut xp,
            move |seed| {
                assert_eq!(seed, -4);
                draw
            },
            || 471,
        );
        assert_eq!(tick, EnchanterTick::Enchanted { spent: 321 });
        assert_eq!(draws.next(), None);
        assert_eq!(xp.contents, None);
        assert_eq!(lamp.stored(), 9);
        assert_eq!(machine.seed(), 471);
        let mut xp = tank(4000);
        assert_eq!(
            without_roll(&mut machine, &rules, &mut xp),
            EnchanterTick::Idle
        );
        let mut expected = sword();
        expected.components[ENCHANTMENTS] = json!({"minecraft:smite":5,"minecraft:unbreaking":3});
        assert_eq!(machine.extract(false), Some(expected));
        assert_eq!(xp, tank(4000));
    }

    #[test]
    fn book_loses_one_random_enchantment_and_keeps_its_patch() {
        let mut machine = BlazeEnchanter::new(9);
        let mut books = Some(Stack {
            id: BOOK.into(),
            count: 2,
            max_size: 64,
            components: json!({"minecraft:custom_name":"Copy"}),
        });
        let rules = rules();
        assert!(machine.insert(&mut books, &rules));
        assert!(!machine.insert(&mut books, &rules));
        assert_eq!(books.unwrap().count, 1);
        let mut machine = BlazeEnchanter::restore(9, 0, machine.extract(true)).unwrap();
        let mut xp = tank(322);
        let mut draws = [0, 1, 0, 49, 1].into_iter();
        let tick = machine.tick(&rules, &mut xp, |_| move |_| draws.next().unwrap(), || 11);
        assert_eq!(tick, EnchanterTick::Enchanted { spent: 321 });
        assert_eq!(xp, tank(1));
        assert_eq!(
            machine.extract(false),
            Some(Stack {
                id: "minecraft:enchanted_book".into(),
                count: 1,
                max_size: 1,
                components: json!({"minecraft:custom_name":"Copy", "minecraft:stored_enchantments":{"minecraft:sharpness":4}}),
            })
        );
    }

    #[test]
    fn invalidated_work_restarts_without_charging_or_advancing_seed() {
        for (id, amount, tag, level) in [
            (XP, 320, TAG, 30),
            ("minecraft:water", 321, TAG, 30),
            (XP, 4001, TAG, 30),
            (XP, 321, &[][..], 30),
            (XP, 321, TAG, 0),
        ] {
            let mut machine = BlazeEnchanter::restore(27, 0, Some(sword())).unwrap();
            let mut xp = tank(amount);
            xp.contents.as_mut().unwrap().id = id.into();
            let before = xp.clone();
            let current = Enchanting {
                tag,
                level,
                ..rules()
            };
            assert_eq!(
                without_roll(&mut machine, &current, &mut xp),
                EnchanterTick::Idle
            );
            assert_eq!(machine.processing_time(), -1);
            assert_eq!(xp, before);
            assert_eq!(machine.seed(), 27);
            assert_eq!(
                without_roll(&mut machine, &rules(), &mut tank(321)),
                EnchanterTick::Working
            );
            assert_eq!(machine.processing_time(), 200);
            assert_eq!(machine.extract(true), Some(sword()));
        }
    }

    #[test]
    fn no_valid_offer_or_bad_weighted_draw_preserves_inventory() {
        let mut machine = BlazeEnchanter::new(7);
        let mut input = Some(sword());
        let denied = Enchanting {
            primary: &|_, _| false,
            ..rules()
        };
        assert!(!machine.insert(&mut input, &denied));
        assert_eq!(input, Some(sword()));
        let mut machine = BlazeEnchanter::restore(7, 0, input).unwrap();
        let mut xp = tank(321);
        assert_eq!(
            machine.tick(&rules(), &mut xp, |_| |bound| bound, || panic!()),
            EnchanterTick::InvalidSelection
        );
        assert_eq!(xp, tank(321));
        assert_eq!(machine.seed(), 7);
        assert_eq!(machine.extract(false), Some(sword()));
    }
}
