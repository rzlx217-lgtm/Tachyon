//! Create 6.0.10 DepotBehaviour and NeoForge ItemStackHandler records.
//! The host resolves incoming stacks and funnel export before this callback.
use super::{Product, Recipes, SlicerData, SlicerDrive, SlicerRegistry, SlicerTick, one, valid_id};
use crate::slicer::block::CONTACT;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// State of the intervening block. A funnel is exempt from the collision
/// test, but a successful funnel output consumes this processing opportunity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepotGap {
    EmptyCollision,
    Obstructed,
    Funnel { exported: bool },
}

#[derive(Debug, Deserialize, Serialize)]
pub struct DepotData {
    id: String,
    x: i32,
    y: i32,
    z: i32,
    #[serde(rename = "HeldItem", skip_serializing_if = "Option::is_none")]
    held_item: Option<Transport>,
    #[serde(rename = "OutputBuffer")]
    output_buffer: Buffer,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
struct Transport {
    item: Stack,
    pos: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    locked: bool,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
struct Buffer {
    size: usize,
    items: Vec<Stack>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

// Never convert a component-bearing item to a plain Product.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Stack {
    #[serde(rename = "Slot", skip_serializing_if = "Option::is_none")]
    slot: Option<usize>,
    id: String,
    #[serde(default = "one")]
    count: u32,
}

impl Stack {
    fn product(&self, registry: &SlicerRegistry<'_>) -> Result<Product, String> {
        if !valid_id(&self.id)
            || !(1..=(registry.stack_limit)(&self.id).min(64)).contains(&self.count)
        {
            return Err("invalid slicer depot stack".into());
        }
        Ok(Product {
            id: self.id.clone(),
            count: self.count,
        })
    }
}

impl DepotData {
    /// DepotBehaviour.tick looks up a belt processor exactly two blocks up.
    pub fn slicer_position(&self) -> Option<[i32; 3]> {
        if self.id != "create:depot" {
            return None;
        }
        Some([self.x, self.y.checked_add(2)?, self.z])
    }

    fn slots(&self, registry: &SlicerRegistry<'_>) -> Result<[Option<Product>; 9], String> {
        if self.output_buffer.size != 8 {
            return Err("invalid slicer depot buffer size".into());
        }
        let mut slots = std::array::from_fn(|_| None);
        if let Some(held) = &self.held_item {
            if held.item.slot.is_some() || !held.pos.is_finite() {
                return Err("invalid slicer depot transport".into());
            }
            slots[0] = Some(held.item.product(registry)?);
        }
        for stack in &self.output_buffer.items {
            let slot = stack
                .slot
                .filter(|&slot| slot < 8)
                .ok_or("invalid slicer depot slot")?;
            if slots[slot + 1].is_some() {
                return Err("duplicate slicer depot slot".into());
            }
            slots[slot + 1] = Some(stack.product(registry)?);
        }
        Ok(slots)
    }

    fn commit_cut(&mut self, mut slots: [Option<Product>; 9]) {
        if let (Some(held), Some(item)) = (&mut self.held_item, slots[0].take()) {
            held.item.id = item.id;
            held.item.count = item.count;
        } else {
            self.held_item = None;
        }
        self.output_buffer.items = slots
            .into_iter()
            .skip(1)
            .enumerate()
            .filter_map(|(slot, stack)| {
                stack.map(|item| Stack {
                    slot: Some(slot),
                    id: item.id,
                    count: item.count,
                })
            })
            .collect();
    }
}

impl SlicerData {
    /// Supply both block entities from the same dimension. Use the position
    /// before depot interpolation for this tick. Commit the two records as a pair.
    pub fn tick_above_depot(
        &mut self,
        recipes: &Recipes,
        drive: SlicerDrive,
        depot: &mut DepotData,
        gap: DepotGap,
        registry: &SlicerRegistry<'_>,
        draw: impl FnMut() -> f32,
    ) -> Result<SlicerTick, String> {
        let [x, y, z] = depot
            .slicer_position()
            .ok_or("invalid slicer depot position")?;
        if self.extra.get("id").and_then(Value::as_str) != Some("sliceanddice:slicer")
            || [("x", x), ("y", y), ("z", z)]
                .into_iter()
                .any(|(key, coordinate)| {
                    self.extra.get(key).and_then(Value::as_i64) != Some(i64::from(coordinate))
                })
        {
            return Err("slicer is not above this depot".into());
        }
        let mut slots = depot.slots(registry)?;
        // DepotBehaviour.tick(TransportedItemStack) tests the distance before
        // interpolation. BeltProcessingBehaviour.isBlocked applies on entry only.
        let skipped = gap == DepotGap::Funnel { exported: true }
            || depot.held_item.as_ref().is_some_and(|held| {
                0.5 - held.pos >= 0.0625 || (!held.locked && gap == DepotGap::Obstructed)
            });
        if skipped && !(self.running && self.ticks > i32::from(CONTACT)) {
            return Ok(SlicerTick::Idle);
        }
        let result = self.tick_depot(recipes, drive, &mut slots, registry, draw)?;
        if result == SlicerTick::Cut {
            depot.commit_cut(slots);
        }
        if !skipped && let Some(held) = &mut depot.held_item {
            held.locked = matches!(
                result,
                SlicerTick::Moving | SlicerTick::Cut | SlicerTick::Blocked(_)
            );
        }
        Ok(result)
    }
}
