//! Serde views of Petrochem block entities with Create SmartFluidTankBehaviour
//! segments. Level is client interpolation data, not the authoritative amount.
use super::{Column, ColumnTanks, ColumnTick, DistillationController, Outlet, Recipes};
use crate::industry::{Mode, Output, Product, valid_id};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const STEAM: &str = "petrochem:steam";
const AIR: &str = "petrochem:air";
const CAPACITY: u32 = 4000;

/// Geometry and heat from the connected steel tank's controller.
#[derive(Clone, Copy)]
pub struct SteelTank {
    pub base_y: i32,
    pub height: u16,
    pub width: u8,
    pub heat: f32,
}

#[derive(Deserialize, Serialize)]
pub struct ColumnData {
    id: String,
    #[serde(rename = "ScrollValue")]
    mode: u8,
    #[serde(rename = "InputTanks")]
    inputs: [Segment; 2],
    #[serde(rename = "OutputTanks")]
    air: [Segment; 1],
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Deserialize, Serialize)]
pub struct OutletData {
    id: String,
    #[serde(rename = "OutputTanks")]
    outputs: [Segment; 1],
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Deserialize, Serialize)]
struct Segment {
    #[serde(rename = "TankContent")]
    content: TankContent,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Deserialize, Serialize)]
struct TankContent {
    #[serde(rename = "Fluid", skip_serializing_if = "Option::is_none")]
    fluid: Option<Product>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Segment {
    fn checked(&self, capacity: u32) -> Result<Option<&Product>, &'static str> {
        let fluid = self.content.fluid.as_ref();
        if fluid.is_some_and(|p| !valid_id(&p.id) || !(1..=capacity).contains(&p.amount)) {
            return Err("invalid distillation tank contents");
        }
        Ok(fluid)
    }
}

impl DistillationController {
    /// Pass each connected output with its steel tank's Y, once per server
    /// tick. As in Petrochem, the timer lives only while this controller is
    /// loaded. The block entities own all fluid, including unconsumed steam.
    pub fn tick_block(
        &mut self,
        recipes: &Recipes,
        data: &mut ColumnData,
        steel: SteelTank,
        outlets: &mut [(i32, &mut OutletData)],
        tag_matches: impl Fn(&str, &str) -> bool,
    ) -> Result<ColumnTick, &'static str> {
        if data.id != "petrochem:distillation_controller" {
            return Err("expected distillation controller");
        }
        let mode = match data.mode {
            0 => Mode::Flash,
            1 => Mode::Atmospheric,
            2 => Mode::Vacuum,
            _ => return Err("invalid distillation mode"),
        };
        let column = Column {
            mode,
            base_y: steel.base_y,
            height: steel.height,
            width: steel.width,
            heat: steel.heat,
        };
        // Find the tanks by contents. Never offer the same tank as both a
        // recipe ingredient and the flash steam supply, even for broad tags.
        let mut feed_slot = None;
        let mut steam_slot = None;
        for (i, input) in data.inputs.iter().enumerate() {
            let Some(fluid) = input.checked(CAPACITY)? else {
                continue;
            };
            if fluid.id == STEAM && mode == Mode::Flash {
                steam_slot.get_or_insert(i);
            } else if feed_slot.is_none()
                && recipes
                    .selected_machine(mode, &fluid.id, &tag_matches)
                    .is_some_and(|r| r.input_amount() <= fluid.amount)
            {
                feed_slot = Some(i);
            }
        }
        let mut air_mb = match data.air[0].checked(8000)? {
            Some(p) if p.id == AIR => p.amount,
            Some(_) => return Err("unexpected fluid in air tank"),
            None => 0,
        };
        let mut outputs = Vec::with_capacity(outlets.len());
        for (_, outlet) in outlets.iter() {
            if outlet.id != "petrochem:distillation_output" {
                return Err("expected distillation output");
            }
            outputs.push(Output {
                contents: outlet.outputs[0].checked(CAPACITY)?.cloned(),
                capacity: CAPACITY,
            });
        }
        let mut routed: Vec<_> = outlets
            .iter()
            .zip(&mut outputs)
            .map(|(&(tank_y, _), tank)| Outlet { tank_y, tank })
            .collect();
        // Idle vacuum columns still take in air. Use an empty feed so that
        // the regular controller handles that case and clears obsolete work.
        let mut feed = feed_slot
            .and_then(|i| data.inputs[i].content.fluid.clone())
            .unwrap_or(Product {
                id: String::new(),
                amount: 0,
            });
        let mut steam_mb = steam_slot
            .and_then(|i| data.inputs[i].content.fluid.as_ref())
            .map_or(0, |p| p.amount);
        let tick = self.tick(
            recipes,
            column,
            ColumnTanks {
                feed: &mut feed,
                steam_mb: &mut steam_mb,
                air_mb: &mut air_mb,
                outlets: &mut routed,
            },
            tag_matches,
        );
        if mode == Mode::Vacuum && air_mb > 0 {
            data.air[0].content.fluid = Some(Product {
                id: AIR.to_owned(),
                amount: air_mb,
            });
        }
        if tick == ColumnTick::Distilled {
            if let Some(i) = feed_slot {
                data.inputs[i].content.fluid = (feed.amount > 0).then_some(feed);
            }
            if let Some(i) = steam_slot
                && let Some(steam) = &mut data.inputs[i].content.fluid
            {
                steam.amount = steam_mb;
            }
            for ((_, outlet), result) in outlets.iter_mut().zip(outputs) {
                outlet.outputs[0].content.fluid = result.contents;
            }
        }
        Ok(tick)
    }
}
