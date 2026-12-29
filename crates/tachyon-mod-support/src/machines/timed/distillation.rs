//! Diesel Generators 1.3.16. Each horizontal layer has a controller with
//! its own FluidTank. Only the bottom controller runs the processing clock.
use super::{Batch, Heat, MachineClock, MachineTick, Recipes};
use crate::industry::{Mode, Output, ProcessError};
use crate::machines::tank::TankContent;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::Arc;

const TANK_ENTITY: &str = "createdieselgenerators:distillation_tank_block_entity";

#[derive(Deserialize, Serialize)]
pub struct DistillationTankData {
    id: String,
    x: i32,
    y: i32,
    z: i32,
    #[serde(rename = "Size")]
    width: u32,
    #[serde(rename = "Height")]
    height: u32,
    #[serde(rename = "TankContent")]
    tank: TankContent,
    #[serde(rename = "Progress")]
    remaining: i32,
    #[serde(
        default,
        rename = "TanksFull",
        skip_serializing_if = "std::ops::Not::not"
    )]
    full: bool,
    #[serde(skip)]
    clock: MachineClock,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl DistillationTankData {
    /// Supply the controllers one and two blocks above the base, the highest
    /// burner heat and number of sources at that heat, and Create's configured
    /// capacity per block (default 8000 mB). Save all three layers together.
    pub fn tick_block(
        &mut self,
        recipes: &Recipes,
        layers: [&mut Self; 2],
        burners: Option<(Heat, u32)>,
        capacity_per_block: u32,
        tag_matches: impl Fn(&str, &str) -> bool,
    ) -> Result<MachineTick, &'static str> {
        if !(1..=3).contains(&self.width) || capacity_per_block == 0 {
            return Err("invalid distillation tank size");
        }
        let area = self.width * self.width;
        let capacity = capacity_per_block
            .checked_mul(area)
            .filter(|&v| v <= i32::MAX as u32)
            .ok_or("invalid distillation capacity")?;
        for (dy, layer) in [(0, &*self), (1, &*layers[0]), (2, &*layers[1])] {
            if layer.id != TANK_ENTITY
                || layer.extra.contains_key("Controller")
                || layer.height != 1
                || layer.width != self.width
                || layer.x != self.x
                || layer.z != self.z
                || self.y.checked_add(dy) != Some(layer.y)
                || layer.remaining < -1
            {
                return Err("invalid distillation layer controller");
            }
            layer.tank.checked(capacity)?;
        }
        if burners.is_some_and(|(_, count)| !(1..=area).contains(&count)) {
            return Err("invalid distillation burner count");
        }
        let (Some((heat, count)), Some(feed)) = (burners, self.tank.fluid.as_mut()) else {
            return Ok(self.reset());
        };
        // Matching recipes are ordered by required heat, highest first.
        let select = |mode| {
            recipes
                .selected_machine(mode, &feed.id, &tag_matches)
                .filter(|r| feed.amount >= r.input_amount())
        };
        let recipe = match heat {
            Heat::Heated => select(Mode::Heated),
            Heat::Superheated => select(Mode::Superheated).or_else(|| select(Mode::Heated)),
        };
        let Some(recipe) = recipe else {
            return Ok(self.reset());
        };
        let duration = recipe.ticks().expect("distillation requires a duration");
        if duration > i32::MAX as u32 {
            return Err("invalid distillation duration");
        }
        // The JAR stores time left, without a recipe id. Rebind once on load.
        // During live reload a replaced winner starts its own fresh batch.
        if !self
            .clock
            .active
            .as_ref()
            .is_some_and(|old| old.fluid == feed.id && Arc::ptr_eq(&old.recipe, recipe))
        {
            let elapsed = if self.clock.active.is_none() && self.remaining > 0 {
                duration.saturating_sub(self.remaining as u32)
            } else {
                0
            };
            self.clock.active = Some(Batch {
                recipe: Arc::clone(recipe),
                fluid: feed.id.clone(),
                elapsed,
            });
            self.remaining = (duration - elapsed) as i32;
        }
        // Block the countdown immediately if even one batch cannot fit.
        let mut available = count.min(feed.amount / recipe.input_amount());
        for (layer, product) in layers.iter().zip(recipe.products()) {
            let space = match &layer.tank.fluid {
                None => capacity,
                Some(old) if old.id == product.id => capacity - old.amount,
                Some(_) => 0,
            };
            available = available.min(space / product.amount);
        }
        self.full = available == 0;
        if self.full {
            return Ok(MachineTick::Blocked(ProcessError::BlockedOutput));
        }
        let mut outputs = layers.each_ref().map(|layer| Output {
            contents: layer.tank.fluid.clone(),
            capacity,
        });
        let tick = self.clock.tick(
            recipes,
            recipe.mode(),
            feed,
            &mut 0,
            &mut outputs,
            &tag_matches,
        );
        if tick == MachineTick::Distilled {
            // Additional hot burners share the same countdown. Keep each
            // extra batch atomic even when space runs out partway through.
            for _ in 1..available {
                if recipe
                    .process(recipe.mode(), feed, &mut 0, &mut outputs, &tag_matches)
                    .is_err()
                {
                    break;
                }
            }
            for (layer, output) in layers.into_iter().zip(outputs) {
                layer.tank.fluid = output.contents;
            }
            self.remaining = if feed.amount >= recipe.input_amount() {
                duration as i32
            } else {
                -1
            };
            if feed.amount == 0 {
                self.tank.fluid = None;
            }
        } else if let Some((elapsed, duration)) = self.clock.progress() {
            self.remaining = (duration - elapsed) as i32;
        } else {
            self.reset();
        }
        Ok(tick)
    }

    fn reset(&mut self) -> MachineTick {
        self.clock.active = None;
        self.remaining = -1;
        self.full = false;
        MachineTick::Idle
    }
}
