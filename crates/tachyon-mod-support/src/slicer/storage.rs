//! Slice & Dice 4.3.4 SlicerBlockEntity and Create 6.0.10 PressingBehaviour.
//! The host maps its NBT compound to serde values and commits it alongside
//! the transported stack and destination slots from the same server tick.
use super::{Product, SlicerBlock, SlicerDrive, SlicerInventory, SlicerTick, valid_id};
use crate::machines::Recipes;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

mod depot;
pub use depot::{DepotData, DepotGap};

const BELT: i32 = 1;

/// A single tool in the player hand or the slicer mount. The same serialized
/// stack moves between both locations, including third-party components.
#[derive(Debug, Deserialize, Serialize)]
pub struct SlicerTool {
    id: String,
    #[serde(default = "one")]
    count: u32,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    components: Map<String, Value>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

fn one() -> u32 {
    1
}

impl SlicerTool {
    fn durability(&self, default_max: &dyn Fn(&str) -> Option<u32>) -> Result<(u32, u32), String> {
        if self.count != 1 || !valid_id(&self.id) {
            return Err("invalid slicer tool stack".into());
        }
        let Some(base) = default_max(&self.id) else {
            return Err("unknown slicer tool".into());
        };
        let read = |key: &str, default| match self.components.get(key) {
            None => Ok(default),
            Some(value) => value
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| format!("invalid slicer tool component {key}")),
        };
        if self.components.contains_key("!minecraft:damage")
            || self.components.contains_key("!minecraft:max_damage")
        {
            return Err("removed slicer tool durability component".into());
        }
        let max = read("minecraft:max_damage", base)?;
        let damage = read("minecraft:damage", 0)?;
        if damage >= max || max > i32::MAX as u32 {
            return Err("invalid slicer tool durability".into());
        }
        Ok((max - damage, damage))
    }
}

/// Fields of the block entity, including unrelated data to preserve on save.
/// Validate against the live registry on each tick, before mutating any stack.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct SlicerData {
    running: bool,
    mode: i32,
    finished: bool,
    ticks: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    held_item: Option<SlicerTool>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

/// Resolve all item properties against the same active pack as the recipe.
pub struct SlicerRegistry<'a> {
    pub max_damage: &'a dyn Fn(&str) -> Option<u32>,
    pub item_tag: &'a dyn Fn(&str, &str) -> bool,
    pub stack_limit: &'a dyn Fn(&str) -> u32,
}

impl SlicerData {
    /// Native hosts keep their full ItemStack in NBT and apply enchantments
    /// themselves. Only the matching tool ID and stroke are needed here.
    pub fn for_native_depot(ticks: Option<u16>, tool: Option<&str>) -> Result<Self, String> {
        SlicerBlock::restore(ticks)?;
        Ok(Self {
            running: ticks.is_some(),
            ticks: i32::from(ticks.unwrap_or_default()),
            mode: BELT,
            held_item: tool.map(|id| SlicerTool {
                id: id.to_owned(),
                count: 1,
                components: Map::new(),
                extra: Map::new(),
            }),
            ..Self::default()
        })
    }

    pub fn progress(&self) -> Option<u16> {
        self.running.then_some(self.ticks as u16)
    }

    /// Server-side useItemOn and useWithoutItem. Pass an empty hand to take
    /// the mounted tool. A wrench or disallowed item skips the default action
    /// (false) so that it cannot accidentally retrieve the mounted tool.
    /// Swapping leaves the stroke intact. tick_belt checks the new tool at
    /// contact against the active cutting recipe, independently of this tag.
    pub fn use_tool(
        &mut self,
        hand: &mut Option<SlicerTool>,
        registry: &SlicerRegistry<'_>,
    ) -> Result<bool, String> {
        if let Some(tool) = hand.as_ref() {
            if tool.id == "create:wrench"
                || !(registry.item_tag)("sliceanddice:allowed_tools", &tool.id)
            {
                return Ok(false);
            }
            tool.durability(registry.max_damage)?;
        }
        // A pack reload can remove a tool from the tag. It can still be
        // taken back, but a corrupt saved stack must not enter the hand.
        if let Some(mounted) = self.held_item.as_ref() {
            mounted.durability(registry.max_damage)?;
        }
        std::mem::swap(hand, &mut self.held_item);
        Ok(true)
    }

    /// Create keeps Finished set across subsequent starts. Running and Ticks
    /// alone determine whether an active stroke has already reached contact.
    fn stroke(&self) -> Result<SlicerBlock, String> {
        if !(0..=2).contains(&self.mode) || (self.running && self.mode != BELT) {
            return Err("unsupported slicer mode".into());
        }
        let ticks = u16::try_from(self.ticks).map_err(|_| "invalid slicer stroke")?;
        let stroke = SlicerBlock::restore(Some(ticks))?;
        // A completed press retains the last tick count until the next start.
        Ok(if self.running {
            stroke
        } else {
            SlicerBlock::default()
        })
    }

    /// Call for a held stack or the return stroke. The host supplies the base
    /// max damage for registered tools and resolves enchantment effects before
    /// setting consume_tool_durability. No mutation occurs on invalid data.
    pub fn tick_belt(
        &mut self,
        recipes: &Recipes,
        drive: SlicerDrive,
        input: &mut Product,
        outputs: &mut Vec<Option<Product>>,
        registry: &SlicerRegistry<'_>,
        draw: impl FnMut() -> f32,
    ) -> Result<SlicerTick, String> {
        self.tick_transport(
            recipes,
            drive,
            (input, outputs),
            registry,
            |slots, item| super::insert(slots, item, (registry.stack_limit)(&item.id)),
            draw,
        )
    }

    /// Tick a centred plain stack two blocks below the slicer. Slot 0 is
    /// DepotBehaviour.heldItem and 1..=8 are processingOutputBuffer. Continue
    /// calling with an empty depot until the head has completed its return.
    pub fn tick_depot(
        &mut self,
        recipes: &Recipes,
        drive: SlicerDrive,
        slots: &mut [Option<Product>; 9],
        registry: &SlicerRegistry<'_>,
        draw: impl FnMut() -> f32,
    ) -> Result<SlicerTick, String> {
        let mut input = slots[0].clone().unwrap_or_else(|| Product {
            id: String::new(),
            count: 0,
        });
        // Only contact needs a staging buffer. Leave the live inventory alone
        // until both the input debit and every output placement have succeeded.
        let mut staged = Vec::new();
        if self.running && self.ticks == i32::from(super::block::CONTACT) {
            staged = slots.to_vec();
            if input.count == 1 {
                staged[0] = None;
            }
        }
        let result = self.tick_transport(
            recipes,
            drive,
            (&mut input, &mut staged),
            registry,
            |slots, item| {
                let limit = (registry.stack_limit)(&item.id);
                if !(1..=99).contains(&limit) {
                    return Err("unavailable slicer product".into());
                }
                let limit = limit.min(64);
                // A remainder keeps the centre. Otherwise the first actual result
                // occupies it even if that item could merge into a buffer stack.
                if slots[0].is_some() {
                    return super::insert(&mut slots[1..], item, limit);
                }
                let count = item.count.min(limit);
                slots[0] = Some(Product {
                    id: item.id.clone(),
                    count,
                });
                if item.count > count {
                    let rest = Product {
                        id: item.id.clone(),
                        count: item.count - count,
                    };
                    super::insert(&mut slots[1..], &rest, limit)?;
                }
                Ok(())
            },
            draw,
        )?;
        if result == SlicerTick::Cut {
            if input.count != 0 {
                staged[0] = Some(input);
            }
            for (slot, stack) in slots.iter_mut().zip(staged) {
                *slot = stack;
            }
        }
        Ok(result)
    }

    fn tick_transport(
        &mut self,
        recipes: &Recipes,
        mut drive: SlicerDrive,
        (input, outputs): (&mut Product, &mut Vec<Option<Product>>),
        registry: &SlicerRegistry<'_>,
        place: impl Fn(&mut [Option<Product>], &Product) -> Result<(), String>,
        draw: impl FnMut() -> f32,
    ) -> Result<SlicerTick, String> {
        let mut block = self.stroke()?;
        let (tool_id, (mut uses, damage)) = match self.held_item.as_ref() {
            Some(tool) => {
                drive.consume_tool_durability &=
                    !tool.components.contains_key("minecraft:unbreakable");
                (tool.id.as_str(), tool.durability(registry.max_damage)?)
            }
            None => ("", (0, 0)),
        };
        let before = uses;
        let result = block.tick_into(
            recipes,
            drive,
            SlicerInventory {
                tool_id,
                remaining_uses: &mut uses,
                input,
                outputs,
            },
            registry.item_tag,
            place,
            draw,
        );
        if uses != before {
            if uses == 0 {
                self.held_item = None;
            } else if let Some(tool) = &mut self.held_item {
                tool.components
                    .insert("minecraft:damage".into(), Value::from(damage + 1));
            }
        }
        if let Some(ticks) = block.progress() {
            self.running = true;
            self.mode = BELT;
            self.ticks = i32::from(ticks);
        } else if self.running {
            self.running = false;
            self.finished = result == SlicerTick::Finished;
            if !self.finished {
                self.ticks = 0;
            }
        }
        Ok(result)
    }
}
