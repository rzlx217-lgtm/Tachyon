//! Enchantment Industry 2.4.2 Mechanical Grindstone. The host supplies a
//! plain item stack, the drain tank and shaft observations each server tick,
//! or uses [Drain] to own and persist the entire machine.
use super::Recipes;
use crate::industry::{Mode, Output, ProcessError, Product, Recipe};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod drain;
pub use drain::Drain;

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
#[derive(Debug, Clone, Serialize, Deserialize)]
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

impl Snapshot {
    fn validate(&self) -> Result<(), &'static str> {
        match self {
            Self::Returning { remaining }
                if !(*remaining > 0.0 && *remaining <= RETURN_DURATION) =>
            {
                Err("invalid grindstone return time")
            }
            Self::Grinding {
                duration,
                remaining,
                result,
                ..
            } if !(0.0..=*duration as f32).contains(remaining) || result.amount == 0 => {
                Err("invalid grindstone batch")
            }
            _ => Ok(()),
        }
    }
}

impl Grindstone {
    /// Save together with the host's input and tank from this same tick.
    pub fn save(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&self.snapshot())
    }

    fn snapshot(&self) -> Snapshot {
        if self.returning > 0.0 {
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
        }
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
        state.validate()?;
        Ok(Self::restore(state, recipes, Some(input), item_tag))
    }

    fn restore(
        state: Snapshot,
        recipes: &Recipes,
        input: Option<&Product>,
        item_tag: impl Fn(&str, &str) -> bool,
    ) -> Self {
        match state {
            Snapshot::Idle {} => Self::default(),
            Snapshot::Returning { remaining } => Self {
                batch: None,
                returning: remaining,
            },
            Snapshot::Grinding {
                item,
                ingredient,
                tagged,
                duration,
                result,
                remaining,
            } => {
                if input.is_none_or(|input| input.amount == 0 || input.id != item) {
                    return Self::default();
                }
                let Some(recipe) = recipes.selected_machine(Mode::Grinding, &item, item_tag) else {
                    return Self::default();
                };
                if recipe.input() != (ingredient.as_str(), tagged)
                    || recipe.ticks().unwrap_or(0) != duration
                    || recipe.products()[0] != result
                {
                    return Self::default();
                }
                Self {
                    batch: Some(Batch {
                        recipe: Arc::clone(recipe),
                        item,
                        remaining,
                    }),
                    returning: 0.0,
                }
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
        self.tick_slot(recipes, drive, Some(input), tank, item_tag)
    }

    fn tick_slot(
        &mut self,
        recipes: &Recipes,
        drive: GrindstoneDrive,
        input: Option<&mut Product>,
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
        let Some(input) = input.filter(|input| input.amount > 0) else {
            self.batch = None;
            return GrindTick::Idle;
        };
        let Some(recipe) = recipes.selected_machine(Mode::Grinding, &input.id, &item_tag) else {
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

    fn round_trip(drain: &Drain) -> Drain {
        serde_json::from_slice(&serde_json::to_vec(drain).unwrap()).unwrap()
    }

    #[test]
    fn drain_accepts_one_valid_stack_at_a_time() {
        let (_, mut feed, _) = fixture();
        let mut drain = Drain::default();
        for (id, amount) in [
            ("test:x", 0),
            ("test:x", 65),
            ("bad", 1),
            ("test:../x", 1),
            ("minecraft:air", 1),
        ] {
            assert!(!drain.insert(Product {
                id: id.into(),
                amount
            }));
        }
        assert!(drain.is_empty());
        feed.amount = 64;
        assert!(drain.insert(feed.clone()));
        assert!(!drain.insert(feed.clone()));
        assert_eq!(drain.take(), Some(feed));
        assert!(drain.is_empty());
    }

    #[test]
    fn drain_rebinds_saved_progress_once_and_restarts_on_identical_live_reload() {
        let (mut rig, feed, _) = fixture();
        let mut data: serde_json::Value = serde_json::from_slice(NUGGET).unwrap();
        data["processing_time"] = 6.into();
        data["ingredients"][0] = serde_json::json!({"tag":"test:nuggets"});
        let bytes = serde_json::to_vec(&data).unwrap();
        let mut drain = Drain::default();
        assert!(drain.insert(feed.clone()));
        let tick = |d: &mut Drain, recipes: &Recipes| {
            d.tick(recipes, drive(24.0, -24.0), |tag, id| {
                tag == "test:nuggets" && id == feed.id
            })
        };
        for _ in 0..2 {
            rig.recipes.load(PATH, &bytes, |_| true).unwrap();
            assert_eq!(tick(&mut drain, &rig.recipes), GrindTick::Grinding);
        }
        let mut saved = round_trip(&round_trip(&drain));
        let mut removed = round_trip(&drain);
        for d in [&mut drain, &mut removed] {
            assert_eq!(d.take().as_ref(), Some(&feed));
            assert!(d.insert(feed.clone()));
            assert_eq!(tick(d, &rig.recipes), GrindTick::Grinding);
            assert_eq!(tick(d, &rig.recipes), GrindTick::Converted);
        }
        assert_eq!(tick(&mut saved, &rig.recipes), GrindTick::Converted);
        assert_eq!(saved.input().unwrap().amount, 1);
        assert_eq!(saved.fluid().unwrap().amount, 3);
    }

    #[test]
    fn blocked_drain_retries_atomically_and_empty_return_survives_reload() {
        let (mut rig, mut feed, _) = fixture();
        let mut data: serde_json::Value = serde_json::from_slice(NUGGET).unwrap();
        data["results"][0]["amount"] = 501.into();
        rig.recipes
            .load(PATH, &serde_json::to_vec(&data).unwrap(), |_| true)
            .unwrap();
        let mut drain = Drain::default();
        feed.amount = 3;
        assert!(drain.insert(feed));
        let tick = |d: &mut Drain| d.tick(&rig.recipes, drive(480.0, -480.0), |_, _| false);
        assert_eq!(tick(&mut drain), GrindTick::Converted);
        assert_eq!(tick(&mut drain), GrindTick::Returning);
        assert_eq!(
            tick(&mut drain),
            GrindTick::Blocked(ProcessError::BlockedOutput)
        );
        drain = round_trip(&drain);
        assert_eq!(drain.input().unwrap().amount, 2);
        assert_eq!(drain.fluid().unwrap().amount, 501);
        assert_eq!(drain.drain("test:other", 501), 0);
        let xp = "create_enchantment_industry:experience";
        assert_eq!(drain.drain(xp, 2), 2);
        assert_eq!(tick(&mut drain), GrindTick::Converted);
        drain = round_trip(&drain);
        assert_eq!(drain.take().unwrap().amount, 1);
        assert_eq!(drain.drain(xp, u32::MAX), 1_000);
        assert!(!drain.is_empty());
        drain = round_trip(&drain);
        assert_eq!(
            drain.tick(&rig.recipes, drive(0.0, 0.0), |_, _| false),
            GrindTick::Paused
        );
        assert!(!drain.is_empty());
        assert_eq!(tick(&mut drain), GrindTick::Returning);
        assert!(drain.is_empty());
    }

    #[test]
    fn drain_rejects_incomplete_or_inconsistent_saves_before_ticking() {
        use serde_json::json;
        let (rig, feed, _) = fixture();
        let mut drain = Drain::default();
        assert!(drain.insert(feed));
        assert_eq!(
            drain.tick(&rig.recipes, drive(0.0, 0.0), |_, _| false),
            GrindTick::Paused
        );
        let saved = serde_json::to_value(&drain).unwrap();
        for (path, value) in [
            ("/input", json!(null)),
            ("/input/amount", json!(65)),
            ("/input/id", json!("test:other")),
            ("/fluid", json!({"id":"test:xp","amount":1001})),
            ("/fluid", json!({"id":"test:xp","amount":0})),
            ("/fluid", json!({"id":"bad","amount":1})),
            ("/machine/remaining", json!(1)),
            ("/machine/ingredient", json!("test:other")),
            ("/machine/result/id", json!("bad")),
            ("/machine/result/amount", json!(0)),
            ("/machine", json!({"phase":"returning","remaining":0})),
        ] {
            let mut bad = saved.clone();
            *bad.pointer_mut(path).unwrap() = value;
            assert!(serde_json::from_value::<Drain>(bad).is_err(), "{path}");
        }
        let mut incomplete = saved;
        incomplete.as_object_mut().unwrap().remove("fluid");
        assert!(serde_json::from_value::<Drain>(incomplete).is_err());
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
            let mut drain = Drain::default();
            assert!(drain.insert(Product {
                id: item.into(),
                amount: 1,
            }));
            let shafts = drive(48.0, -96.0);
            assert_eq!(drain.tick(&recipes, shafts, |_, _| false), GrindTick::Idle);
            assert_eq!(drain.input().unwrap().amount, 1);
            drain = round_trip(&drain);
            assert!(
                recipes
                    .load(&path, data.as_bytes(), |id| {
                        matches!(id, "create_enchantment_industry" | "ars_nouveau")
                    })
                    .unwrap()
            );
            assert_eq!(
                drain.tick(&recipes, shafts, |_, _| false),
                GrindTick::Converted
            );
            assert!(drain.input().is_none());
            assert_eq!(
                drain.fluid(),
                Some(&Product {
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
