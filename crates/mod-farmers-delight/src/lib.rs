//! Farmer's Delight 1.3.4. Pure kitchen state, shared by Tachyon's local and LAN worlds.
//! Names and recipe data come from the player's JAR (see tools/farmersdelight).
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};

pub mod board;
#[cfg(not(target_arch = "wasm32"))]
pub mod import;
pub mod loot;

pub const SAFETY_NET: &str = "farmersdelight:safety_net";
pub const RICE_BALE: &str = "farmersdelight:rice_bale";
pub const RICH_FARMLAND: &str = "farmersdelight:rich_soil_farmland";

pub const BASKET_TITLE: &str = "container.farmersdelight.basket";

pub fn is_basket(block: &str) -> bool {
    matches!(
        block,
        "farmersdelight:bamboo_basket" | "farmersdelight:wooden_basket"
    )
}

/// SafetyNetBlock.bounceEntity reflects the incoming speed directly, before
/// the entity applies its own gravity and drag for the next tick.
pub fn net_rebound(block: &str, y: f64, living: bool) -> Option<f64> {
    (block == SAFETY_NET && y < 0.0).then_some(-y * if living { 0.6 } else { 0.8 })
}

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

/// The six tag contributions in 1.3.4 are stored under Farmer's Delight in
/// the package. Only their values join the companion's tags on data load.
pub fn companion_tag(file: &str) -> Option<String> {
    let (kind, rest) = file
        .strip_prefix("data/farmersdelight/tags/")?
        .split_once('/')?;
    let (owner, name) = rest.split_once('/')?;
    match (kind, owner, name) {
        (
            "block",
            "create",
            "brittle.json" | "fan_transparent.json" | "passive_boiler_heaters.json",
        )
        | ("item", "create", "upright_on_belt.json")
        | ("item", "createaddition", "plants.json" | "plant_foods.json") => {
            Some(format!("data/{owner}/tags/{kind}/{name}"))
        }
        _ => None,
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

/// RopeBlock.useWithoutItem looks at the 24 positions above the click.
/// The optional ropes in the tomato tag are not part of a bell pull.
pub fn rope_bell<'a>(y: i32, mut block: impl FnMut(i32) -> &'a str) -> Option<i32> {
    for above in y + 1..=y + 24 {
        match block(above) {
            "minecraft:bell" => return Some(above),
            ROPE => {}
            _ => return None,
        }
    }
    None
}

/// The clicked segment is part of the run, even at the build limit.
pub fn rope_bottom(mut y: i32, min_y: i32, mut is_rope: impl FnMut(i32) -> bool) -> i32 {
    while y > min_y && is_rope(y - 1) {
        y -= 1;
    }
    y
}

/// Map the original bush and fruit stages, including old saves that
/// represented both with the eight states of the seedling. TomatoBlock.performBonemeal
/// passes excess growth to the block above instead of ripening the current vine.
pub fn tomato_stage(block: &str, age: u8, growth: u8) -> Option<(&'static str, u8)> {
    let next = age.saturating_add(growth);
    match block {
        BUD if next < 4 => Some((BUD, next)),
        BUD => Some((VINE, (next - 4).min(3))),
        VINE if next <= 3 => Some((VINE, next)),
        HANGING if next <= 3 => Some((HANGING, next)),
        _ => None,
    }
}

/// Known source namespaces in the release's ropes tag. The stored property
/// remains readable in old worlds. It does not select the replacement block.
pub fn rope_source(block: &str) -> Option<&'static str> {
    match block {
        ROPE => Some("farmersdelight"),
        "quark:rope" => Some("quark"),
        "supplementaries:rope" => Some("supplementaries"),
        _ => None,
    }
}

/// TomatoBlock.isValidBonemealTarget, including its two-block scan above
/// ripe stems for rope or a hanging tomato that can still grow.
pub fn tomato_can_bonemeal(block: &str, age: u8, above: [(&str, u8); 2]) -> bool {
    if block == BUD || matches!(block, VINE | HANGING) && age < 3 {
        return true;
    }
    if !matches!(block, VINE | HANGING) {
        return false;
    }
    for (name, age) in above {
        if rope_source(name).is_some() {
            return true;
        }
        if name != HANGING {
            return false;
        }
        if age < 3 {
            return true;
        }
    }
    false
}

/// TomatoBlock.climbRopeAbove counts consecutive blocks identical to `this`.
/// HangingTomatoBlock therefore starts a new count above a ground vine.
pub fn tomato_can_climb(above: &str, stem: &str, below: &str, two_below: &str) -> bool {
    rope_source(above).is_some() && !(below == stem && two_below == stem)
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

/// SkilletItem.onUseTick keeps the timestamp through the last frame of the arc.
pub const FLIP_TICKS: i64 = 12;

pub fn flip_progress(elapsed: i64, partial: f32) -> f32 {
    ((elapsed as f32 + partial) / FLIP_TICKS as f32).clamp(0., 1.)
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
pub mod stove;
pub use pot::Pot;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Grill {
    pub raw: String,
    pub cooked: Stack,
    pub total: u32,
    progress: u32,
}

impl Grill {
    fn advance(&mut self, heat: bool) -> bool {
        self.progress = if heat {
            self.progress.saturating_add(1)
        } else {
            self.progress.saturating_sub(2)
        };
        self.progress >= self.total
    }
}

/// A placed skillet owns its tool separately from its single ingredient slot.
/// The game adapter encodes the two optional component-bearing stacks as SNBT.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Skillet {
    pub tool: Option<String>,
    food: Option<Grill>,
    count: u32,
    input: Option<String>,
}

impl Skillet {
    pub fn insert(
        &mut self,
        raw: Stack,
        input: Option<String>,
        cooked: Stack,
        time: u32,
        fire_aspect: u32,
    ) -> bool {
        if self.food.is_some() || !(1..=64).contains(&raw.1) || raw.0.is_empty() {
            return false;
        }
        self.food = Some(Grill {
            raw: raw.0,
            cooked,
            total: skillet_ticks(time, fire_aspect),
            progress: 0,
        });
        self.count = raw.1;
        self.input = input;
        true
    }

    pub fn occupied(&self) -> bool {
        self.food.is_some()
    }

    pub fn take(&mut self) -> Option<(Stack, Option<String>)> {
        let raw = self.food.take()?.raw;
        Some((
            Stack(raw, std::mem::take(&mut self.count)),
            self.input.take(),
        ))
    }

    fn cook(&mut self, heat: bool) -> Option<Stack> {
        let food = self.food.as_mut()?;
        if !food.advance(heat) {
            return None;
        }
        let result = food.cooked.clone();
        if self.count > 1 {
            self.count -= 1;
            food.progress = 0;
        } else {
            self.take();
        }
        Some(result)
    }
}

// Older saves stored a zero- or one-element list with one unit per recipe.
fn read_skillet<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Skillet, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Current(Skillet),
        Legacy(Vec<Grill>),
    }
    match Saved::deserialize(d)? {
        Saved::Current(pan)
            if (pan.occupied() && (1..=64).contains(&pan.count))
                || (!pan.occupied() && pan.count == 0) =>
        {
            Ok(pan)
        }
        Saved::Legacy(mut items) if items.len() <= 1 => Ok(Skillet {
            count: items.len() as u32,
            food: items.pop(),
            ..Skillet::default()
        }),
        _ => Err(serde::de::Error::custom("invalid skillet slot")),
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub enum Station {
    Board(#[serde(deserialize_with = "board::read")] board::Board),
    Stove(stove::Stove),
    Skillet(#[serde(deserialize_with = "read_skillet")] Skillet),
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
            "farmersdelight:cutting_board" => Self::Board(board::Board::default()),
            "farmersdelight:stove" => Self::Stove(stove::Stove::default()),
            "farmersdelight:skillet" => Self::Skillet(Skillet::default()),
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
            Self::Board(s) => s.count() == 0,
            Self::Pot(p) => p.empty(),
            Self::Stove(g) => g.foods().next().is_none(),
            Self::Skillet(pan) => pan.tool.is_none() && !pan.occupied(),
        }
    }

    /// Recipe, percent cooked, and the serving container for a finished portion.
    pub fn status(&self) -> Option<(&str, u32, Option<&str>)> {
        let food = match self {
            Self::Pot(p) => return p.status(),
            Self::Stove(g) => g.foods().next()?,
            Self::Skillet(pan) => pan.food.as_ref()?,
            Self::Board(_) => return None,
        };
        Some((
            &food.cooked.0,
            food.progress.saturating_mul(100) / food.total.max(1),
            None,
        ))
    }

    pub fn work_status(&self) -> Option<String> {
        if let Self::Board(board) = self
            && board.carved()
        {
            return Some("farmersdelight:carved".into());
        }
        let (item, progress, container) = self.status()?;
        let value = format!("{item}|{progress}|{}", container.unwrap_or_default());
        kitchen_status(&value)?;
        Some(value)
    }

    pub fn progressing(&self) -> bool {
        match self {
            Self::Board(_) => false,
            Self::Pot(p) => p.progressing(),
            Self::Skillet(pan) => pan.food.as_ref().is_some_and(|s| s.progress > 0),
            Self::Stove(g) => g.foods().any(|s| s.progress > 0),
        }
    }

    pub fn display(&self) -> Vec<(String, u32)> {
        match self {
            Self::Board(board) => board
                .stored()
                .into_iter()
                .map(|(id, n, _)| (id.to_owned(), n))
                .collect(),
            Self::Pot(p) => p
                .slots()
                .into_iter()
                .flatten()
                .map(|s| (s.0, s.1))
                .collect(),
            Self::Skillet(pan) => pan
                .food
                .iter()
                .map(|s| (s.raw.clone(), pan.count))
                .collect(),
            Self::Stove(g) => g.display(),
        }
    }

    /// A heat source isn't an inventory. Losing it pauses the pot, never duplicates inputs.
    pub fn interact(
        &mut self,
        held: Option<&str>,
        cook: Option<(Stack, u32)>,
        roll: impl FnMut() -> f32,
    ) -> Option<Change> {
        let mut change = Change::default();
        match self {
            Self::Board(board) => {
                if let Some(hand) = held {
                    if board.insert(hand, 1, None, 64, false) == 0 {
                        return board.cut(hand, 0, roll);
                    }
                    change.sound = Some("farmersdelight:block.cutting_board.place_item");
                    change.consume = true;
                } else {
                    let (id, n, _) = board.stored()?;
                    change.sound = Some("farmersdelight:block.cutting_board.remove_item");
                    change.output.push(Stack(id.to_owned(), n));
                    *board = board::Board::default();
                }
            }
            Self::Pot(p) => p.interact(held, &mut change)?,
            Self::Skillet(pan) => {
                if let Some(raw) = held {
                    let (cooked, time) = cook?;
                    if !pan.insert(Stack(raw.into(), 1), None, cooked, time, 0) {
                        return None;
                    }
                    change.consume = true;
                    change.sound = Some("farmersdelight:block.skillet.add_food");
                } else {
                    change.output.push(pan.take()?.0);
                }
            }
            Self::Stove(g) => {
                let (cooked, total) = cook?;
                if !g.insert(held?, None, cooked, total) {
                    return None;
                }
                change.consume = true;
                change.sound = Some("minecraft:block.lantern.place");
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
            Self::Skillet(pan) => change.output.push(pan.cook(heat)?),
            Self::Stove(g) => {
                change
                    .output
                    .extend(g.tick(heat).map(|(food, _)| food.cooked));
                if change.output.is_empty() {
                    return None;
                }
            }
        }
        Some(change)
    }
}

/// Comparator output of a placed feast or pie. Pie bites count upward while
/// feast servings count downward, as in the JAR's block implementations.
pub fn portion_signal(block: &str, bites: Option<&str>, servings: Option<&str>) -> Option<i32> {
    if !block.starts_with("farmersdelight:") {
        return None;
    }
    if matches!(
        block,
        "farmersdelight:apple_pie"
            | "farmersdelight:chocolate_pie"
            | "farmersdelight:pumpkin_pie"
            | "farmersdelight:sweet_berry_cheesecake"
    ) {
        return Some(4 - bites?.parse::<i32>().ok()?);
    }
    if matches!(
        block,
        "farmersdelight:roast_chicken_block"
            | "farmersdelight:stuffed_pumpkin_block"
            | "farmersdelight:honey_glazed_ham_block"
            | "farmersdelight:shepherds_pie_block"
            | "farmersdelight:gleaming_salad_block"
            | "farmersdelight:rice_roll_medley_block"
    ) {
        return servings?.parse().ok();
    }
    None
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

/// `CropBlock.getGrowthSpeed` and its random-tick bound for rice panicles.
/// Entries are the nine positions under the crop, row-major, with the center at 4.
/// Each value is farmland moisture. `None` means a different block.
pub fn rice_panicle_tick_bound(
    age: u8,
    farmland: [Option<u8>; 9],
    horizontal_neighbor: bool,
    vertical_neighbor: bool,
    diagonal_neighbor: bool,
) -> Option<u8> {
    if age >= 3 {
        return None;
    }
    let mut speed = 1.0_f32;
    for (index, moisture) in farmland.into_iter().enumerate() {
        let contribution = moisture.map_or(0.0, |moisture| if moisture > 0 { 3.0 } else { 1.0 });
        speed += if index == 4 {
            contribution
        } else {
            contribution / 4.0
        };
    }
    if (horizontal_neighbor && vertical_neighbor) || diagonal_neighbor {
        speed /= 2.0;
    }
    Some((25.0 / speed) as u8 + 1)
}

/// RiceBlock and RicePaniclesBlock draw independently from [0, 4). A valid
/// target spends bone meal even if the new panicle is blocked or rolls zero.
/// Only an already ripe panicle rejects the click before either draw.
pub fn grow_rice(
    age: u8,
    upper: Option<u8>,
    on_panicle: bool,
    can_sprout: bool,
    mut roll: impl FnMut() -> u8,
) -> Option<(u8, Option<u8>)> {
    if upper == Some(3) {
        return None;
    }
    if !on_panicle {
        let next = age + 1 + roll();
        if next <= 3 {
            return Some((next, upper));
        }
        if upper.is_none() {
            return Some(if can_sprout {
                (3, Some(next - 4))
            } else {
                (age, None)
            });
        }
    }
    let top = upper?;
    Some((age, Some(top + (2 + roll()) / 3)))
}
