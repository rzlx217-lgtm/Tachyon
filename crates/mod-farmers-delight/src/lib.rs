//! Farmer's Delight 1.3.4. Pure kitchen state, shared by Tachyon's local and LAN worlds.
//! Names and recipe data come from the player's JAR (see tools/farmersdelight).
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};

#[cfg(not(target_arch = "wasm32"))]
pub mod import;
pub mod loot;

/// LivingIncomingDamage uses the full 3-D separation for normalization, then
/// drops the vertical component before the dot product with the victim's view.
pub fn backstab(level: u32, from: [f64; 3], target: [f64; 3], look: [f64; 3]) -> f32 {
    let [x, y, z] = std::array::from_fn(|i| from[i] - target[i]);
    let length = (x * x + y * y + z * z).sqrt();
    if level > 0 && length >= 1.0e-4 && (x * look[0] + z * look[2]) / length < -0.5 {
        1.4 + (level - 1) as f32 * 0.2
    } else {
        1.0
    }
}

pub fn create_recipes() -> &'static [serde_json::Value] {
    &RECIPES.create
}

type Choices = Vec<String>;
#[derive(Deserialize)]
struct Cut(Choices, String, Vec<(String, u32, f32)>, Option<String>);
#[derive(Deserialize)]
pub struct Meal(
    pub Vec<Vec<String>>,
    pub String,
    pub u32,
    pub u32,
    pub Option<String>,
    pub f32,
);

/// Inventory-change criteria from the JAR's cooking advancements.
pub fn discovered_recipes<'a>(items: impl Iterator<Item = &'a str>) -> u32 {
    items.fold(0, |mut known, id| {
        for (i, alternatives) in RECIPES.unlocks.iter().enumerate() {
            if alternatives.iter().any(|v| v == id) {
                known |= 1 << i;
            }
        }
        known
    })
}

// Keep permanent knowledge by recipe id in the player's recipe book. The
// compact mask is only used for a live menu, never as the save format.
pub fn recipe_ids() -> &'static [String] {
    static IDS: LazyLock<Vec<String>> = LazyLock::new(|| {
        RECIPES
            .meals
            .iter()
            .map(|m| {
                let name = m.1.split_once(':').expect("namespaced meal").1;
                format!("farmersdelight:cooking/{name}")
            })
            .collect()
    });
    &IDS
}

pub fn known_meals(known: &std::collections::BTreeSet<String>, creative: bool) -> u32 {
    recipe_ids().iter().enumerate().fold(0, |bits, (i, key)| {
        bits | (u32::from(creative || known.contains(key)) << i)
    })
}

pub fn cooking_recipes() -> &'static [Meal] {
    &RECIPES.meals
}
#[derive(Deserialize)]
struct Recipes {
    loot: loot::Tables,
    create: Vec<serde_json::Value>,
    unlocks: Vec<Choices>,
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

/// Feed targets and effects in the release's dog_food_users / horse_feed_users tags.
pub fn animal_feed(item: &str, target: &str, tame: bool) -> Option<&'static [(&'static str, i32)]> {
    if !tame {
        return None;
    }
    match (item, target) {
        ("farmersdelight:dog_food", "minecraft:wolf") => Some(&[
            ("minecraft:speed", 0),
            ("minecraft:strength", 0),
            ("minecraft:resistance", 0),
        ]),
        (
            "farmersdelight:horse_feed",
            "minecraft:horse"
            | "minecraft:skeleton_horse"
            | "minecraft:zombie_horse"
            | "minecraft:donkey"
            | "minecraft:mule"
            | "minecraft:llama",
        ) => Some(&[("minecraft:speed", 1), ("minecraft:jump_boost", 0)]),
        _ => None,
    }
}

pub const BUD: &str = "farmersdelight:budding_tomatoes";
pub const VINE: &str = "farmersdelight:tomatoes";
pub const HANGING: &str = "farmersdelight:tomatoes_on_rope";
pub const ROPE: &str = "farmersdelight:rope";

/// Map the original bush and fruit stages, including old saves that
/// represented both with the eight states of the seedling.
pub fn tomato_stage(block: &str, age: u8, growth: u8) -> Option<(&'static str, u8)> {
    let next = age.saturating_add(growth);
    match block {
        BUD if next < 4 => Some((BUD, next)),
        BUD => Some((VINE, (next - 4).min(3))),
        VINE => Some((VINE, next.min(3))),
        HANGING => Some((HANGING, next.min(3))),
        _ => None,
    }
}

/// IDs in the release's optional ropes tag. Store the namespace in the vine
/// state so losing support restores the right kind of rope after a reload.
pub fn rope_source(block: &str) -> Option<&'static str> {
    match block {
        ROPE => Some("farmersdelight"),
        "quark:rope" => Some("quark"),
        "supplementaries:rope" => Some("supplementaries"),
        _ => None,
    }
}

/// A supported stem and up to two more segments. Rope is replaced
/// in place, so no rope and tomato models occupy the same block.
pub fn tomato_can_climb(above: &str, below: &str, two_below: &str) -> bool {
    let tomato = |s: &str| matches!(s, BUD | VINE | HANGING);
    rope_source(above).is_some() && !(tomato(below) && tomato(two_below))
}

pub fn can_cut(id: &str) -> bool {
    RECIPES.cuts.iter().any(|c| c.0.iter().any(|s| s == id))
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Stack(pub String, pub u32);

/// Default soup bonuses. Only apply when the mod's effect is registered.
/// Pass the food values as defaults so an explicit stack component still wins.
pub fn vanilla_soup(item: &str) -> Option<(i32, Option<(u32, f32)>)> {
    match item {
        "minecraft:mushroom_stew" | "minecraft:beetroot_soup" => Some((3600, None)),
        "minecraft:rabbit_stew" => Some((6000, Some((14, 21.0)))),
        _ => None,
    }
}

/// The skillet's hit sound uses the un-interpolated charge before attack reset.
pub fn skillet_hit(charge: f32, random: f32) -> (&'static str, f32, f32) {
    if charge > 0.8 {
        (
            "farmersdelight:item.skillet.attack.strong",
            1.0,
            0.9 + random * 0.2,
        )
    } else {
        ("farmersdelight:item.skillet.attack.weak", 0.8, 0.9)
    }
}

/// Wall-clock recipe times are rounded down to whole seconds before the skillet bonus.
pub fn skillet_ticks(campfire: u32, fire_aspect: u32) -> u32 {
    let time = if campfire == 0 { 600 } else { campfire };
    let factor = (0.2_f64 - f64::from(fire_aspect) * 0.05) as f32;
    let seconds = ((time / 20) as f32 * factor) as u32;
    (seconds * 20).max(60).min(time)
}

/// A single attack press turns the food over once. The simulation uses ticks,
/// while the renderer samples the same arc between ticks.
#[derive(Default)]
pub struct Flip {
    started: Option<u32>,
    down: bool,
    turned: bool,
}
impl Flip {
    pub fn tick(&mut self, ticks: u32, pressed: bool) -> bool {
        if self.started.is_some_and(|t| ticks.saturating_sub(t) >= 12) {
            self.started = None;
            self.turned = !self.turned;
        }
        if pressed && !self.down && self.started.is_none() {
            self.started = Some(ticks);
        }
        self.down = pressed;
        self.started.is_some_and(|t| ticks.saturating_sub(t) == 4)
    }
    pub fn sample(&self, ticks: u32, partial: f32) -> (f32, bool) {
        let t = self.started.map_or(0.0, |start| {
            ((ticks.saturating_sub(start) as f32 + partial) / 12.0).clamp(0.0, 1.0)
        });
        (t, self.turned)
    }
}

/// The shared work field is a single byte-length-prefixed string. Never split
/// an item name across packets or treat remote text as a translated component.
pub fn kitchen_status(value: &str) -> Option<(&str, u32, Option<&str>)> {
    if value.len() > 255 {
        return None;
    }
    let (item, rest) = value.split_once('|')?;
    let (percent, container) = rest.split_once('|')?;
    let percent: u32 = percent.parse().ok()?;
    let valid = |s: &str| {
        s.split_once(':').is_some_and(|(ns, path)| {
            !ns.is_empty()
                && !path.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_./-:".contains(&c))
                && !path.contains(':')
        })
    };
    if percent > 100 || !valid(item) || !(container.is_empty() || valid(container)) {
        return None;
    }
    Some((item, percent, (!container.is_empty()).then_some(container)))
}

pub mod pot;
pub use pot::Pot;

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
            Self::Pot(p) => p.empty(),
            Self::Stove(g) | Self::Skillet(g) => g.is_empty(),
        }
    }

    /// Recipe, percent cooked, and the serving container for a finished portion.
    pub fn status(&self) -> Option<(&str, u32, Option<&str>)> {
        match self {
            Self::Pot(p) => p.status(),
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

    pub fn work_status(&self) -> Option<String> {
        let (item, progress, container) = self.status()?;
        let value = format!("{item}|{progress}|{}", container.unwrap_or_default());
        kitchen_status(&value)?;
        Some(value)
    }

    pub fn progressing(&self) -> bool {
        match self {
            Self::Board(_) => false,
            Self::Pot(p) => p.progressing(),
            Self::Stove(g) | Self::Skillet(g) => g.iter().any(|s| s.progress > 0),
        }
    }

    pub fn display(&self) -> Vec<(String, u32)> {
        match self {
            Self::Board(id) if !id.is_empty() => vec![(id.clone(), 1)],
            Self::Board(_) => Vec::new(),
            Self::Pot(p) => p
                .slots()
                .into_iter()
                .flatten()
                .map(|s| (s.0, s.1))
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
            Self::Pot(p) => p.interact(held, &mut change)?,
            Self::Stove(g) | Self::Skillet(g) => {
                if let Some(raw) = held {
                    if g.len() >= if skillet { 1 } else { 6 } {
                        return None;
                    }
                    let (cooked, time) = cook?;
                    let total = if skillet {
                        skillet_ticks(time, 0)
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
        self.tick_with_limit(heat, |_| 64)
    }

    pub fn tick_with_limit(&mut self, heat: bool, max: impl Fn(&str) -> u32) -> Option<Change> {
        let mut change = Change::default();
        match self {
            Self::Board(_) => return None,
            Self::Pot(p) => return p.tick(heat, max),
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
