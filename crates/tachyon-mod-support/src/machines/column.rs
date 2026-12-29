//! Petrochem 1.3.3 distillation. The host supplies the connected steel tank,
//! its registered outlets and the controller's separate fluid inventories.
use super::Recipes;
use crate::industry::{Mode, Output, ProcessError, Product, Recipe};
use std::sync::Arc;

mod block;
pub use block::{ColumnData, OutletData, SteelTank};

/// Observations from one steel tank controller, once per server tick.
#[derive(Clone, Copy, Debug)]
pub struct Column {
    pub mode: Mode,
    pub base_y: i32,
    pub height: u16,
    pub width: u8,
    pub heat: f32,
}

/// Y of the steel tank touched by this outlet's TANK_FACE.
pub struct Outlet<'a> {
    pub tank_y: i32,
    pub tank: &'a mut Output,
}

/// The host identifies the steam input and the dedicated air output by fluid.
pub struct ColumnTanks<'a, 'tank> {
    pub feed: &'a mut Product,
    pub steam_mb: &'a mut u32,
    pub air_mb: &'a mut u32,
    pub outlets: &'a mut [Outlet<'tank>],
}

#[derive(Debug, PartialEq, Eq)]
pub enum ColumnTick {
    Idle,
    Paused,
    Waiting,
    Blocked,
    Distilled,
}

#[derive(Debug, Default)]
pub struct DistillationController {
    recipe: Option<Arc<Recipe>>,
    timer: i64,
}

impl Column {
    // SteelTankBlockEntity.getOutputNumber, converted to a zero-based index.
    // The base occupies a single layer, then each pair shares an outlet.
    fn fraction(self, y: i32) -> Option<usize> {
        let dy = u16::try_from(y.checked_sub(self.base_y)?).ok()?;
        (dy < self.height).then(|| usize::from(dy).div_ceil(2))
    }

    fn ready(self, steam: u32, air: u32) -> bool {
        self.width >= 2
            && match self.mode {
                Mode::Flash => steam >= 1000,
                Mode::Atmospheric => self.width == 3 && self.heat.is_finite() && self.heat > 1.0,
                Mode::Vacuum => air < 500 && self.heat.is_finite() && self.heat > 1.0,
                _ => false,
            }
    }
}

impl DistillationController {
    /// DistillationControllerBlockEntity.tick. Only a complete set of live
    /// outlets may commit. A stale or ambiguous registration cannot drop a
    /// fraction or transfer it twice. Vacuum air accumulates even while idle.
    pub fn tick(
        &mut self,
        recipes: &Recipes,
        column: Column,
        tanks: ColumnTanks<'_, '_>,
        tag_matches: impl Fn(&str, &str) -> bool,
    ) -> ColumnTick {
        let ColumnTanks {
            feed,
            steam_mb,
            air_mb,
            outlets,
        } = tanks;
        if !matches!(column.mode, Mode::Flash | Mode::Atmospheric | Mode::Vacuum) {
            self.recipe = None;
            return ColumnTick::Idle;
        }
        if column.mode == Mode::Vacuum && *air_mb < 8000 {
            *air_mb = (*air_mb + 15 * u32::from(column.height)).min(8000);
        }
        let Some(recipe) = recipes
            .selected_machine(column.mode, &feed.id, &tag_matches)
            .filter(|recipe| feed.amount >= recipe.input_amount())
        else {
            self.recipe = None;
            return ColumnTick::Idle;
        };
        // The reference recipes omit processing_time. Create defaults it to 0.
        let duration = i64::from(recipe.ticks().unwrap_or(0));
        if !self
            .recipe
            .as_ref()
            .is_some_and(|old| Arc::ptr_eq(old, recipe))
        {
            self.recipe = Some(Arc::clone(recipe));
            self.timer = duration;
        }
        if !column.ready(*steam_mb, *air_mb) || outlets.len() < recipe.products().len() {
            return ColumnTick::Paused;
        }
        if self.timer > 0 {
            self.timer -= if column.mode == Mode::Flash {
                2
            } else {
                i64::from(column.heat as i32)
            };
            return ColumnTick::Waiting;
        }
        let mut order = vec![None; recipe.products().len()];
        for (index, outlet) in outlets.iter().enumerate() {
            if let Some(slot) = column
                .fraction(outlet.tank_y)
                .and_then(|i| order.get_mut(i))
                && slot.replace(index).is_some()
            {
                return ColumnTick::Blocked;
            }
        }
        let Some(order) = order.into_iter().collect::<Option<Vec<_>>>() else {
            return ColumnTick::Blocked;
        };
        let mut staged: Vec<_> = order
            .iter()
            .map(|&index| outlets[index].tank.clone())
            .collect();
        match recipe.process(column.mode, feed, &mut 0, &mut staged, tag_matches) {
            Ok(()) => {
                for (index, contents) in order.into_iter().zip(staged) {
                    *outlets[index].tank = contents;
                }
                if column.mode == Mode::Flash {
                    *steam_mb -= 500;
                }
                self.timer = duration;
                ColumnTick::Distilled
            }
            Err(ProcessError::BlockedOutput) => {
                self.timer += 50;
                ColumnTick::Blocked
            }
            Err(_) => {
                self.recipe = None;
                ColumnTick::Idle
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn product(id: &str, amount: u32) -> Product {
        Product {
            id: format!("petrochem:{id}"),
            amount,
        }
    }

    fn recipes(mode: &str, amount: u32, results: &[(&str, u32)]) -> Recipes {
        let results: Vec<_> = results
            .iter()
            .map(|(id, amount)| {
                json!({
                    "id": format!("petrochem:{id}"), "amount": amount
                })
            })
            .collect();
        let recipe = serde_json::to_vec(&json!({
            "type": "petrochem:distilling", "mode": mode,
            "ingredients": [{"type":"neoforge:single", "amount":amount, "fluid":"petrochem:feed"}],
            "results": results
        }))
        .unwrap();
        let mut recipes = Recipes::default();
        assert!(
            recipes
                .load(
                    "data/petrochem/recipe/distilling/test.json",
                    &recipe,
                    |_| true
                )
                .unwrap()
        );
        recipes
    }

    struct Tanks<const N: usize> {
        feed: Product,
        steam: u32,
        air: u32,
        outputs: [Output; N],
        y: [i32; N],
    }

    impl<const N: usize> Tanks<N> {
        fn new(amount: u32, y: [i32; N]) -> Self {
            Self {
                feed: product("feed", amount),
                steam: 0,
                air: 0,
                y,
                outputs: std::array::from_fn(|_| Output {
                    contents: None,
                    capacity: 4000,
                }),
            }
        }

        fn run(
            &mut self,
            controller: &mut DistillationController,
            recipes: &Recipes,
            column: Column,
        ) -> ColumnTick {
            let mut outlets: Vec<_> = self
                .y
                .into_iter()
                .zip(&mut self.outputs)
                .map(|(tank_y, tank)| Outlet { tank_y, tank })
                .collect();
            controller.tick(
                recipes,
                column,
                ColumnTanks {
                    feed: &mut self.feed,
                    steam_mb: &mut self.steam,
                    air_mb: &mut self.air,
                    outlets: &mut outlets,
                },
                |_, _| false,
            )
        }
    }

    #[test]
    fn atmospheric_routes_by_steel_tank_height_and_requires_each_fraction_once() {
        let recipes = recipes(
            "DISTIL_ATMOSPHERIC",
            2000,
            &[
                ("oil_residue", 800),
                ("diesel", 400),
                ("kerosene", 300),
                ("heavy_naphta", 500),
            ],
        );
        let mut controller = DistillationController::default();
        let mut column = Column {
            mode: Mode::Atmospheric,
            base_y: -11,
            height: 6,
            width: 2,
            heat: 2.0,
        };
        let mut tanks = Tanks::new(2000, [-6, -11, -7, -9]);
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Paused
        );
        column.width = 3;
        column.heat = 1.0;
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Paused
        );
        column.heat = 1.5;
        for bad_y in [-10, -5, i32::MAX] {
            tanks.y[0] = bad_y;
            assert_eq!(
                tanks.run(&mut controller, &recipes, column),
                ColumnTick::Blocked
            );
            assert_eq!(tanks.feed.amount, 2000);
            assert!(tanks.outputs.iter().all(|tank| tank.contents.is_none()));
        }
        tanks.y[0] = -6;
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Distilled
        );
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Idle
        );
        assert_eq!(tanks.feed.amount, 0);
        assert_eq!(
            tanks.outputs.map(|t| t.contents),
            [
                Some(product("heavy_naphta", 500)),
                Some(product("oil_residue", 800)),
                Some(product("kerosene", 300)),
                Some(product("diesel", 400))
            ]
        );
    }

    #[test]
    fn flash_waits_after_blockage_then_debits_steam_and_feed_together() {
        let recipes = recipes(
            "DISTIL_FLASH",
            1200,
            &[("oil", 1000), ("light_naphta", 200), ("lpg", 200)],
        );
        let mut controller = DistillationController::default();
        let column = Column {
            mode: Mode::Flash,
            base_y: 24,
            height: 4,
            width: 2,
            heat: 0.0,
        };
        let mut tanks = Tanks::new(2400, [24, 25, 27]);
        tanks.steam = 999;
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Paused
        );
        tanks.steam = 1000;
        tanks.outputs[2].contents = Some(product("lpg", 3801));
        let original = tanks.outputs.clone();
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Blocked
        );
        assert_eq!(tanks.outputs, original);
        tanks.outputs[2].contents = Some(product("lpg", 3800));
        for _ in 0..25 {
            assert_eq!(
                tanks.run(&mut controller, &recipes, column),
                ColumnTick::Waiting
            );
        }
        assert_eq!((tanks.feed.amount, tanks.steam), (2400, 1000));
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Distilled
        );
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Paused
        );
        assert_eq!((tanks.feed.amount, tanks.steam), (1200, 500));
        assert_eq!(tanks.outputs[2].contents, Some(product("lpg", 4000)));
    }

    #[test]
    fn vacuum_checks_the_air_level_after_this_ticks_inflow() {
        let recipes = recipes(
            "DISTIL_VACUUM",
            800,
            &[
                ("heavy_oil_residue", 200),
                ("heavy_gas_oil", 300),
                ("fuel_oil", 300),
            ],
        );
        let mut controller = DistillationController::default();
        let column = Column {
            mode: Mode::Vacuum,
            base_y: 0,
            height: 4,
            width: 2,
            heat: 2.0,
        };
        let mut tanks = Tanks::new(800, [0, 2, 3]);
        tanks.air = 440;
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Paused
        );
        assert_eq!((tanks.air, tanks.feed.amount), (500, 800));
        tanks.air = 439;
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Distilled
        );
        assert_eq!((tanks.air, tanks.feed.amount), (499, 0));
        tanks.air = 7999;
        assert_eq!(
            tanks.run(&mut controller, &recipes, column),
            ColumnTick::Idle
        );
        assert_eq!(tanks.air, 8000);
    }

    fn steel() -> SteelTank {
        SteelTank {
            base_y: 10,
            height: 4,
            width: 2,
            heat: 2.0,
        }
    }

    fn outlet(content: serde_json::Value) -> OutletData {
        serde_json::from_value(json!({
            "id":"petrochem:distillation_output", "dup":0,
            "OutputTanks":[{"TankContent":content, "Level":{"Value":0.1}}]
        }))
        .unwrap()
    }

    #[test]
    fn flash_block_uses_both_tanks_and_cannot_repeat_a_saved_batch() {
        let recipes = recipes(
            "DISTIL_FLASH",
            1200,
            &[("oil", 1000), ("light_naphta", 200), ("lpg", 200)],
        );
        let original = json!({
            "id":"petrochem:distillation_controller", "ScrollValue":0, "x":17,
            "InputTanks":[
                {"TankContent":{"Fluid": product("steam", 1000)}},
                {"TankContent":{"Fluid": product("feed", 1200)}, "Level":{"Value":0.3}}
            ],
            "OutputTanks":[{"TankContent":{}}]
        });
        let mut data: ColumnData = serde_json::from_value(original.clone()).unwrap();
        let mut bottom = outlet(json!({}));
        let mut middle = outlet(json!({}));
        let mut top = outlet(json!({"Fluid":product("lpg",3801)}));
        let mut machine = DistillationController::default();
        let mut run =
            |machine: &mut DistillationController, data: &mut ColumnData, top: &mut OutletData| {
                machine
                    .tick_block(
                        &recipes,
                        data,
                        steel(),
                        &mut [(13, top), (10, &mut bottom), (12, &mut middle)],
                        |_, _| false,
                    )
                    .unwrap()
            };
        assert_eq!(run(&mut machine, &mut data, &mut top), ColumnTick::Blocked);
        assert_eq!(serde_json::to_value(&data).unwrap(), original);
        top = outlet(json!({"Fluid":product("lpg",3800)}));
        assert_eq!(run(&mut machine, &mut data, &mut top), ColumnTick::Waiting);
        // Petrochem saves the tanks but does not save its retry timer.
        let mut machine = DistillationController::default();
        assert_eq!(
            run(&mut machine, &mut data, &mut top),
            ColumnTick::Distilled
        );
        let saved = serde_json::to_value(&data).unwrap();
        let mut expected = original;
        expected["InputTanks"][0]["TankContent"]["Fluid"]["amount"] = json!(500);
        expected["InputTanks"][1]["TankContent"] = json!({});
        assert_eq!(saved, expected);
        let mut restored = serde_json::from_value(saved).unwrap();
        assert_eq!(
            run(
                &mut DistillationController::default(),
                &mut restored,
                &mut top
            ),
            ColumnTick::Idle
        );
        for (actual, id, amount) in [
            (bottom, "oil", 1000),
            (middle, "light_naphta", 200),
            (top, "lpg", 4000),
        ] {
            assert_eq!(
                serde_json::to_value(actual).unwrap(),
                json!({
                    "id":"petrochem:distillation_output", "dup":0,
                    "OutputTanks":[{"TankContent":{"Fluid":product(id,amount)}, "Level":{"Value":0.1}}]
                })
            );
        }
    }

    #[test]
    fn vacuum_block_validates_every_outlet_before_idle_air_intake() {
        let original = json!({
            "id":"petrochem:distillation_controller", "ScrollValue":2,
            "InputTanks":[{"TankContent":{}},{"TankContent":{}}],
            "OutputTanks":[{"TankContent":{}}]
        });
        let mut data: ColumnData = serde_json::from_value(original.clone()).unwrap();
        let mut invalid = outlet(json!({"Fluid":product("oil",4001)}));
        let mut machine = DistillationController::default();
        let recipes = Recipes::default();
        assert!(
            machine
                .tick_block(
                    &recipes,
                    &mut data,
                    steel(),
                    &mut [(10, &mut invalid)],
                    |_, _| false
                )
                .is_err()
        );
        assert_eq!(serde_json::to_value(&data).unwrap(), original);
        assert_eq!(
            machine
                .tick_block(&recipes, &mut data, steel(), &mut [], |_, _| false)
                .unwrap(),
            ColumnTick::Idle
        );
        assert_eq!(
            serde_json::to_value(&data).unwrap()["OutputTanks"][0]["TankContent"]["Fluid"],
            json!(product("air", 60))
        );
    }
}
