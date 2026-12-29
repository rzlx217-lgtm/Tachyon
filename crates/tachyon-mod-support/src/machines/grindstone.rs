//! Enchantment Industry 2.4.2 Mechanical Grindstone. The host supplies a
//! plain item stack, the drain tank and shaft observations each server tick.
use super::Recipes;
use crate::industry::{Mode, Output, ProcessError, Product, Recipe};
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

impl Grindstone {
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
        self.returning = 20.0;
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
}
