//! The cooking pot owns its contents even with the screen closed. Menu order is
//! six ingredients, the inaccessible meal, serving containers, then output.
use super::{Change, Meal, RECIPES, Stack, meal};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

pub const MENU: &str = "farmersdelight:cooking_pot";
pub const MEAL_COMPONENT: &str = "farmersdelight:meal";
pub const CONTAINER_COMPONENT: &str = "farmersdelight:container";
pub type Slots = [Option<Stack>; 9];

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Pot {
    #[serde(deserialize_with = "read_inputs")]
    #[serde(alias = "ingredients")]
    inputs: [Option<Stack>; 6],
    // Opaque, single-unit snapshots for ingredients and serving containers.
    // A missing entry means a default stack, including in older saves.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    components: BTreeMap<usize, String>,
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
    // Every completed recipe counts, even if its meal is waiting for a bowl.
    // All 28 pinned recipes have distinct outputs. Store names, never indices.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    cooked: BTreeMap<String, u32>,
    // Older worlds stored two undifferentiated XP balances.
    #[serde(default)]
    experience: f32,
    #[serde(default)]
    served_xp: f32,
}

/// CookingPotBlockEntity awards the recipe book entries and rolls fractional
/// experience separately for each recipe, once per claim.
#[derive(Default, Debug)]
pub struct PotRewards {
    pub recipes: Vec<String>,
    experience: Vec<f32>,
}

impl PotRewards {
    fn total(&self) -> f32 {
        self.experience.iter().sum()
    }

    pub fn orbs(&self, mut roll: impl FnMut() -> f64) -> impl Iterator<Item = u32> {
        self.experience.iter().filter_map(move |&xp| {
            let fraction = xp.fract();
            let amount =
                xp.floor() as u32 + u32::from(fraction > 0.0 && roll() < f64::from(fraction));
            (amount > 0).then_some(amount)
        })
    }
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

    pub fn take_rewards(&mut self) -> PotRewards {
        let mut rewards = PotRewards::default();
        let old = std::mem::take(&mut self.experience) + std::mem::take(&mut self.served_xp);
        if old > 0.0 {
            rewards.experience.push(old);
        }
        for (id, count) in std::mem::take(&mut self.cooked) {
            if let Some((index, recipe)) = RECIPES.meals.iter().enumerate().find(|(_, r)| r.1 == id)
            {
                rewards.recipes.push(super::recipe_ids()[index].clone());
                rewards.experience.push(count as f32 * recipe.5);
            }
        }
        rewards
    }

    pub fn dismantle(mut self) -> (Option<Stack>, Vec<Stack>, f32) {
        let meal = self.ready.take();
        (
            meal,
            self.slots().into_iter().flatten().collect(),
            self.take_rewards().total(),
        )
    }

    pub fn slot(&self, index: usize) -> Option<&Stack> {
        match index {
            6 => self.ready.as_ref(),
            7 => self.container.as_ref(),
            8 => self.output.as_ref(),
            _ => self.inputs.get(index)?.as_ref(),
        }
    }

    pub fn slots(&self) -> Slots {
        std::array::from_fn(|i| self.slot(i).cloned())
    }

    pub(super) fn empty(&self) -> bool {
        self.custom_name.is_none()
            && self.cooked.is_empty()
            && self.experience == 0.0
            && self.served_xp == 0.0
            && self.inputs.iter().all(Option::is_none)
            && self.container.is_none()
            && self.output.is_none()
            && self.ready.is_none()
    }

    fn recipe(&self) -> Option<&'static Meal> {
        let ids: Vec<_> = self.inputs.iter().flatten().map(|s| s.0.clone()).collect();
        meal(&ids)
    }

    pub fn components(&self, slot: usize) -> Option<&str> {
        self.components.get(&slot).map(String::as_str)
    }

    /// MathUtils.calcRedstoneFromItemHandler counts all nine slots, including
    /// the meal. Its storage limit may be higher than the item's stack limit.
    pub fn signal(&self, mut limit: impl FnMut(&str, Option<&str>) -> u32) -> i32 {
        let mut fullness = 0.0_f32;
        for (i, slot) in self.slots().into_iter().enumerate() {
            if let Some(Stack(id, n)) = slot {
                fullness += n as f32 / limit(&id, self.components(i)).clamp(1, 64) as f32;
            }
        }
        (fullness / 9.0 * 14.0).floor() as i32 + i32::from(fullness > 0.0)
    }

    /// CookingPotItemHandler exposes the ingredient slots only from above.
    /// The underlying ItemStackHandler accepts non-recipe items as well.
    pub fn insert(
        &mut self,
        top: bool,
        stack: &Stack,
        limit: u32,
        data: Option<String>,
        mut same_components: impl FnMut(Option<&str>) -> bool,
    ) -> u32 {
        let mut offer = stack.clone();
        for i in Self::insertion_slots(top) {
            offer.1 -=
                self.insert_slot(top, i, &offer, limit, data.as_deref(), &mut same_components);
            if offer.1 == 0 {
                break;
            }
        }
        stack.1 - offer.1
    }

    pub fn insertion_slots(top: bool) -> std::ops::Range<usize> {
        if top { 0..6 } else { 7..8 }
    }

    pub fn extraction_slots(top: bool) -> std::ops::Range<usize> {
        if top { 0..6 } else { 8..9 }
    }

    /// A capability request targets one absolute slot. Never spill into a neighbour.
    pub fn insert_slot(
        &mut self,
        top: bool,
        i: usize,
        stack: &Stack,
        limit: u32,
        data: Option<&str>,
        same_components: impl FnOnce(Option<&str>) -> bool,
    ) -> u32 {
        if !Self::insertion_slots(top).contains(&i) || stack.0.is_empty() || stack.1 == 0 {
            return 0;
        }
        let slot = if top {
            &mut self.inputs[i]
        } else {
            &mut self.container
        };
        if let Some(old) = slot
            && (old.0 != stack.0 || !same_components(self.components.get(&i).map(String::as_str)))
        {
            return 0;
        }
        let count = slot.as_ref().map_or(0, |s| s.1);
        let n = stack.1.min(limit.min(64).saturating_sub(count));
        if n > 0 {
            *slot = Some(Stack(stack.0.clone(), count + n));
            if let Some(snapshot) = data {
                self.components.insert(i, snapshot.to_owned());
            } else {
                self.components.remove(&i);
            }
        }
        n
    }

    /// Extraction leaves recipe experience in the pot until a player takes
    /// a result from the menu or the pot is removed.
    pub fn extract(
        &mut self,
        top: bool,
        most: u32,
        filter: Option<&str>,
    ) -> Option<(Stack, Option<String>)> {
        Self::extraction_slots(top).find_map(|i| {
            if filter.is_some_and(|id| self.slot(i).is_none_or(|s| s.0 != id)) {
                return None;
            }
            self.extract_slot(top, i, most)
        })
    }

    pub fn extract_slot(
        &mut self,
        top: bool,
        i: usize,
        most: u32,
    ) -> Option<(Stack, Option<String>)> {
        if most == 0 || !Self::extraction_slots(top).contains(&i) {
            return None;
        }
        let slot = if top {
            &mut self.inputs[i]
        } else {
            &mut self.output
        };
        let current = slot.as_ref()?;
        let stack = Stack(current.0.clone(), most.min(current.1));
        let data = self.components.get(&i).cloned();
        take(slot, stack.1);
        if slot.is_none() {
            self.components.remove(&i);
        }
        Some((stack, data))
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

    /// Apply an inventory transaction only if the pot has not advanced
    /// since the click. No mutation on refusal, including XP or timer changes.
    pub fn apply(&mut self, before: &Slots, after: Slots) -> Option<f32> {
        let data = self
            .components
            .iter()
            .filter_map(|(&i, value)| {
                let item = after.get(i)?.as_ref()?;
                (before[i].as_ref()?.0 == item.0).then(|| (i, value.clone()))
            })
            .collect();
        self.apply_inventory(before, after, data).map(|r| r.total())
    }

    pub fn apply_inventory(
        &mut self,
        before: &Slots,
        mut after: Slots,
        data: BTreeMap<usize, String>,
    ) -> Option<PotRewards> {
        if &self.slots() != before
            || before[6] != after[6]
            || data
                .keys()
                .any(|&i| !matches!(i, 0..=5 | 7) || after[i].is_none())
        {
            return None;
        }
        for (i, cell) in after.iter().enumerate() {
            if let Some(Stack(id, n)) = cell {
                if id.is_empty() || *n == 0 || *n > 64 {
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
                    0..=5 | 7 => (),
                    _ => return None,
                }
            }
        }
        self.components = data;
        for (i, input) in self.inputs.iter_mut().enumerate() {
            *input = after[i].take();
        }
        self.container = after[7].take();
        self.output = after[8].take();
        Some(if self.output != before[8] {
            self.take_rewards()
        } else {
            PotRewards::default()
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
            // Serving by hand does not take a result from the menu.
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
            change.experience = self.take_rewards().total();
            take(&mut self.output, 1);
        } else {
            let i = self.inputs.iter().rposition(Option::is_some)?;
            self.components.remove(&i);
            change.output.push(self.inputs[i].take()?);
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
            if self.container.is_none() {
                self.components.remove(&7);
            }
        }
        self.take_meal(n);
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
        for (i, cell) in self.inputs.iter_mut().enumerate() {
            if let Some(s) = cell
                && let Some(id) = RECIPES.remainders.get(&s.0)
            {
                change.output.push(Stack(id.clone(), 1));
            }
            take(cell, 1);
            if cell.is_none() {
                self.components.remove(&i);
            }
        }
        self.progress = 0;
        self.ready = Some(Stack(r.1.clone(), count + r.2));
        self.meal_container = r.4.as_ref().map(|id| Stack(id.clone(), 1));
        let uses = self.cooked.entry(r.1.clone()).or_default();
        *uses = uses.saturating_add(1);
        self.serve(&max);
        Some(change)
    }

    pub(super) fn progressing(&self) -> bool {
        self.progress > 0
    }
}
