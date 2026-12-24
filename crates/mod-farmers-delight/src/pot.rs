//! The cooking pot owns its contents even with the screen closed. Menu order is
//! six ingredients, the inaccessible meal, serving containers, then output.
use super::{Change, Meal, RECIPES, Stack, meal};
use serde::{Deserialize, Deserializer, Serialize};

pub const MENU: &str = "farmersdelight:cooking_pot";
pub const MEAL_COMPONENT: &str = "farmersdelight:meal";
pub const CONTAINER_COMPONENT: &str = "farmersdelight:container";
pub type Slots = [Option<Stack>; 9];

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Pot {
    #[serde(deserialize_with = "read_inputs")]
    #[serde(alias = "ingredients")]
    inputs: [Option<Stack>; 6],
    progress: u32,
    /// The custom text component encoded as SNBT by the game adapter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_name: Option<String>,
    pub(super) ready: Option<Stack>,
    #[serde(default)]
    meal_container: Option<Stack>,
    #[serde(default)]
    container: Option<Stack>,
    #[serde(default)]
    output: Option<Stack>,
    #[serde(default)]
    experience: f32,
    #[serde(default)]
    served_xp: f32,
}

fn read_inputs<'de, D: Deserializer<'de>>(d: D) -> Result<[Option<Stack>; 6], D::Error> {
    // Earlier saves stored just the occupied item ids, one ingredient apiece.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Input {
        Legacy(String),
        Current(Option<Stack>),
    }
    let mut slots = [const { None }; 6];
    for (i, entry) in Vec::<Input>::deserialize(d)?.into_iter().enumerate() {
        let Some(slot) = slots.get_mut(i) else {
            return Err(serde::de::Error::custom("too many pot inputs"));
        };
        *slot = match entry {
            Input::Legacy(id) => Some(Stack(id, 1)),
            Input::Current(s) => s,
        };
    }
    Ok(slots)
}

pub fn accepts(slot: usize, item: &str) -> bool {
    match slot {
        0..=5 => RECIPES
            .meals
            .iter()
            .any(|m| m.0.iter().flatten().any(|id| id == item)),
        7 => RECIPES.meals.iter().any(|m| m.4.as_deref() == Some(item)),
        _ => false,
    }
}

fn take(slot: &mut Option<Stack>, n: u32) {
    if let Some(s) = slot {
        s.1 = s.1.saturating_sub(n);
        if s.1 == 0 {
            *slot = None;
        }
    }
}

impl Pot {
    /// Derive the serving container from the pinned recipe. A carried item
    /// component is accepted only when it agrees with that recipe.
    pub fn from_meal(meal: Stack) -> Option<Self> {
        Self::from_meal_with_container(meal, None)
    }

    /// Reconstruct a picked-up cooking pot from Farmer's Delight's meal and
    /// serving-container components. The container is only meaningful while a
    /// meal is stored, matching `CookingPotBlockEntity.writeMeal`.
    pub fn from_meal_with_container(meal: Stack, container: Option<Stack>) -> Option<Self> {
        if !(1..=64).contains(&meal.1) {
            return None;
        }
        let recipe = RECIPES.meals.iter().find(|r| r.1 == meal.0)?;
        if container
            .as_ref()
            .is_some_and(|s| !(1..=64).contains(&s.1) || Some(s.0.as_str()) != recipe.4.as_deref())
        {
            return None;
        }
        let meal_container = container.or_else(|| recipe.4.as_ref().map(|id| Stack(id.clone(), 1)));
        Some(Self {
            ready: Some(meal),
            meal_container,
            ..Self::default()
        })
    }

    pub fn carried_meal(&self) -> Option<&Stack> {
        self.ready.as_ref()
    }

    pub fn carried_container(&self) -> Option<Stack> {
        let meal = self.ready.as_ref()?;
        // Pots already placed in old worlds have no meal_container field.
        self.meal_container.clone().or_else(|| {
            let recipe = RECIPES.meals.iter().find(|r| r.1 == meal.0)?;
            Some(Stack(recipe.4.clone()?, 1))
        })
    }

    fn take_meal(&mut self, count: u32) {
        take(&mut self.ready, count);
        if self.ready.is_none() {
            self.meal_container = None;
        }
    }

    pub fn serve_held(&mut self, hand: &str) -> Option<Stack> {
        let meal = self.ready.as_ref()?;
        if !RECIPES
            .meals
            .iter()
            .any(|r| r.1 == meal.0 && r.4.as_deref() == Some(hand))
        {
            return None;
        }
        let serving = Stack(meal.0.clone(), 1);
        self.take_meal(1);
        Some(serving)
    }

    pub fn dismantle(mut self) -> (Option<Stack>, Vec<Stack>, f32) {
        let meal = self.ready.take();
        (
            meal,
            self.slots().into_iter().flatten().collect(),
            self.experience + self.served_xp,
        )
    }

    pub fn slots(&self) -> Slots {
        std::array::from_fn(|i| match i {
            6 => self.ready.clone(),
            7 => self.container.clone(),
            8 => self.output.clone(),
            _ => self.inputs[i].clone(),
        })
    }

    pub(super) fn empty(&self) -> bool {
        self.custom_name.is_none()
            && self.inputs.iter().all(Option::is_none)
            && self.container.is_none()
            && self.output.is_none()
            && self.ready.is_none()
    }

    fn recipe(&self) -> Option<&'static Meal> {
        let ids: Vec<_> = self.inputs.iter().flatten().map(|s| s.0.clone()).collect();
        meal(&ids)
    }

    pub fn can_prepare(&self, index: usize, inventory: &[Option<Stack>]) -> bool {
        let Some(recipe) = RECIPES.meals.get(index) else {
            return false;
        };
        self.recipe().is_some_and(|r| r.1 == recipe.1)
            || self.clone().fill_recipe(index, inventory).is_some()
    }

    /// Match every occupied slot and as many individual inventory units
    /// as needed. One plan per ingredient mask bounds the search at 64,
    /// even for overlapping tags and an inventory full of alternatives.
    /// The returned inventory indices are charged only on success.
    pub fn fill_recipe(&mut self, index: usize, inventory: &[Option<Stack>]) -> Option<Vec<usize>> {
        let r = RECIPES.meals.get(index)?;
        let n = r.0.len();
        if !(1..=6).contains(&n) {
            return None;
        }
        let full = (1usize << n) - 1;
        let mut plans = vec![None; full + 1];
        plans[0] = Some([0usize; 6]);
        for (slot, entry) in self.inputs.iter().chain(inventory).enumerate() {
            let Some(Stack(id, count)) = entry else {
                continue;
            };
            let existing = slot < 6;
            let choices = r.0.iter().enumerate().fold(0usize, |mask, (j, allowed)| {
                if allowed.contains(id) {
                    mask | (1 << j)
                } else {
                    mask
                }
            });
            if choices == 0 {
                if existing {
                    return None;
                }
                continue;
            }
            let units = if existing {
                1
            } else {
                (*count as usize).min(n)
            };
            for _ in 0..units {
                // Descending masks ensure a single unit cannot fill two slots.
                for mask in (0..=full).rev() {
                    let Some(plan) = plans[mask] else {
                        continue;
                    };
                    if existing {
                        plans[mask] = None;
                    }
                    for j in 0..n {
                        let bit = 1usize << j;
                        if choices & bit != 0 && mask & bit == 0 && plans[mask | bit].is_none() {
                            let mut extended = plan;
                            extended[j] = slot;
                            plans[mask | bit] = Some(extended);
                        }
                    }
                }
            }
            if !existing && plans[full].is_some() {
                break;
            }
        }
        let mut filled = self.clone();
        let mut taken = Vec::new();
        for (j, &slot) in plans[full]?[..n].iter().enumerate() {
            if slot < 6 {
                continue;
            }
            let i = slot - 6;
            let item = inventory[i].as_ref()?;
            let dest = if filled.inputs[j].is_none() {
                j
            } else {
                filled.inputs.iter().position(Option::is_none)?
            };
            filled.inputs[dest] = Some(Stack(item.0.clone(), 1));
            taken.push(i);
        }
        if taken.is_empty() || filled.recipe()?.1 != r.1 {
            return None;
        }
        filled.progress = 0;
        *self = filled;
        Some(taken)
    }

    pub fn arrow(&self) -> u32 {
        if self.progress == 0 {
            return 0;
        }
        self.recipe().map_or(0, |m| {
            (self.progress.saturating_mul(24) / m.3.max(1)).min(24)
        })
    }

    pub(super) fn status(&self) -> Option<(&str, u32, Option<&str>)> {
        if let Some(s) = &self.ready {
            return Some((
                &s.0,
                100,
                RECIPES.meals.iter().find(|m| m.1 == s.0)?.4.as_deref(),
            ));
        }
        if let Some(s) = &self.output {
            return Some((&s.0, 100, None));
        }
        let r = self.recipe()?;
        Some((&r.1, self.progress.saturating_mul(100) / r.3.max(1), None))
    }

    /// Apply an inventory transaction only if the stove has not advanced
    /// since the click. No mutation on refusal, including XP or timer changes.
    pub fn apply(&mut self, before: &Slots, mut after: Slots) -> Option<f32> {
        if &self.slots() != before || before[6] != after[6] {
            return None;
        }
        for (i, cell) in after.iter().enumerate() {
            if let Some(Stack(id, n)) = cell {
                if *n == 0 || *n > 64 {
                    return None;
                }
                match i {
                    6 => (),
                    8 if before[8]
                        .as_ref()
                        .is_some_and(|old| old.0 == *id && old.1 >= *n) =>
                    {
                        ()
                    }
                    _ if accepts(i, id) => (),
                    _ => return None,
                }
            }
        }
        for (i, input) in self.inputs.iter_mut().enumerate() {
            if input.as_ref().map(|s| &s.0) != after[i].as_ref().map(|s| &s.0) {
                self.progress = 0;
            }
            *input = after[i].take();
        }
        self.container = after[7].take();
        self.output = after[8].take();
        Some(if self.output != before[8] {
            std::mem::take(&mut self.served_xp)
        } else {
            0.0
        })
    }

    pub(super) fn interact(&mut self, held: Option<&str>, change: &mut Change) -> Option<()> {
        if let Some(ready) = &self.ready {
            let r = RECIPES.meals.iter().find(|r| r.1 == ready.0)?;
            if r.4.as_deref() != held {
                return None;
            }
            change.consume = held.is_some();
            change.output.push(Stack(ready.0.clone(), 1));
            change.experience = std::mem::take(&mut self.experience);
            self.take_meal(1);
        } else if let Some(id) = held {
            if !accepts(0, id) {
                return None;
            }
            *self.inputs.iter_mut().find(|s| s.is_none())? = Some(Stack(id.into(), 1));
            self.progress = 0;
            change.consume = true;
        } else if let Some(s) = &self.output {
            change.output.push(Stack(s.0.clone(), 1));
            change.experience = std::mem::take(&mut self.served_xp);
            take(&mut self.output, 1);
        } else {
            change
                .output
                .push(self.inputs.iter_mut().rev().find_map(Option::take)?);
            self.progress = 0;
        }
        Some(())
    }

    fn serve(&mut self, max: &impl Fn(&str) -> u32) -> bool {
        let Some(s) = &self.ready else { return false };
        let Some(r) = RECIPES.meals.iter().find(|m| m.1 == s.0) else {
            return false;
        };
        let mut n = s.1;
        if let Some(id) = &r.4 {
            let Some(bowls) = self.container.as_ref().filter(|b| b.0 == *id) else {
                return false;
            };
            n = n.min(bowls.1);
        }
        if self.output.as_ref().is_some_and(|o| o.0 != s.0) {
            return false;
        }
        let count = self.output.as_ref().map_or(0, |o| o.1);
        n = n.min(max(&s.0).min(64).saturating_sub(count));
        if n == 0 {
            return false;
        }
        self.output = Some(Stack(s.0.clone(), count + n));
        if r.4.is_some() {
            take(&mut self.container, n);
        }
        self.take_meal(n);
        self.served_xp += std::mem::take(&mut self.experience);
        true
    }

    pub(super) fn tick(&mut self, heat: bool, max: impl Fn(&str) -> u32) -> Option<Change> {
        let mut change = Change::default();
        // Cook before serving. The internal slot holds 64 portions even
        // when only 16 portions fit in the output stack.
        let count = self.ready.as_ref().map_or(0, |s| s.1);
        let Some(r) = self.recipe().filter(|r| {
            heat && self.ready.as_ref().is_none_or(|s| s.0 == r.1)
                && count.saturating_add(r.2) <= 64
        }) else {
            self.progress = self.progress.saturating_sub(2);
            return self.serve(&max).then_some(change);
        };
        self.progress += 1;
        if self.progress < r.3 {
            return self.serve(&max).then_some(change);
        }
        for cell in &mut self.inputs {
            if let Some(s) = cell
                && let Some(id) = RECIPES.remainders.get(&s.0)
            {
                change.output.push(Stack(id.clone(), 1));
            }
            take(cell, 1);
        }
        self.progress = 0;
        self.ready = Some(Stack(r.1.clone(), count + r.2));
        self.meal_container = r.4.as_ref().map(|id| Stack(id.clone(), 1));
        self.experience += r.5;
        self.serve(&max);
        Some(change)
    }

    pub(super) fn progressing(&self) -> bool {
        self.progress > 0
    }
}
