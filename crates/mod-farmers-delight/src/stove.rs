//! AbstractStoveBlock and AbstractStoveBlockEntity in Farmer's Delight 1.3.4.
use super::{Grill, Stack};
use serde::{Deserialize, Serialize};

pub const BURN: &str = "farmersdelight:stove_burn";

/// Local (x, z) positions shared by the item renderer and the cooking smoke.
pub const SLOT_OFFSETS: [[f32; 2]; 6] = [
    [0.3, 0.2],
    [0., 0.2],
    [-0.3, 0.2],
    [0.3, -0.2],
    [0., -0.2],
    [-0.3, -0.2],
];

/// A block outline or living entity's bounds, relative to the space above the stove.
pub fn covers_grill([x0, y0, z0, x1, y1, z1]: [f64; 6]) -> bool {
    x0 < 13. / 16. && y0 < 1. / 16. && z0 < 13. / 16. && x1 > 3. / 16. && y1 > 0. && z1 > 3. / 16.
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Action {
    Flint,
    FireCharge,
    Shovel,
    Water,
}

pub fn action(lit: bool, item: &str, shovel: bool, water_bucket: bool) -> Option<Action> {
    match (lit, item) {
        (false, "minecraft:flint_and_steel") => Some(Action::Flint),
        (false, "minecraft:fire_charge") => Some(Action::FireCharge),
        (true, _) if shovel => Some(Action::Shovel),
        (true, "minecraft:water_bucket") => Some(Action::Water),
        (true, _) if water_bucket => Some(Action::Water),
        _ => None,
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
struct Slot {
    // Flattening also reads older compact lists of Grill without a snapshot.
    #[serde(flatten)]
    food: Grill,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    input: Option<String>,
}

/// A cooked item leaves a hole. Keep the other five in their original positions
/// on the grate, including across a world save and a remote display update.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(transparent)]
pub struct Stove(Vec<Option<Slot>>);

impl Stove {
    pub fn insert(&mut self, raw: &str, input: Option<String>, cooked: Stack, total: u32) -> bool {
        let i = self
            .0
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.0.len());
        if i >= 6 {
            return false;
        }
        if i == self.0.len() {
            self.0.push(None);
        }
        self.0[i] = Some(Slot {
            food: Grill {
                raw: raw.to_owned(),
                cooked,
                total,
                progress: 0,
            },
            input,
        });
        true
    }

    pub(super) fn foods(&self) -> impl Iterator<Item = &Grill> {
        self.0.iter().flatten().map(|slot| &slot.food)
    }

    pub(super) fn display(&self) -> Vec<(String, u32)> {
        let len = self
            .0
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |i| i + 1);
        self.0[..len]
            .iter()
            .map(|slot| match slot {
                Some(slot) => (slot.food.raw.clone(), 1),
                None => ("minecraft:air".into(), 0),
            })
            .collect()
    }

    pub fn drain(&mut self) -> impl Iterator<Item = (String, Option<String>)> + '_ {
        self.0
            .drain(..)
            .flatten()
            .map(|slot| (slot.food.raw, slot.input))
    }

    /// Return only the units that completed this tick. The game rechecks the
    /// live recipe for each such unit, including its original components.
    pub fn tick(&mut self, heat: bool) -> impl Iterator<Item = (Grill, Option<String>)> + '_ {
        self.0.iter_mut().filter_map(move |slot| {
            let food = &mut slot.as_mut()?.food;
            if !food.advance(heat) || !heat {
                return None;
            }
            let slot = slot.take()?;
            Some((slot.food, slot.input))
        })
    }
}
