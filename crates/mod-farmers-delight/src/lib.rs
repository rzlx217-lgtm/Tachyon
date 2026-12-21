//! Farmer's Delight 1.3.4. Pure kitchen state, shared by Tachyon's local and LAN worlds.
//! Names and recipe data come from the player's JAR (see tools/farmersdelight).
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};

#[cfg(not(target_arch = "wasm32"))]
pub mod import;

pub fn create_recipes() -> &'static [serde_json::Value] {
    &RECIPES.create
}

type Choices = Vec<String>;
#[derive(Deserialize)]
struct Cut(Choices, String, Vec<(String, u32, f32)>, Option<String>);
#[derive(Deserialize)]
struct Meal(Vec<Choices>, String, u32, u32, Option<String>, f32);
#[derive(Deserialize)]
struct Recipes {
    create: Vec<serde_json::Value>,
    cuts: Vec<Cut>,
    meals: Vec<Meal>,
    remainders: HashMap<String, String>,
}
static RECIPES: LazyLock<Recipes> = LazyLock::new(|| {
    serde_json::from_str(include_str!("recipes.json")).expect("generated Farmer's Delight recipes")
});

/// Each slot can satisfy only one ingredient, even for recipes with overlapping
/// tags (e.g. a specific onion and any vegetable in a stuffed pumpkin).
fn matches(inputs: &[String], ingredients: &[Choices], used: u8) -> bool {
    let Some((first, rest)) = ingredients.split_first() else {
        return true;
    };
    inputs.iter().enumerate().any(|(slot, id)| {
        used & (1 << slot) == 0 && first.contains(id) && matches(inputs, rest, used | (1 << slot))
    })
}

fn meal(inputs: &[String]) -> Option<&'static Meal> {
    if inputs.is_empty() || inputs.len() > 6 {
        return None;
    }
    RECIPES
        .meals
        .iter()
        .find(|r| r.0.len() == inputs.len() && matches(inputs, &r.0, 0))
}

pub fn tool(id: &str) -> Option<&'static str> {
    if id == "minecraft:shears" {
        return Some("shears");
    }
    let (ns, name) = id.split_once(':')?;
    let (_, kind) = name.rsplit_once('_')?;
    match (ns, kind) {
        ("farmersdelight", "knife") => Some("knife"),
        ("minecraft", "axe") => Some("axe"),
        ("minecraft", "hoe") => Some("hoe"),
        ("minecraft", "pickaxe") => Some("pickaxe"),
        ("minecraft", "shovel") => Some("shovel"),
        _ => None,
    }
}

pub fn can_cut(id: &str) -> bool {
    RECIPES.cuts.iter().any(|c| c.0.iter().any(|s| s == id))
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Stack(pub String, pub u32);

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Pot {
    ingredients: Vec<String>,
    progress: u32,
    ready: Option<Stack>,
    #[serde(default)]
    experience: f32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Grill {
    pub raw: String,
    pub cooked: Stack,
    pub total: u32,
    progress: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub enum Station {
    Board(String),
    Stove(Vec<Grill>),
    Skillet(Vec<Grill>),
    Pot(Pot),
}

#[derive(Default, Debug)]
pub struct Change {
    pub consume: bool,
    pub wear: bool,
    pub output: Vec<Stack>,
    pub sound: Option<&'static str>,
    pub experience: f32,
}

impl Station {
    pub fn new(block: &str) -> Option<Self> {
        Some(match block {
            "farmersdelight:cutting_board" => Self::Board(String::new()),
            "farmersdelight:stove" => Self::Stove(Vec::new()),
            "farmersdelight:skillet" => Self::Skillet(Vec::new()),
            "farmersdelight:cooking_pot" => Self::Pot(Pot::default()),
            _ => return None,
        })
    }

    pub fn block(&self) -> &'static str {
        match self {
            Self::Board(_) => "farmersdelight:cutting_board",
            Self::Pot(_) => "farmersdelight:cooking_pot",
            Self::Stove(_) => "farmersdelight:stove",
            Self::Skillet(_) => "farmersdelight:skillet",
        }
    }

    pub fn empty(&self) -> bool {
        match self {
            Self::Board(s) => s.is_empty(),
            Self::Pot(p) => p.ingredients.is_empty() && p.ready.is_none(),
            Self::Stove(g) | Self::Skillet(g) => g.is_empty(),
        }
    }

    /// Recipe, percent cooked, and the serving container for a finished portion.
    pub fn status(&self) -> Option<(&str, u32, Option<&str>)> {
        match self {
            Self::Pot(p) => {
                if let Some(ready) = &p.ready {
                    let recipe = RECIPES.meals.iter().find(|r| r.1 == ready.0)?;
                    return Some((&ready.0, 100, recipe.4.as_deref()));
                }
                let recipe = meal(&p.ingredients)?;
                Some((
                    &recipe.1,
                    p.progress.saturating_mul(100) / recipe.3.max(1),
                    None,
                ))
            }
            Self::Stove(g) | Self::Skillet(g) => {
                let food = g.first()?;
                Some((
                    &food.cooked.0,
                    food.progress.saturating_mul(100) / food.total.max(1),
                    None,
                ))
            }
            Self::Board(_) => None,
        }
    }

    pub fn progressing(&self) -> bool {
        match self {
            Self::Board(_) => false,
            Self::Pot(p) => p.progress > 0,
            Self::Stove(g) | Self::Skillet(g) => g.iter().any(|s| s.progress > 0),
        }
    }

    pub fn display(&self) -> Vec<(String, u32)> {
        match self {
            Self::Board(id) if !id.is_empty() => vec![(id.clone(), 1)],
            Self::Board(_) => Vec::new(),
            Self::Pot(p) => p
                .ready
                .iter()
                .map(|s| (s.0.clone(), s.1))
                .chain(p.ingredients.iter().map(|id| (id.clone(), 1)))
                .collect(),
            Self::Stove(g) | Self::Skillet(g) => g.iter().map(|s| (s.raw.clone(), 1)).collect(),
        }
    }

    /// A heat source isn't an inventory. Losing it pauses the pot, never duplicates inputs.
    pub fn interact(
        &mut self,
        held: Option<&str>,
        cook: Option<(Stack, u32)>,
        mut roll: impl FnMut() -> f32,
    ) -> Option<Change> {
        let mut change = Change::default();
        let skillet = matches!(self, Self::Skillet(_));
        match self {
            Self::Board(id) => {
                if id.is_empty() {
                    *id = held.filter(|v| can_cut(v))?.to_owned();
                    change.sound = Some("farmersdelight:block.cutting_board.place_item");
                    change.consume = true;
                } else if let Some(hand) = held {
                    let kind = tool(hand)?;
                    let recipe = RECIPES
                        .cuts
                        .iter()
                        .find(|c| c.1 == kind && c.0.contains(id))?;
                    for (item, count, chance) in &recipe.2 {
                        if *chance >= 1.0 || roll() < *chance {
                            change.output.push(Stack(item.clone(), *count));
                        }
                    }
                    change.sound = recipe
                        .3
                        .as_deref()
                        .or(Some("farmersdelight:block.cutting_board.knife_cut"));
                    change.wear = true;
                    id.clear();
                } else {
                    change.sound = Some("farmersdelight:block.cutting_board.remove_item");
                    change.output.push(Stack(std::mem::take(id), 1));
                }
            }
            Self::Pot(p) => {
                if let Some(ready) = &mut p.ready {
                    let r = RECIPES.meals.iter().find(|r| r.1 == ready.0)?;
                    if r.4.as_deref() != held {
                        return None;
                    }
                    change.consume = held.is_some();
                    change.output.push(Stack(ready.0.clone(), 1));
                    change.experience = std::mem::take(&mut p.experience);
                    if ready.1 <= 1 {
                        p.ready = None
                    } else {
                        ready.1 -= 1
                    }
                } else if let Some(item) = held {
                    if p.ingredients.len() >= 6
                        || !RECIPES
                            .meals
                            .iter()
                            .any(|r| r.0.iter().any(|alts| alts.iter().any(|v| v == item)))
                    {
                        return None;
                    }
                    p.ingredients.push(item.into());
                    p.progress = 0;
                    change.consume = true;
                } else {
                    change.output.push(Stack(p.ingredients.pop()?, 1));
                    p.progress = 0;
                }
            }
            Self::Stove(g) | Self::Skillet(g) => {
                if let Some(raw) = held {
                    if g.len() >= if skillet { 1 } else { 6 } {
                        return None;
                    }
                    let (cooked, time) = cook?;
                    let total = if skillet {
                        ((time / 100) * 20).max(60).min(time)
                    } else {
                        time
                    };
                    if skillet {
                        change.sound = Some("farmersdelight:block.skillet.add_food");
                    }
                    g.push(Grill {
                        raw: raw.into(),
                        cooked,
                        total,
                        progress: 0,
                    });
                    change.consume = true;
                } else {
                    change.output.push(Stack(g.pop()?.raw, 1));
                }
            }
        }
        Some(change)
    }

    /// Returns a change at the moment food finishes. A portion needing
    /// a container stays in the pot. Ingredient remainders come out now.
    pub fn tick(&mut self, heat: bool) -> Option<Change> {
        let mut change = Change::default();
        match self {
            Self::Board(_) => return None,
            Self::Pot(p) => {
                if p.ready.is_some() {
                    return None;
                }
                if !heat {
                    p.progress = p.progress.saturating_sub(2);
                    return None;
                }
                let r = meal(&p.ingredients)?;
                p.progress += 1;
                if p.progress < r.3 {
                    return None;
                }
                for item in p.ingredients.drain(..) {
                    if let Some(id) = RECIPES.remainders.get(&item) {
                        change.output.push(Stack(id.clone(), 1));
                    }
                }
                p.progress = 0;
                p.ready = Some(Stack(r.1.clone(), r.2));
                p.experience = r.5;
            }
            Self::Stove(g) | Self::Skillet(g) => {
                g.retain_mut(|s| {
                    s.progress = if heat {
                        s.progress.saturating_add(1)
                    } else {
                        s.progress.saturating_sub(2)
                    };
                    if s.progress < s.total {
                        return true;
                    }
                    change.output.push(s.cooked.clone());
                    false
                });
                if change.output.is_empty() {
                    return None;
                }
            }
        }
        Some(change)
    }
}

pub fn feast(block: &str, servings: u8) -> Option<(&'static str, bool)> {
    if servings == 0 {
        return None;
    }
    let plate = match block.strip_prefix("farmersdelight:")? {
        "roast_chicken_block" => "farmersdelight:roast_chicken",
        "stuffed_pumpkin_block" => "farmersdelight:stuffed_pumpkin",
        "honey_glazed_ham_block" => "farmersdelight:honey_glazed_ham",
        "shepherds_pie_block" => "farmersdelight:shepherds_pie",
        "gleaming_salad_block" => "farmersdelight:gleaming_salad",
        "rice_roll_medley_block" => {
            return Some((
                match servings {
                    1..=2 => "farmersdelight:cod_roll",
                    3..=5 => "farmersdelight:salmon_roll",
                    _ => "farmersdelight:kelp_roll_slice",
                },
                false,
            ));
        }
        _ => return None,
    };
    Some((plate, true))
}

#[cfg(test)]
mod tests;

/// Random-tick roll of OrganicCompostBlock. The 3x3x3 neighbourhood includes
/// the compost itself, as in the original block's activator tag.
pub fn compost_advances(activators: u8, water: bool, sky: u8, roll: f32) -> bool {
    let mut chance = 0.0;
    for _ in 0..activators {
        chance += 0.02;
    }
    chance += if sky > 12 { 0.1 } else { 0.05 };
    if water {
        chance += 0.1;
    }
    roll <= chance
}

/// Four submerged ages, followed by four panicle ages above the same stalk.
/// Never grow into an occupied cell or spend fertilizer on a mature crop.
pub fn grow_rice(age: u8, upper: Option<u8>, room: bool, growth: u8) -> Option<(u8, Option<u8>)> {
    if let Some(top) = upper {
        return (top < 3 && growth > 0).then(|| (3, Some((top + growth).min(3))));
    }
    let next = (age + growth).min(7);
    if next == age || (next > 3 && !room) {
        return None;
    }
    Some((next.min(3), next.checked_sub(4)))
}
