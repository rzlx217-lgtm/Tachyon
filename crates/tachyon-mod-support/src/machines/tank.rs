//! One Create SmartFluidTankBehaviour segment and its NeoForge FluidTank.
//! Retain Level and any other unrelated fields when updating plain fluids.
use crate::industry::{Product, valid_id};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Deserialize, Serialize)]
pub(super) struct Segment {
    #[serde(rename = "TankContent")]
    pub(super) content: TankContent,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct TankContent {
    #[serde(rename = "Fluid", skip_serializing_if = "Option::is_none")]
    pub(super) fluid: Option<Product>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Segment {
    pub(super) fn checked(&self, capacity: u32) -> Result<Option<&Product>, &'static str> {
        self.content.checked(capacity)
    }
}

impl TankContent {
    pub(super) fn checked(&self, capacity: u32) -> Result<Option<&Product>, &'static str> {
        let fluid = self.fluid.as_ref();
        if fluid.is_some_and(|p| !valid_id(&p.id) || !(1..=capacity).contains(&p.amount)) {
            return Err("invalid Create tank contents");
        }
        Ok(fluid)
    }
}
