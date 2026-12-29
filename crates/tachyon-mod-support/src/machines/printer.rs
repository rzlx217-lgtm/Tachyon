//! Enchantment Industry 2.4.2 Printer, enchanted-book filter only. The host
//! supplies the active registry, normalized item components and belt slots.
use super::lantern::XP;
use crate::{
    backpacked::Stack,
    industry::{Output, valid_id},
};
use serde_json::Value;

const STORED: &str = "minecraft:stored_enchantments";
const ENCHANTED_BOOK: &str = "minecraft:enchanted_book";

/// Resolve printer/deny first, then the first custom_cost entry matching
/// the exact level, otherwise the active enchantment's minimum cost curve.
pub enum PrintPrice {
    Denied,
    Custom(u32),
    Minimum { base: i32, per_level: i32 },
}

impl PrintPrice {
    fn cost(self, level: u8, multiplier: f64) -> Option<u32> {
        let (base, per_level) = match self {
            Self::Denied => return None,
            Self::Custom(cost) => return Some(cost),
            Self::Minimum { base, per_level } => (base, per_level),
        };
        // CEIEnchantmentHelper.getEnchantmentCost sums the XP for the next
        // level at each minimum, then the printer truncates per enchantment.
        let mut total = 0i32;
        for i in 0..i32::from(level) {
            let minimum = base.checked_add(per_level.checked_mul(i)?)?;
            let xp = match minimum {
                ..0 => return None,
                0..15 => minimum * 2 + 7,
                15..30 => minimum * 5 - 38,
                _ => minimum.checked_mul(9)? - 158,
            };
            total = total.checked_add(xp)?;
        }
        let scaled = f64::from(total) * multiplier;
        (scaled <= f64::from(i32::MAX)).then_some(scaled as u32)
    }
}

/// Rebuild when PrintingTemplate, tags, costs or configuration change.
/// Supports the default printingEnchantedBookDenylistStopCopying = true.
#[derive(Debug)]
pub struct BookPrint {
    levels: Value,
    cost: u32,
}

impl BookPrint {
    /// `stored_enchantments` is Horizon's flat map of registry ids to levels.
    /// Return None from the lookup for an unknown enchantment.
    pub fn from_template(
        template: &Stack,
        multiplier: f64,
        lookup: impl Fn(&str, u8) -> Option<PrintPrice>,
    ) -> Option<Self> {
        if template.id != ENCHANTED_BOOK
            || template.count != 1
            || !(1..=99).contains(&template.max_size)
            || !(0.01..=100.0).contains(&multiplier)
            || template
                .components
                .get("!minecraft:stored_enchantments")
                .is_some()
        {
            return None;
        }
        let levels = template.components.get(STORED)?;
        let mut cost = 0u32;
        for (id, value) in levels.as_object()? {
            let level = u8::try_from(value.as_u64()?).ok()?;
            if !valid_id(id) || level == 0 {
                return None;
            }
            cost = cost.checked_add(lookup(id, level)?.cost(level, multiplier)?)?;
        }
        (1..=i32::MAX as u32).contains(&cost).then(|| Self {
            levels: levels.clone(),
            cost,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PrinterTick {
    Pass,
    Hold,
    Printed { spent: u32 },
}

#[derive(Debug)]
pub struct Printer {
    remaining: i32,
}

impl Default for Printer {
    fn default() -> Self {
        Self { remaining: -1 }
    }
}

impl Printer {
    /// The block entity saves ProcessingTicks separately from the filter.
    pub fn restore(processing_ticks: i32) -> Option<Self> {
        (-1..=50).contains(&processing_ticks).then_some(Self {
            remaining: processing_ticks,
        })
    }

    pub fn processing_ticks(&self) -> i32 {
        self.remaining
    }

    /// Call once per server tick, including the return stroke with no input.
    /// Run the block clock before the held-item callback. A blocked output
    /// misses this stroke and can retry after the printer returns to idle.
    pub fn tick(
        &mut self,
        template: Option<&BookPrint>,
        tank: &mut Output,
        input: &mut Option<Stack>,
        output: &mut Option<Stack>,
    ) -> PrinterTick {
        if self.remaining >= 0 {
            self.remaining -= 1;
        }
        let Some(book) = input.as_mut() else {
            return PrinterTick::Pass;
        };
        if !matches!(self.remaining, -1 | 5) {
            return PrinterTick::Hold;
        }
        let Some(print) = template else {
            return PrinterTick::Pass;
        };
        if book.id != "minecraft:book"
            || !(1..=99).contains(&book.max_size)
            || !(1..=book.max_size).contains(&book.count)
            || !book.components.is_object()
            || book.components.get("minecraft:max_stack_size").is_some()
            || book.components.get("!minecraft:max_stack_size").is_some()
            || print.cost > tank.capacity
        {
            return PrinterTick::Pass;
        }
        let Some(fluid) = tank.contents.as_mut() else {
            return PrinterTick::Hold;
        };
        if fluid.id != XP || fluid.amount > tank.capacity {
            return PrinterTick::Pass;
        }
        if fluid.amount < print.cost || output.is_some() {
            return PrinterTick::Hold;
        }
        if self.remaining == -1 {
            self.remaining = 50;
            return PrinterTick::Hold;
        }
        // transmuteCopy retains the input's component patch, not the filter's.
        let mut result = book.clone();
        result.id = ENCHANTED_BOOK.into();
        result.count = 1;
        result.max_size = 1;
        let components = result
            .components
            .as_object_mut()
            .expect("checked book components");
        components.remove("!minecraft:stored_enchantments");
        components.insert(STORED.into(), print.levels.clone());
        book.count -= 1;
        if book.count == 0 {
            *input = None;
        }
        fluid.amount -= print.cost;
        if fluid.amount == 0 {
            tank.contents = None;
        }
        *output = Some(result);
        PrinterTick::Printed { spent: print.cost }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{industry::Product, machines::lantern::ExperienceLantern};
    use serde_json::json;

    fn filter(levels: Value) -> Stack {
        Stack {
            id: ENCHANTED_BOOK.into(),
            count: 1,
            max_size: 1,
            components: json!({(STORED): levels, "minecraft:custom_name": "Master"}),
        }
    }

    fn books(count: u32) -> Stack {
        Stack {
            id: "minecraft:book".into(),
            count,
            max_size: 64,
            components: json!({"minecraft:custom_name": "Copy", "test:mark": 17}),
        }
    }

    fn sharpness(id: &str, _: u8) -> Option<PrintPrice> {
        (id == "minecraft:sharpness").then_some(PrintPrice::Minimum {
            base: 1,
            per_level: 11,
        })
    }

    #[test]
    fn lantern_pays_for_one_copy_after_reload_and_the_next_book_stays_held() {
        // Sharpness IV uses minimum levels 1, 12, 23 and 34, costing
        // 9 + 31 + 77 + 148 XP respectively.
        let original = filter(json!({"minecraft:sharpness":4}));
        let print = BookPrint::from_template(&original, 1.0, sharpness).unwrap();
        let mut lamp = ExperienceLantern::default();
        assert_eq!(lamp.tick(10, &mut [], &mut [300]), 300);
        let mut tank = Output {
            capacity: 4000,
            contents: None,
        };
        let mut printer = Printer::default();
        let mut input = Some(books(2));
        let mut output = None;
        assert_eq!(lamp.drain_into(&mut tank, 264), 264);
        assert_eq!(
            printer.tick(Some(&print), &mut tank, &mut input, &mut output),
            PrinterTick::Hold
        );
        assert_eq!(printer.processing_ticks(), -1);
        assert_eq!(lamp.drain_into(&mut tank, 1), 1);
        for _ in 0..45 {
            assert_eq!(
                printer.tick(Some(&print), &mut tank, &mut input, &mut output),
                PrinterTick::Hold
            );
        }
        assert_eq!(printer.processing_ticks(), 6);
        assert_eq!(input, Some(books(2)));
        assert_eq!(tank.contents.as_ref().unwrap().amount, 265);
        assert!(output.is_none());
        let mut printer = Printer::restore(printer.processing_ticks()).unwrap();
        assert_eq!(
            printer.tick(Some(&print), &mut tank, &mut input, &mut output),
            PrinterTick::Printed { spent: 265 }
        );
        assert_eq!(input, Some(books(1)));
        assert_eq!(lamp.stored(), 35);
        assert_eq!(tank.contents, None);
        assert_eq!(
            output.take(),
            Some(Stack {
                id: ENCHANTED_BOOK.into(),
                count: 1,
                max_size: 1,
                components: json!({"minecraft:custom_name":"Copy", "test:mark":17, (STORED):{"minecraft:sharpness":4}})
            })
        );
        assert_eq!(original, filter(json!({"minecraft:sharpness":4})));
        assert_eq!(
            printer.tick(Some(&print), &mut tank, &mut input, &mut output),
            PrinterTick::Hold
        );
        assert!(output.is_none());
    }

    #[test]
    fn finished_stroke_rechecks_fluid_template_and_output_before_spending() {
        let template = filter(json!({"minecraft:sharpness":1}));
        let print = BookPrint::from_template(&template, 1.0, sharpness).unwrap();
        for (fluid, amount, active, blocked, expected) in [
            (XP, 8, true, false, PrinterTick::Hold),
            (XP, 9, true, true, PrinterTick::Hold),
            (XP, 9, false, false, PrinterTick::Pass),
            ("minecraft:water", 9, true, false, PrinterTick::Pass),
            (XP, 4001, true, false, PrinterTick::Pass),
        ] {
            let mut printer = Printer::restore(6).unwrap();
            let mut input = Some(books(1));
            let mut output = blocked.then(|| template.clone());
            let mut tank = Output {
                capacity: 4000,
                contents: Some(Product {
                    id: fluid.into(),
                    amount,
                }),
            };
            let before = (input.clone(), output.clone(), tank.clone());
            assert_eq!(
                printer.tick(active.then_some(&print), &mut tank, &mut input, &mut output),
                expected
            );
            assert_eq!((input, output, tank), before);
        }
    }

    #[test]
    fn pricing_truncates_each_enchantment_and_custom_cost_bypasses_the_multiplier() {
        let original = filter(json!({"minecraft:sharpness":1,"test:other":1,"test:custom":3}));
        let print = BookPrint::from_template(&original, 0.5, |id, level| match (id, level) {
            ("test:custom", 3) => Some(PrintPrice::Custom(20)),
            ("test:other", 1) => Some(PrintPrice::Minimum {
                base: 2,
                per_level: 0,
            }),
            _ => sharpness(id, level),
        })
        .unwrap();
        let mut tank = Output {
            capacity: 4000,
            contents: Some(Product {
                id: XP.into(),
                amount: 30,
            }),
        };
        let mut input = Some(books(1));
        let mut output = None;
        assert_eq!(
            Printer::restore(6)
                .unwrap()
                .tick(Some(&print), &mut tank, &mut input, &mut output),
            PrinterTick::Printed { spent: 29 }
        );
        assert!(input.is_none());
        assert_eq!(tank.contents.unwrap().amount, 1);
        assert_eq!(
            output.unwrap().components[STORED],
            original.components[STORED]
        );
    }

    #[test]
    fn invalid_or_denied_enchantments_reject_the_entire_template() {
        for levels in [
            json!({}),
            json!({"minecraft:sharpness":0}),
            json!({"minecraft:sharpness":256}),
            json!({"minecraft:sharpness":1,"test:unknown":1}),
            json!({"minecraft:sharpness":1,"test:denied":1}),
        ] {
            assert!(
                BookPrint::from_template(&filter(levels), 1.0, |id, level| {
                    if id == "test:denied" {
                        Some(PrintPrice::Denied)
                    } else {
                        sharpness(id, level)
                    }
                })
                .is_none()
            );
        }
    }
}
