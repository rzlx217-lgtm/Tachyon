//! Enchantment Industry 2.4.2 Mechanical Grindstone. The host supplies a
//! plain item stack, the drain tank and shaft observations each server tick.
use super::Recipes;
use crate::industry::{Mode, Output, ProcessError, Product, Recipe};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy)]
pub struct GrindstoneDrive {
    pub drain_rpm: f32,
    pub wheel_rpm: f32,
    /// A Mechanical Grindstone sits above the drain with its rotation axis
    /// parallel to the drain's horizontal facing.
    pub aligned: bool,
}

impl GrindstoneDrive {
    // GrindstoneDrainBlockEntity.getRelativeSpeed and tick. Either shaft
    // can drive the positive direction, but the slower one limits progress.
    fn step(self) -> Option<f32> {
        let a = self.drain_rpm;
        let b = self.wheel_rpm;
        if !self.aligned
            || !a.is_finite()
            || !b.is_finite()
            || !((a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0))
        {
            return None;
        }
        Some((a.abs().min(b.abs()) / 24.0).clamp(1.0, 128.0))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum GrindTick {
    Idle,
    Paused,
    Grinding,
    Blocked(ProcessError),
    Converted,
    /// Includes the last tick of the return stroke.
    Returning,
}

#[derive(Default, Debug)]
pub struct Grindstone {
    batch: Option<Batch>,
    returning: f32,
}

#[derive(Debug)]
struct Batch {
    recipe: Arc<Recipe>,
    item: String,
    remaining: f32,
}

const RETURN_DURATION: f32 = 20.0;

// A paid return stroke cannot carry an outstanding conversion. Only the host
// owns the feed and tank, so their contents never come from this snapshot.
#[derive(Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
enum Snapshot {
    Idle {},
    Returning {
        remaining: f32,
    },
    Grinding {
        item: String,
        ingredient: String,
        tagged: bool,
        duration: u32,
        result: Product,
        remaining: f32,
    },
}

impl Grindstone {
    /// Save together with the host's input and tank from this same tick.
    pub fn save(&self) -> Result<Vec<u8>, serde_json::Error> {
        let state = if self.returning > 0.0 {
            Snapshot::Returning {
                remaining: self.returning,
            }
        } else if let Some(batch) = &self.batch {
            let (ingredient, tagged) = batch.recipe.input();
            Snapshot::Grinding {
                item: batch.item.clone(),
                ingredient: ingredient.to_owned(),
                tagged,
                duration: batch.recipe.ticks().unwrap_or(0),
                result: batch.recipe.products()[0].clone(),
                remaining: batch.remaining,
            }
        } else {
            Snapshot::Idle {}
        };
        serde_json::to_vec(&state)
    }

    /// Restore progress only for a live matching recipe and the same plain
    /// item. A return stroke continues even when the recipe was disabled or
    /// the feed changed. Loading never takes an item or credits the tank.
    pub fn load(
        bytes: &[u8],
        recipes: &Recipes,
        input: &Product,
        item_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<Self, String> {
        let state: Snapshot = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        match state {
            Snapshot::Idle {} => Ok(Self::default()),
            Snapshot::Returning { remaining } => {
                if !(remaining > 0.0 && remaining <= RETURN_DURATION) {
                    return Err("invalid grindstone return time".into());
                }
                Ok(Self {
                    batch: None,
                    returning: remaining,
                })
            }
            Snapshot::Grinding {
                item,
                ingredient,
                tagged,
                duration,
                result,
                remaining,
            } => {
                if !(0.0..=duration as f32).contains(&remaining) || result.amount == 0 {
                    return Err("invalid grindstone batch".into());
                }
                if input.amount == 0 || input.id != item {
                    return Ok(Self::default());
                }
                let Some(recipe) = recipes.selected_machine(Mode::Grinding, &item, item_tag) else {
                    return Ok(Self::default());
                };
                if recipe.input() != (ingredient.as_str(), tagged)
                    || recipe.ticks().unwrap_or(0) != duration
                    || recipe.products()[0] != result
                {
                    return Ok(Self::default());
                }
                Ok(Self {
                    batch: Some(Batch {
                        recipe: Arc::clone(recipe),
                        item,
                        remaining,
                    }),
                    returning: 0.0,
                })
            }
        }
    }

    /// Input is the host's feed stack. The drain takes only one item per
    /// cycle, matching its single-item ProcessingInventory. A stalled tank
    /// leaves that item in the feed until the entire output fits.
    pub fn tick(
        &mut self,
        recipes: &Recipes,
        drive: GrindstoneDrive,
        input: &mut Product,
        tank: &mut Output,
        item_tag: impl Fn(&str, &str) -> bool,
    ) -> GrindTick {
        let step = drive.step();
        if self.returning > 0.0 {
            let Some(step) = step else {
                return GrindTick::Paused;
            };
            self.returning -= step;
            return GrindTick::Returning;
        }
        let Some(recipe) = recipes
            .selected_machine(Mode::Grinding, &input.id, &item_tag)
            .filter(|_| input.amount > 0)
        else {
            self.batch = None;
            return GrindTick::Idle;
        };
        // A replacement at the same path gets a fresh Arc. A new ingredient
        // matching the same tag must also start with its own full duration.
        if self
            .batch
            .as_ref()
            .is_none_or(|batch| batch.item != input.id || !Arc::ptr_eq(&batch.recipe, recipe))
        {
            self.batch = Some(Batch {
                recipe: Arc::clone(recipe),
                item: input.id.clone(),
                remaining: recipe.ticks().unwrap_or(0) as f32,
            });
        }
        let Some(step) = step else {
            return GrindTick::Paused;
        };
        let batch = self.batch.as_mut().expect("selected grinding recipe");
        // ProcessingInventory starts the clock on insertion. Create's default
        // duration is zero. The 20-unit delay belongs to the return stroke.
        batch.remaining = (batch.remaining - step).max(0.0);
        if batch.remaining >= 5.0 {
            return GrindTick::Grinding;
        }
        if let Err(error) = recipe.process(
            Mode::Grinding,
            input,
            &mut 0,
            std::slice::from_mut(tank),
            item_tag,
        ) {
            return GrindTick::Blocked(error);
        }
        self.batch = None;
        self.returning = RETURN_DURATION;
        GrindTick::Converted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "data/create_enchantment_industry/recipe/grinding/experience_nugget.json";
    const NUGGET: &[u8] = br#"{"type":"create_enchantment_industry:grinding",
        "ingredients":[{"item":"create:experience_nugget"}],
        "results":[{"id":"create_enchantment_industry:experience","amount":3}]}"#;

    fn drive(drain_rpm: f32, wheel_rpm: f32) -> GrindstoneDrive {
        GrindstoneDrive {
            drain_rpm,
            wheel_rpm,
            aligned: true,
        }
    }

    #[derive(Default)]
    struct Rig {
        recipes: Recipes,
        machine: Grindstone,
    }

    impl Rig {
        fn run(
            &mut self,
            drive: GrindstoneDrive,
            feed: &mut Product,
            tank: &mut Output,
        ) -> GrindTick {
            self.machine
                .tick(&self.recipes, drive, feed, tank, |_, _| false)
        }
    }

    fn fixture() -> (Rig, Product, Output) {
        let mut rig = Rig::default();
        assert!(rig.recipes.load(PATH, NUGGET, |_| true).unwrap());
        (
            rig,
            Product {
                id: "create:experience_nugget".into(),
                amount: 2,
            },
            Output {
                contents: None,
                capacity: 1_000,
            },
        )
    }

    #[test]
    fn opposite_aligned_shafts_convert_then_return_at_the_slower_speed() {
        let (mut rig, mut feed, mut tank) = fixture();
        for invalid in [
            drive(48.0, 96.0),
            drive(0.0, -48.0),
            drive(-48.0, 0.0),
            GrindstoneDrive {
                aligned: false,
                ..drive(48.0, -96.0)
            },
        ] {
            assert_eq!(rig.run(invalid, &mut feed, &mut tank), GrindTick::Paused);
        }
        assert_eq!(feed.amount, 2);
        assert!(tank.contents.is_none());
        assert_eq!(
            rig.run(drive(48.0, -96.0), &mut feed, &mut tank),
            GrindTick::Converted
        );
        assert_eq!(feed.amount, 1);
        assert_eq!(
            rig.run(drive(48.0, 96.0), &mut feed, &mut tank),
            GrindTick::Paused
        );
        for _ in 0..10 {
            assert_eq!(
                rig.run(drive(-96.0, 48.0), &mut feed, &mut tank),
                GrindTick::Returning
            );
        }
        assert_eq!(feed.amount, 1);
        assert_eq!(tank.contents.as_ref().unwrap().amount, 3);
        assert_eq!(
            rig.run(drive(-96.0, 48.0), &mut feed, &mut tank),
            GrindTick::Converted
        );
        assert_eq!(feed.amount, 0);
        assert_eq!(tank.contents.unwrap().amount, 6);
    }

    #[test]
    fn full_drain_retries_one_nugget_without_a_partial_transfer() {
        let (mut rig, mut feed, mut tank) = fixture();
        tank.contents = Some(Product {
            id: "create_enchantment_industry:experience".into(),
            amount: 998,
        });
        // Some data packs spell out Create's default duration.
        let mut recipe: serde_json::Value = serde_json::from_slice(NUGGET).unwrap();
        recipe["processing_time"] = 0.into();
        rig.recipes
            .load(PATH, &serde_json::to_vec(&recipe).unwrap(), |_| true)
            .unwrap();
        let shafts = drive(-12.0, 24.0);
        for _ in 0..2 {
            assert_eq!(
                rig.run(shafts, &mut feed, &mut tank),
                GrindTick::Blocked(ProcessError::BlockedOutput)
            );
        }
        assert_eq!(feed.amount, 2);
        assert_eq!(tank.contents.as_ref().unwrap().amount, 998);
        tank.contents.as_mut().unwrap().amount -= 1;
        assert_eq!(rig.run(shafts, &mut feed, &mut tank), GrindTick::Converted);
        assert_eq!(feed.amount, 1);
        assert_eq!(tank.contents.unwrap().amount, 1_000);
    }

    #[test]
    fn recipe_reload_resets_work_and_applies_only_below_five_remaining() {
        let (mut rig, mut feed, mut tank) = fixture();
        let shafts = drive(12.0, -24.0);
        let mut recipe: serde_json::Value = serde_json::from_slice(NUGGET).unwrap();
        recipe["processing_time"] = 6.into();
        for amount in [3, 7] {
            recipe["results"][0]["amount"] = amount.into();
            rig.recipes
                .load(PATH, &serde_json::to_vec(&recipe).unwrap(), |_| true)
                .unwrap();
            assert_eq!(rig.run(shafts, &mut feed, &mut tank), GrindTick::Grinding);
            assert_eq!(feed.amount, 2);
            assert!(tank.contents.is_none());
        }
        assert_eq!(rig.run(shafts, &mut feed, &mut tank), GrindTick::Converted);
        assert_eq!(tank.contents.unwrap().amount, 7);
    }

    #[test]
    fn ars_nouveau_gems_only_grind_when_the_mod_is_enabled() {
        for (file, item, amount) in [
            ("experience_gem", "ars_nouveau:experience_gem", 3),
            (
                "greater_experience_gem",
                "ars_nouveau:greater_experience_gem",
                12,
            ),
        ] {
            let path =
                format!("data/create_enchantment_industry/recipe/grinding/ars_nouveau/{file}.json");
            let data = format!(
                r#"{{"type":"create_enchantment_industry:grinding",
                    "neoforge:conditions":[{{"type":"neoforge:mod_loaded","modid":"ars_nouveau"}}],
                    "ingredients":[{{"item":"{item}"}}],
                    "results":[{{"id":"create_enchantment_industry:experience","amount":{amount}}}]}}"#
            );
            let mut recipes = Recipes::default();
            assert!(
                !recipes
                    .load(&path, data.as_bytes(), |id| id
                        == "create_enchantment_industry")
                    .unwrap()
            );
            let mut machine = Grindstone::default();
            let mut feed = Product {
                id: item.into(),
                amount: 1,
            };
            let mut tank = Output {
                contents: None,
                capacity: 64,
            };
            let shafts = drive(48.0, -96.0);
            assert_eq!(
                machine.tick(&recipes, shafts, &mut feed, &mut tank, |_, _| false),
                GrindTick::Idle
            );
            assert_eq!(feed.amount, 1);
            assert!(
                recipes
                    .load(&path, data.as_bytes(), |id| {
                        matches!(id, "create_enchantment_industry" | "ars_nouveau")
                    })
                    .unwrap()
            );
            assert_eq!(
                machine.tick(&recipes, shafts, &mut feed, &mut tank, |_, _| false),
                GrindTick::Converted
            );
            assert_eq!(feed.amount, 0);
            assert_eq!(
                tank.contents,
                Some(Product {
                    id: "create_enchantment_industry:experience".into(),
                    amount,
                })
            );
        }
    }

    #[test]
    fn reloading_a_paid_stroke_only_finishes_the_remaining_delay() {
        let (mut rig, mut feed, mut tank) = fixture();
        let shafts = drive(48.0, -96.0);
        assert_eq!(rig.run(shafts, &mut feed, &mut tank), GrindTick::Converted);
        assert_eq!(rig.run(shafts, &mut feed, &mut tank), GrindTick::Returning);
        let saved = rig.machine.save().unwrap();
        rig.machine = Grindstone::load(&saved, &Recipes::default(), &feed, |_, _| false).unwrap();
        for _ in 0..9 {
            assert_eq!(rig.run(shafts, &mut feed, &mut tank), GrindTick::Returning);
        }
        assert_eq!(feed.amount, 1);
        assert_eq!(tank.contents.as_ref().unwrap().amount, 3);
        assert_eq!(rig.run(shafts, &mut feed, &mut tank), GrindTick::Converted);
        assert_eq!(feed.amount, 0);
        assert_eq!(tank.contents.unwrap().amount, 6);
    }

    #[test]
    fn restoring_progress_requires_the_same_item_and_live_recipe() {
        let (mut rig, mut feed, mut tank) = fixture();
        let shafts = drive(24.0, -24.0);
        let mut data: serde_json::Value = serde_json::from_slice(NUGGET).unwrap();
        data["ingredients"][0] = serde_json::json!({"tag":"test:nuggets"});
        data["processing_time"] = 6.into();
        rig.recipes
            .load(PATH, &serde_json::to_vec(&data).unwrap(), |_| true)
            .unwrap();
        let matches = |tag: &str, _: &str| tag == "test:nuggets";
        assert_eq!(
            rig.machine
                .tick(&rig.recipes, shafts, &mut feed, &mut tank, matches),
            GrindTick::Grinding
        );
        let saved = rig.machine.save().unwrap();
        let mut other = Product {
            id: "test:other_nugget".into(),
            amount: 1,
        };
        let mut replaced = Grindstone::load(&saved, &rig.recipes, &other, matches).unwrap();
        assert_eq!(
            replaced.tick(&rig.recipes, shafts, &mut other, &mut tank, matches),
            GrindTick::Grinding
        );
        assert!(tank.contents.is_none());
        let mut restored = Grindstone::load(&saved, &rig.recipes, &feed, matches).unwrap();
        assert_eq!(
            restored.tick(&rig.recipes, shafts, &mut feed, &mut tank, matches),
            GrindTick::Converted
        );
        assert_eq!(tank.contents.as_ref().unwrap().amount, 3);
        data["results"][0]["amount"] = 9.into();
        rig.recipes
            .load(PATH, &serde_json::to_vec(&data).unwrap(), |_| true)
            .unwrap();
        let mut changed = Grindstone::load(&saved, &rig.recipes, &feed, matches).unwrap();
        assert_eq!(
            changed.tick(&rig.recipes, shafts, &mut feed, &mut tank, matches),
            GrindTick::Grinding
        );
        assert_eq!(feed.amount, 1);
        assert_eq!(tank.contents.unwrap().amount, 3);
    }

    #[test]
    fn rejects_invalid_time_and_mixed_phases() {
        let (mut rig, mut feed, mut tank) = fixture();
        assert_eq!(
            rig.run(drive(0.0, 0.0), &mut feed, &mut tank),
            GrindTick::Paused
        );
        let mut snapshot: serde_json::Value =
            serde_json::from_slice(&rig.machine.save().unwrap()).unwrap();
        snapshot["remaining"] = 1.into(); // the active recipe has zero duration
        for bad in [
            snapshot,
            serde_json::json!({"phase":"returning", "remaining":21}),
            serde_json::json!({"phase":"returning", "remaining":1, "item":"create:experience_nugget"}),
        ] {
            assert!(
                Grindstone::load(
                    &serde_json::to_vec(&bad).unwrap(),
                    &rig.recipes,
                    &feed,
                    |_, _| false
                )
                .is_err()
            );
        }
    }
}
