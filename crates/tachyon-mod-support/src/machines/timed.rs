//! One clock per server machine. Only tick it while the machine is running.
//! A paid burn continues with an empty supply tank. Distillation only pays on
//! successful completion, so a blocked output can be retried without loss.
use super::Recipes;
use crate::industry::{Mode, Output, ProcessError, Product, Recipe};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod distillation;
pub use distillation::DistillationTankData;

#[derive(Debug, PartialEq, Eq)]
pub enum MachineTick {
    Idle,
    Distilling {
        elapsed: u32,
        duration: u32,
    },
    Distilled,
    /// This tick supplies power, including the last tick with zero remaining.
    Burning {
        remaining: u32,
        duration: u32,
    },
    Blocked(ProcessError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heat {
    Heated,
    Superheated,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedBatch<R, F> {
    recipe: R,
    fluid: F,
    elapsed: u32,
}

#[derive(Debug)]
struct Batch {
    // A fresh recipe is allocated on reload even for a replacement at the
    // same path. Holding this Arc prevents its identity being reused.
    recipe: Arc<Recipe>,
    fluid: String,
    elapsed: u32,
}

#[derive(Debug, Default)]
pub struct MachineClock {
    active: Option<Batch>,
}

impl MachineClock {
    /// Elapsed and total ticks, including a full batch waiting for tank space.
    pub fn progress(&self) -> Option<(u32, u32)> {
        let batch = self.active.as_ref()?;
        Some((batch.elapsed, batch.recipe.ticks()?))
    }

    /// Save only progress. The host saves the tanks alongside the clock. No
    /// recipe loaded from the save can ever be used for processing.
    pub fn save(&self) -> Result<Vec<u8>, serde_json::Error> {
        let state = self.active.as_ref().map(|batch| SavedBatch {
            recipe: &*batch.recipe,
            fluid: batch.fluid.as_str(),
            elapsed: batch.elapsed,
        });
        serde_json::to_vec(&state)
    }

    /// Rebind progress after chunk load only if the current winner agrees
    /// with every operation parameter. A disabled or changed recipe is idle.
    pub fn load(
        bytes: &[u8],
        recipes: &Recipes,
        mode: Mode,
        tag_matches: impl Fn(&str, &str) -> bool,
    ) -> Result<Self, String> {
        let state: Option<SavedBatch<serde_json::Value, String>> =
            serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let Some(saved) = state else {
            return Ok(Self::default());
        };
        let Some(recipe) = recipes.selected_machine(mode, &saved.fluid, tag_matches) else {
            return Ok(Self::default());
        };
        if saved.recipe != serde_json::to_value(&**recipe).map_err(|e| e.to_string())? {
            return Ok(Self::default());
        }
        let Some(duration) = recipe.ticks() else {
            return Ok(Self::default());
        };
        let max = match mode {
            Mode::Heated | Mode::Superheated => duration,
            Mode::DieselFuel | Mode::GasolineFuel | Mode::TurbineFuel => duration - 1,
            _ => return Ok(Self::default()),
        };
        if !(1..=max).contains(&saved.elapsed) {
            return Err("invalid saved machine progress".into());
        }
        Ok(Self {
            active: Some(Batch {
                recipe: Arc::clone(recipe),
                fluid: saved.fluid,
                elapsed: saved.elapsed,
            }),
        })
    }

    /// Supply the live block id and the heat observed under a Diesel
    /// Generators tank. Petrochem's small and medium engines have separate
    /// block ticks because their meters need the live kinetic load.
    pub fn tick_block(
        &mut self,
        recipes: &Recipes,
        block: &str,
        heat: Option<Heat>,
        input: &mut Product,
        outputs: &mut [Output],
        fluid_tag: impl Fn(&str, &str) -> bool,
    ) -> MachineTick {
        let Some(mode) = Self::block_mode(block, heat) else {
            self.active = None;
            return MachineTick::Idle;
        };
        self.tick(recipes, mode, input, &mut 0, outputs, fluid_tag)
    }

    pub fn block_mode(block: &str, heat: Option<Heat>) -> Option<Mode> {
        Some(match block {
            "createdieselgenerators:distillation_tank" => match heat? {
                Heat::Heated => Mode::Heated,
                Heat::Superheated => Mode::Superheated,
            },
            "petrochem:turbine" => Mode::TurbineFuel,
            _ => return None,
        })
    }

    /// Pass an empty product (amount zero) when the input tank runs dry.
    /// A mode or winner change discards prior progress, including old burn time.
    pub fn tick(
        &mut self,
        recipes: &Recipes,
        mode: Mode,
        input: &mut Product,
        energy: &mut u32,
        outputs: &mut [Output],
        tag_matches: impl Fn(&str, &str) -> bool,
    ) -> MachineTick {
        let burning = match mode {
            Mode::Heated | Mode::Superheated => false,
            Mode::DieselFuel | Mode::GasolineFuel | Mode::TurbineFuel => true,
            _ => {
                self.active = None;
                return MachineTick::Idle;
            }
        };
        // An already ignited batch belongs to its original fuel. A refill
        // must neither shorten it nor start a second burn in the same tick.
        if burning
            && let Some(batch) = self.active.as_mut()
            && recipes
                .selected_machine(mode, &batch.fluid, &tag_matches)
                .is_some_and(|winner| Arc::ptr_eq(winner, &batch.recipe))
        {
            let duration = batch.recipe.ticks().expect("fuel requires a duration");
            batch.elapsed += 1;
            let remaining = duration - batch.elapsed;
            if remaining == 0 {
                self.active = None;
            }
            return MachineTick::Burning {
                remaining,
                duration,
            };
        }
        let Some(recipe) = recipes.selected_machine(mode, &input.id, &tag_matches) else {
            self.active = None;
            return MachineTick::Idle;
        };
        let duration = recipe
            .ticks()
            .expect("timed recipes require a positive duration");
        if burning {
            self.active = None;
            if let Err(error) = recipe.process(mode, input, energy, outputs, tag_matches) {
                return MachineTick::Blocked(error);
            }
            let remaining = duration - 1;
            if remaining != 0 {
                self.active = Some(Batch {
                    recipe: Arc::clone(recipe),
                    fluid: input.id.clone(),
                    elapsed: 1,
                });
            }
            return MachineTick::Burning {
                remaining,
                duration,
            };
        }
        if input.amount < recipe.input_amount() {
            self.active = None;
            return MachineTick::Blocked(ProcessError::InsufficientInput);
        }
        if self
            .active
            .as_ref()
            .is_some_and(|batch| batch.fluid != input.id || !Arc::ptr_eq(&batch.recipe, recipe))
        {
            self.active = None;
        }
        let batch = self.active.get_or_insert_with(|| Batch {
            recipe: Arc::clone(recipe),
            fluid: input.id.clone(),
            elapsed: 0,
        });
        batch.elapsed = batch.elapsed.saturating_add(1).min(duration);
        if batch.elapsed < duration {
            return MachineTick::Distilling {
                elapsed: batch.elapsed,
                duration,
            };
        }
        match recipe.process(mode, input, energy, outputs, tag_matches) {
            Ok(()) => {
                self.active = None;
                MachineTick::Distilled
            }
            Err(error) => MachineTick::Blocked(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn product(id: &str, amount: u32) -> Product {
        Product {
            id: id.into(),
            amount,
        }
    }

    fn oil(tag: &str, id: &str) -> bool {
        tag == "c:oil" && matches!(id, "test:oil" | "test:other_oil")
    }

    fn tower(heated_duration: u32, output: u32) -> Recipes {
        let files = [("heated", heated_duration, output), ("superheated", 40, 75)].map(
            |(heat, ticks, amount)| {
                let bytes = serde_json::to_vec(&json!({
                    "type":"createdieselgenerators:distillation", "heat_requirement":heat,
                    "processing_time":ticks,
                    "ingredients":[{"type":"fluid_tag","fluid_tag":"c:oil","amount":100}],
                    "results":[{"id":"test:diesel","amount":amount},
                               {"id":"test:gasoline","amount":amount}]
                }))
                .unwrap();
                (
                    format!("recipe/createdieselgenerators:distillation/{heat}"),
                    vec![bytes],
                )
            },
        );
        let (recipes, errors) = Recipes::from_resolved_files(&files, |_| true);
        assert!(errors.is_empty());
        recipes
    }

    fn tanks() -> [Output; 2] {
        std::array::from_fn(|_| Output {
            contents: None,
            capacity: 100,
        })
    }

    #[test]
    fn distillation_waits_for_both_tanks_and_retries_without_debiting_twice() {
        let recipes = tower(60, 50);
        let mut clock = MachineClock::default();
        let mut input = product("test:oil", 200);
        let mut energy = 12;
        let mut out = tanks();
        out[1].contents = Some(product("test:gasoline", 51));
        let before = out.clone();
        for elapsed in 1..60 {
            assert_eq!(
                clock.tick(
                    &recipes,
                    Mode::Heated,
                    &mut input,
                    &mut energy,
                    &mut out,
                    oil
                ),
                MachineTick::Distilling {
                    elapsed,
                    duration: 60
                }
            );
        }
        for _ in 0..2 {
            assert_eq!(
                clock.tick(
                    &recipes,
                    Mode::Heated,
                    &mut input,
                    &mut energy,
                    &mut out,
                    oil
                ),
                MachineTick::Blocked(ProcessError::BlockedOutput)
            );
            assert_eq!(clock.progress(), Some((60, 60)));
            assert_eq!(out, before);
            assert_eq!((input.amount, energy), (200, 12));
        }
        out[1].contents = Some(product("test:gasoline", 50));
        assert_eq!(
            clock.tick(
                &recipes,
                Mode::Heated,
                &mut input,
                &mut energy,
                &mut out,
                oil
            ),
            MachineTick::Distilled
        );
        assert_eq!((input.amount, energy, clock.progress()), (100, 12, None));
        assert_eq!(out[0].contents, Some(product("test:diesel", 50)));
        assert_eq!(out[1].contents, Some(product("test:gasoline", 100)));
        assert_eq!(
            clock.tick(
                &recipes,
                Mode::Heated,
                &mut input,
                &mut energy,
                &mut out,
                oil
            ),
            MachineTick::Distilling {
                elapsed: 1,
                duration: 60
            }
        );
        assert_eq!(input.amount, 100);
    }

    #[test]
    fn changing_heat_fluid_or_reloading_the_same_path_starts_a_fresh_batch() {
        let mut recipes = tower(2, 30);
        let mut clock = MachineClock::default();
        let mut input = product("test:oil", 200);
        let mut out = tanks();
        let first = MachineTick::Distilling {
            elapsed: 1,
            duration: 2,
        };
        assert_eq!(
            clock.tick(&recipes, Mode::Heated, &mut input, &mut 0, &mut out, oil),
            first
        );
        recipes = tower(2, 40);
        assert_eq!(
            clock.tick(&recipes, Mode::Heated, &mut input, &mut 0, &mut out, oil),
            first
        );
        input.id = "test:other_oil".into();
        assert_eq!(
            clock.tick(&recipes, Mode::Heated, &mut input, &mut 0, &mut out, oil),
            first
        );
        for elapsed in 1..40 {
            assert_eq!(
                clock.tick(
                    &recipes,
                    Mode::Superheated,
                    &mut input,
                    &mut 0,
                    &mut out,
                    oil
                ),
                MachineTick::Distilling {
                    elapsed,
                    duration: 40
                }
            );
        }
        assert_eq!(input.amount, 200);
        assert_eq!(out, tanks());
        assert_eq!(
            clock.tick(
                &recipes,
                Mode::Superheated,
                &mut input,
                &mut 0,
                &mut out,
                oil
            ),
            MachineTick::Distilled
        );
        assert_eq!(out[0].contents, Some(product("test:diesel", 75)));
        assert_eq!(out[1].contents, Some(product("test:gasoline", 75)));
        assert_eq!(input.amount, 100);
        assert_eq!(
            clock.tick(&recipes, Mode::Heated, &mut input, &mut 0, &mut out, oil),
            first
        );
        let empty = Recipes::default();
        assert_eq!(
            clock.tick(&empty, Mode::Heated, &mut input, &mut 0, &mut out, oil),
            MachineTick::Idle
        );
        assert_eq!(clock.progress(), None);
    }

    fn fuel(kind: &str, ticks: u32) -> Recipes {
        let bytes = serde_json::to_vec(&json!({
            "type":format!("petrochem:{kind}"),"processing_time":ticks,
            "ingredients":[{"type":"neoforge:single","fluid":"test:fuel","amount":1}],
            "results":[]
        }))
        .unwrap();
        let mut recipes = Recipes::default();
        assert!(
            recipes
                .load(
                    &format!("data/petrochem/recipe/{kind}/fuel.json"),
                    &bytes,
                    |_| true
                )
                .unwrap()
        );
        recipes
    }

    #[test]
    fn fuel_pays_on_ignition_and_yields_exactly_the_declared_number_of_ticks() {
        for (kind, mode, duration) in [
            ("diesel_engine_fuel", Mode::DieselFuel, 5),
            ("gasoline_engine_fuel", Mode::GasolineFuel, 12),
            ("turbine_fuel", Mode::TurbineFuel, 1),
        ] {
            let recipes = fuel(kind, duration);
            let mut clock = MachineClock::default();
            let mut input = product("test:fuel", 1);
            let mut energy = 7;
            for remaining in (0..duration).rev() {
                assert_eq!(
                    clock.tick(&recipes, mode, &mut input, &mut energy, &mut [], oil),
                    MachineTick::Burning {
                        remaining,
                        duration
                    }
                );
                assert_eq!((input.amount, energy), (0, 7));
            }
            assert_eq!(clock.progress(), None);
            assert_eq!(
                clock.tick(&recipes, mode, &mut input, &mut energy, &mut [], oil),
                MachineTick::Blocked(ProcessError::InsufficientInput)
            );
            input.amount = 1;
            assert_eq!(
                clock.tick(&recipes, mode, &mut input, &mut energy, &mut [], oil),
                MachineTick::Burning {
                    remaining: duration - 1,
                    duration
                }
            );
            assert_eq!(input.amount, 0);
        }
    }

    #[test]
    fn metered_engines_do_not_also_pay_an_ignition_debit() {
        for (block, kind) in [
            ("petrochem:small_engine", "gasoline_engine_fuel"),
            ("petrochem:medium_engine", "diesel_engine_fuel"),
        ] {
            let recipes = fuel(kind, 12);
            let mut input = product("test:fuel", 1);
            assert_eq!(
                MachineClock::default().tick_block(&recipes, block, None, &mut input, &mut [], oil),
                MachineTick::Idle
            );
            assert_eq!(input.amount, 1);
        }
    }

    #[test]
    fn reloading_fuel_cancels_old_burn_time_even_when_the_tank_is_empty() {
        let mut clock = MachineClock::default();
        let mut input = product("test:fuel", 1);
        let mut recipes = fuel("turbine_fuel", 10);
        let mode = Mode::TurbineFuel;
        assert_eq!(
            clock.tick(&recipes, mode, &mut input, &mut 0, &mut [], oil),
            MachineTick::Burning {
                remaining: 9,
                duration: 10
            }
        );
        recipes = fuel("turbine_fuel", 1);
        assert_eq!(
            clock.tick(&recipes, mode, &mut input, &mut 0, &mut [], oil),
            MachineTick::Blocked(ProcessError::InsufficientInput)
        );
        assert_eq!(clock.progress(), None);
        input.amount = 1;
        assert_eq!(
            clock.tick(&recipes, mode, &mut input, &mut 0, &mut [], oil),
            MachineTick::Burning {
                remaining: 0,
                duration: 1
            }
        );
        assert_eq!(input.amount, 0);
    }

    #[test]
    fn reload_binds_paid_fuel_to_the_original_engine_and_recipe() {
        let recipes = fuel("turbine_fuel", 3);
        let mut clock = MachineClock::default();
        let mut input = product("test:fuel", 1);
        for block in [
            "petrochem:small_engine",
            "petrochem:medium_engine",
            "other:medium_engine",
        ] {
            assert_eq!(
                clock.tick_block(&recipes, block, None, &mut input, &mut [], oil),
                MachineTick::Idle
            );
        }
        assert_eq!(input.amount, 1);
        let block = "petrochem:turbine";
        assert_eq!(
            clock.tick_block(&recipes, block, None, &mut input, &mut [], oil),
            MachineTick::Burning {
                remaining: 2,
                duration: 3
            }
        );
        assert_eq!(input.amount, 0);
        let saved = clock.save().unwrap();
        let mode = MachineClock::block_mode(block, None).unwrap();
        let changed = fuel("turbine_fuel", 7);
        assert!(
            MachineClock::load(&saved, &changed, mode, oil)
                .unwrap()
                .progress()
                .is_none()
        );
        let mut bad: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        bad["elapsed"] = json!(3);
        assert!(
            MachineClock::load(&serde_json::to_vec(&bad).unwrap(), &recipes, mode, oil).is_err()
        );
        let same = fuel("turbine_fuel", 3);
        let mut resumed = MachineClock::load(&saved, &same, mode, oil).unwrap();
        input.amount = 1;
        for remaining in [1, 0] {
            assert_eq!(
                resumed.tick_block(&same, block, None, &mut input, &mut [], oil),
                MachineTick::Burning {
                    remaining,
                    duration: 3
                }
            );
            assert_eq!(input.amount, 1);
        }
        assert!(resumed.progress().is_none());
    }

    #[test]
    fn missing_heat_discards_progress_and_a_full_saved_column_can_finish_once() {
        let recipes = tower(2, 50);
        let mut clock = MachineClock::default();
        let mut input = product("test:oil", 100);
        let mut out = tanks();
        let block = "createdieselgenerators:distillation_tank";
        let heat = Some(Heat::Heated);
        out[1].capacity = 49;
        for h in [heat, None, heat, heat] {
            clock.tick_block(&recipes, block, h, &mut input, &mut out, oil);
            if h.is_none() {
                assert_eq!(clock.progress(), None);
            }
        }
        assert_eq!(clock.progress(), Some((2, 2)));
        assert_eq!(input.amount, 100);
        let saved = clock.save().unwrap();
        let mut resumed = MachineClock::load(&saved, &recipes, Mode::Heated, oil).unwrap();
        out[1].capacity = 50;
        assert_eq!(
            resumed.tick_block(&recipes, block, heat, &mut input, &mut out, oil),
            MachineTick::Distilled
        );
        assert_eq!(input.amount, 0);
        assert_eq!(out[1].contents, Some(product("test:gasoline", 50)));
        assert_eq!(resumed.progress(), None);
    }

    fn layer(y: i32, fluid: Option<Product>) -> DistillationTankData {
        let tank = fluid.map_or_else(|| json!({}), |f| json!({"Fluid":f}));
        serde_json::from_value(json!({
            "id":"createdieselgenerators:distillation_tank_block_entity", "x":3, "y":y, "z":-7,
            "Size":2, "Height":1, "TankContent":tank, "Progress":-1, "Window":true
        }))
        .unwrap()
    }

    #[test]
    fn saved_tower_pauses_before_countdown_then_only_pays_for_complete_batches() {
        let recipes = tower(3, 50);
        let mut base = layer(7, Some(product("test:oil", 200)));
        let mut diesel = layer(8, None);
        let mut gas = layer(9, Some(product("test:gasoline", 31951)));
        let mut tick = |base: &mut DistillationTankData, gas: &mut DistillationTankData| {
            base.tick_block(
                &recipes,
                [&mut diesel, gas],
                Some((Heat::Heated, 2)),
                8000,
                oil,
            )
            .unwrap()
        };
        assert_eq!(
            tick(&mut base, &mut gas),
            MachineTick::Blocked(ProcessError::BlockedOutput)
        );
        let saved = serde_json::to_value(&base).unwrap();
        assert_eq!(saved["Progress"], 3);
        assert_eq!(saved["TanksFull"], true);
        assert_eq!(saved["TankContent"]["Fluid"]["amount"], 200);
        gas = layer(9, Some(product("test:gasoline", 31950)));
        assert_eq!(
            tick(&mut base, &mut gas),
            MachineTick::Distilling {
                elapsed: 1,
                duration: 3
            }
        );
        let saved = serde_json::to_value(base).unwrap();
        assert_eq!(saved["Progress"], 2);
        assert!(saved.get("TanksFull").is_none());
        let mut restored = serde_json::from_value(saved).unwrap();
        assert_eq!(
            tick(&mut restored, &mut gas),
            MachineTick::Distilling {
                elapsed: 2,
                duration: 3
            }
        );
        assert_eq!(tick(&mut restored, &mut gas), MachineTick::Distilled);
        assert_eq!(
            tick(&mut restored, &mut gas),
            MachineTick::Blocked(ProcessError::BlockedOutput)
        );
        let saved = serde_json::to_value(restored).unwrap();
        assert_eq!(saved["TankContent"]["Fluid"]["amount"], 100);
        assert_eq!(saved["Window"], true);
        assert_eq!(
            serde_json::to_value(diesel).unwrap()["TankContent"]["Fluid"],
            json!(product("test:diesel", 50))
        );
        assert_eq!(
            serde_json::to_value(gas).unwrap()["TankContent"]["Fluid"],
            json!(product("test:gasoline", 32000))
        );
    }

    #[test]
    fn two_superheated_burners_share_a_cycle_and_cannot_use_an_unaligned_layer() {
        let recipes = tower(60, 50);
        let mut base = layer(-5, Some(product("test:oil", 200)));
        let mut diesel = layer(-4, None);
        let mut gas = layer(-3, None);
        let mut tick = |a: &mut DistillationTankData, b: &mut DistillationTankData| {
            base.tick_block(&recipes, [a, b], Some((Heat::Superheated, 2)), 8000, oil)
        };
        assert!(tick(&mut gas, &mut diesel).is_err());
        for elapsed in 1..40 {
            assert_eq!(
                tick(&mut diesel, &mut gas).unwrap(),
                MachineTick::Distilling {
                    elapsed,
                    duration: 40
                }
            );
        }
        assert_eq!(tick(&mut diesel, &mut gas).unwrap(), MachineTick::Distilled);
        assert_eq!(tick(&mut diesel, &mut gas).unwrap(), MachineTick::Idle);
        let saved = serde_json::to_value(base).unwrap();
        assert_eq!(saved["Progress"], -1);
        assert_eq!(saved["TankContent"], json!({}));
        assert_eq!(
            serde_json::to_value(diesel).unwrap()["TankContent"]["Fluid"],
            json!(product("test:diesel", 150))
        );
        assert_eq!(
            serde_json::to_value(gas).unwrap()["TankContent"]["Fluid"],
            json!(product("test:gasoline", 150))
        );
    }
}
