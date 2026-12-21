//! Just Enough Items for Horizon: an item list beside every container, recipes (R / left click)
//! and uses (U / right click) of any item, from vanilla, every other mod and the world's data
//! packs, JEI's search syntax, bookmarks (A), cheat mode and the "+" recipe transfer.
//!
//! The server half asks the server to send its client every recipe type (`datapack_sync`), so
//! recipes from other mods, data packs and `/reload` reach the viewer. The client half reads
//! them (`recipes_of_type` for every entry of the `minecraft:recipe_type` registry), indexes them
//! (`jei::index`), drives Horizon's item panel in JEI's classic look, and draws JEI's recipe
//! screen over the open container (`window`).
//!
//! Based on JEI by mezz (MIT). Horizon port by Nexus.

#[cfg(test)]
mod game_tests;
mod jei;
mod machines;
pub use machines::{MachineRecipe, supply_machines};
mod variants;
mod window;

use jei::index::RecipeIndex;
use jei::model::{Category, Id, Ingredient, Recipe as JeiRecipe, Shape, Source, Stack as JeiStack};
use jei::search::{Entry, Query};
use mod_api::{
    ClientHost, ClientPlayerLoggingInEvent, ClientPlayerLoggingOutEvent, ClientTickPostEvent,
    ConfigPath, DatapackSyncEvent, DrawContext, Flow, Hooks, ItemKey, ItemStack, ItemTooltipEvent,
    PanelEvent, PanelEventEvent, PanelStyle, RecipesReceivedEvent, Registrar, RegistrationContext,
    ScreenClosingEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderInventoryMobEffectsEvent, ScreenRenderPostEvent,
    ServerHost, SettingSpec, Stack, Text,
};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Mutex;
use window::{Hit, contains};

const MOD_ID: &str = "jei_horizon";
pub const BUILT: mod_api::__private::native::BuiltMod = mod_api::__private::native::BuiltMod {
    id: MOD_ID,
    version: env!("CARGO_PKG_VERSION"),
    side: mod_api::Side::Both,
};
/// Horizon's panel shows at most this many items.
const PANEL_MAX: usize = 8192;
/// A tag slot cycles through at most this many items.
const CYCLE_MAX: usize = 64;
const BOOKMARKS_FILE: &str = "bookmarks.txt";
const SLOT: f32 = 18.0;
/// The bookmark column on the left: top margin in GUI pixels.
const BOOKMARK_TOP: f32 = 22.0;
/// GLFW modifier bits.
const MOD_SHIFT: u32 = 0x1;
const MOD_CONTROL: u32 = 0x2;

// Vanilla GUI colours, as JEI uses them.
const BG: u32 = 0xFFC6_C6C6;
const EDGE_DARK: u32 = 0xFF55_5555;
const EDGE_LIGHT: u32 = 0xFFFF_FFFF;
const SLOT_BG: u32 = 0xFF8B_8B8B;
const SLOT_DARK: u32 = 0xFF37_3737;
const TEXT_GREY: u32 = 0xFF80_8080;
const HOVER: u32 = 0x80FF_FFFF;
const DIM: u32 = 0xC010_1010;
const NAV_BG: u32 = 0x3000_0000;
const NAV_TEXT: u32 = 0xFFFF_FFFF;

// ---------------------------------------------------------------- state

/// Everything built from the game once per world (and after each recipe sync).
struct Viewer {
    index: RecipeIndex,
    keys: HashMap<String, ItemKey>,
    /// Every item, in registry order, as JEI lists them.
    entries: Vec<Entry>,
    /// Indices into `entries` the panel shows now (the search's matches).
    shown: Vec<usize>,
}

/// A recipe page: the item, recipes (R) or uses (U), the category tab and the page in it.
#[derive(Clone, Debug, PartialEq)]
struct Page {
    focus: String,
    focus_comp: Option<String>,
    uses: bool,
    tab: usize,
    page: usize,
    category: Option<Category>,
}

/// A write the input hooks (read-only host) leave for the next client tick.
#[derive(Clone, Debug)]
enum Pending {
    Transfer {
        recipe: String,
        max: bool,
    },
    Give {
        item: String,
        components: Option<String>,
        count: u32,
    },
    UiClick,
}

#[derive(Default)]
struct State {
    machines: Option<Vec<MachineRecipe>>,
    viewer: Option<Viewer>,
    /// Rebuild on the next tick (joined a world, recipes arrived, `/reload`).
    rebuild: bool,
    search: String,
    /// Ctrl+O hides the item list.
    hidden: bool,
    /// Ctrl+O was pressed: send the panel again on the next tick.
    refresh_panel: bool,
    page: Option<Page>,
    history: Vec<Page>,
    bookmarks: Vec<String>,
    bookmarks_loaded: bool,
    /// The last frame's screen size, for hooks without a draw context.
    screen_size: [f32; 2],
    /// Whether the currently open screen is the Creative inventory (where Horizon hides `panel_items`).
    creative_screen: bool,
    /// Current page in the Creative-mode JEI item panel.
    creative_page: usize,
    /// Current page in the left-side bookmark list.
    bookmark_page: usize,
    /// Bottom-left bookmark toggle button state.
    bookmarks_hidden: bool,
    missing_recipes: HashSet<String>,
    has_crafting_grid: bool,
    has_3x3_grid: bool,
    last_screen_id: String,
    /// Creative-mode search box focus & cheat toggle.
    creative_search_focused: bool,
    creative_cheat: bool,
    /// Recently looked-up item ids and whether the history strip is open.
    lookup_history: Vec<String>,
    show_history: bool,
    /// Client ticks counted / 20: tag slots cycle on it, and clicks pick the item the slot
    /// showed. (No wall clock: `std::time` is unavailable in wasm.)
    seconds: f64,
    /// Actions that need write access, queued by read-only hooks for the next tick.
    pending: Vec<Pending>,
    /// Tooltip text the game built for items, for `#` searches.
    tooltips: HashMap<String, String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Runs `f` on the mod's state. Never blocks: a hook the game fires while this mod is inside
/// one of its own calls (re-entry) skips its work instead of freezing the game.
fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let mut guard = match STATE.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return None,
    };
    Some(f(guard.get_or_insert_with(State::default)))
}

/// An item's id (`minecraft:stick`).
#[cfg(not(test))]
fn item_id(host: &dyn ClientHost, key: ItemKey) -> String {
    key.id(host)
}
/// Only the game can build the backend `ItemKey::id` reads, so the fake game answers here.
#[cfg(test)]
fn item_id(_host: &dyn ClientHost, key: ItemKey) -> String {
    game_tests::id_of(key)
}

// ---------------------------------------------------------------- building

/// Every recipe type the game knows: vanilla's and other mods' machines.
fn recipe_types(host: &dyn mod_api::Host) -> Vec<String> {
    host.registry_entries("minecraft:recipe_type")
        .map(|ids| ids.iter().map(|i| i.to_string()).collect())
        .unwrap_or_default()
}

/// Reads every recipe the client has (vanilla's, other mods', and the server's when it sent
/// them), resolves the tags they use, and lists every item. None before the world is ready.
fn ing_one(id: &str) -> Ingredient {
    Ingredient {
        items: vec![Id::parse(id)],
        tags: vec![],
        variants: vec![],
    }
}

fn ing_tag(id: &str) -> Ingredient {
    Ingredient {
        items: vec![],
        tags: vec![Id::parse(id)],
        variants: vec![],
    }
}

fn potion_stack(item: &str, potion: &str) -> JeiStack {
    let pid = if potion.contains(':') {
        potion.to_string()
    } else {
        format!("minecraft:{potion}")
    };
    JeiStack {
        item: Id::parse(item),
        count: 1,
        components: Some(format!("[minecraft:potion_contents={{potion:\"{pid}\"}}]")),
    }
}

fn ing_potion(item: &str, potion: &str) -> Ingredient {
    Ingredient {
        items: vec![],
        tags: vec![],
        variants: vec![potion_stack(item, potion)],
    }
}

fn add_builtin_recipes(index: &mut RecipeIndex) {
    // Vanilla Fuels (Uses -> Smelting Fuel tab)
    let fuels: &[(&str, bool, u32)] = &[
        ("minecraft:lava_bucket", false, 20000),
        ("minecraft:coal_block", false, 16000),
        ("minecraft:dried_kelp_block", false, 4000),
        ("minecraft:blaze_rod", false, 2400),
        ("minecraft:coal", false, 1600),
        ("minecraft:charcoal", false, 1600),
        ("minecraft:logs", true, 300),
        ("minecraft:planks", true, 300),
        ("minecraft:wooden_slabs", true, 150),
        ("minecraft:saplings", true, 100),
        ("minecraft:stick", false, 100),
        ("minecraft:bamboo", false, 50),
        ("minecraft:kelp", false, 200),
    ];
    for (id, is_tag, ticks) in fuels {
        let slug = id.split(':').nth(1).unwrap_or(id);
        let ing = if *is_tag { ing_tag(id) } else { ing_one(id) };
        index.insert(JeiRecipe {
            id: Id::parse(&format!("jei_horizon:fuel_{slug}")),
            kind: Id::parse("jei_horizon:fuel"),
            category: Category::Fuel,
            shape: Shape::Single(ing),
            outputs: vec![],
            cook_ticks: Some(*ticks),
            experience: None,
            special: false,
            source: Source::Synced,
        });
    }

    // Vanilla Brewing Recipes (Brewing tab) with real potion_contents components
    let brew_chains: &[(&str, &str, &str, &str)] = &[
        ("awkward", "minecraft:nether_wart", "water", "awkward"),
        ("mundane_redstone", "minecraft:redstone", "water", "mundane"),
        (
            "mundane_glowstone",
            "minecraft:glowstone_dust",
            "water",
            "mundane",
        ),
        ("mundane_sugar", "minecraft:sugar", "water", "mundane"),
        (
            "mundane_rabbit",
            "minecraft:rabbit_foot",
            "water",
            "mundane",
        ),
        (
            "mundane_melon",
            "minecraft:glistering_melon_slice",
            "water",
            "mundane",
        ),
        ("mundane_spider", "minecraft:spider_eye", "water", "mundane"),
        ("mundane_magma", "minecraft:magma_cream", "water", "mundane"),
        (
            "mundane_blaze",
            "minecraft:blaze_powder",
            "water",
            "mundane",
        ),
        ("mundane_ghast", "minecraft:ghast_tear", "water", "mundane"),
        ("thick", "minecraft:glowstone_dust", "awkward", "thick"),
        (
            "weakness_water",
            "minecraft:fermented_spider_eye",
            "water",
            "weakness",
        ),
        (
            "long_weakness",
            "minecraft:redstone",
            "weakness",
            "long_weakness",
        ),
        ("swiftness", "minecraft:sugar", "awkward", "swiftness"),
        (
            "long_swiftness",
            "minecraft:redstone",
            "swiftness",
            "long_swiftness",
        ),
        (
            "strong_swiftness",
            "minecraft:glowstone_dust",
            "swiftness",
            "strong_swiftness",
        ),
        (
            "slowness_swift",
            "minecraft:fermented_spider_eye",
            "swiftness",
            "slowness",
        ),
        (
            "slowness_leap",
            "minecraft:fermented_spider_eye",
            "leaping",
            "slowness",
        ),
        (
            "long_slowness",
            "minecraft:redstone",
            "slowness",
            "long_slowness",
        ),
        (
            "strong_slowness",
            "minecraft:glowstone_dust",
            "slowness",
            "strong_slowness",
        ),
        ("leaping", "minecraft:rabbit_foot", "awkward", "leaping"),
        (
            "long_leaping",
            "minecraft:redstone",
            "leaping",
            "long_leaping",
        ),
        (
            "strong_leaping",
            "minecraft:glowstone_dust",
            "leaping",
            "strong_leaping",
        ),
        (
            "healing",
            "minecraft:glistering_melon_slice",
            "awkward",
            "healing",
        ),
        (
            "strong_healing",
            "minecraft:glowstone_dust",
            "healing",
            "strong_healing",
        ),
        (
            "harming_heal",
            "minecraft:fermented_spider_eye",
            "healing",
            "harming",
        ),
        (
            "harming_poison",
            "minecraft:fermented_spider_eye",
            "poison",
            "harming",
        ),
        (
            "strong_harming",
            "minecraft:glowstone_dust",
            "harming",
            "strong_harming",
        ),
        ("poison", "minecraft:spider_eye", "awkward", "poison"),
        ("long_poison", "minecraft:redstone", "poison", "long_poison"),
        (
            "strong_poison",
            "minecraft:glowstone_dust",
            "poison",
            "strong_poison",
        ),
        (
            "regeneration",
            "minecraft:ghast_tear",
            "awkward",
            "regeneration",
        ),
        (
            "long_regeneration",
            "minecraft:redstone",
            "regeneration",
            "long_regeneration",
        ),
        (
            "strong_regeneration",
            "minecraft:glowstone_dust",
            "regeneration",
            "strong_regeneration",
        ),
        ("strength", "minecraft:blaze_powder", "awkward", "strength"),
        (
            "long_strength",
            "minecraft:redstone",
            "strength",
            "long_strength",
        ),
        (
            "strong_strength",
            "minecraft:glowstone_dust",
            "strength",
            "strong_strength",
        ),
        (
            "fire_resistance",
            "minecraft:magma_cream",
            "awkward",
            "fire_resistance",
        ),
        (
            "long_fire_resistance",
            "minecraft:redstone",
            "fire_resistance",
            "long_fire_resistance",
        ),
        (
            "water_breathing",
            "minecraft:pufferfish",
            "awkward",
            "water_breathing",
        ),
        (
            "long_water_breathing",
            "minecraft:redstone",
            "water_breathing",
            "long_water_breathing",
        ),
        (
            "night_vision",
            "minecraft:golden_carrot",
            "awkward",
            "night_vision",
        ),
        (
            "long_night_vision",
            "minecraft:redstone",
            "night_vision",
            "long_night_vision",
        ),
        (
            "invisibility",
            "minecraft:fermented_spider_eye",
            "night_vision",
            "invisibility",
        ),
        (
            "long_invisibility",
            "minecraft:redstone",
            "invisibility",
            "long_invisibility",
        ),
        (
            "turtle_master",
            "minecraft:turtle_helmet",
            "awkward",
            "turtle_master",
        ),
        (
            "long_turtle_master",
            "minecraft:redstone",
            "turtle_master",
            "long_turtle_master",
        ),
        (
            "strong_turtle_master",
            "minecraft:glowstone_dust",
            "turtle_master",
            "strong_turtle_master",
        ),
        (
            "slow_falling",
            "minecraft:phantom_membrane",
            "awkward",
            "slow_falling",
        ),
        (
            "long_slow_falling",
            "minecraft:redstone",
            "slow_falling",
            "long_slow_falling",
        ),
        (
            "wind_charged",
            "minecraft:breeze_rod",
            "awkward",
            "wind_charged",
        ),
        ("weaving", "minecraft:cobweb", "awkward", "weaving"),
        ("oozing", "minecraft:slime_block", "awkward", "oozing"),
        ("infested", "minecraft:stone", "awkward", "infested"),
    ];
    for (slug, reagent, in_pot, out_pot) in brew_chains {
        let bottle = ing_potion("minecraft:potion", in_pot);
        index.insert(JeiRecipe {
            id: Id::parse(&format!("jei_horizon:brewing_{slug}")),
            kind: Id::parse("minecraft:brewing"),
            category: Category::Brewing,
            shape: Shape::Inputs(vec![
                ing_one(reagent),
                bottle.clone(),
                bottle.clone(),
                bottle,
            ]),
            outputs: vec![potion_stack("minecraft:potion", out_pot)],
            cook_ticks: Some(400),
            experience: None,
            special: false,
            source: Source::Synced,
        });
    }
    let all_potions: &[&str] = &[
        "water",
        "mundane",
        "thick",
        "awkward",
        "night_vision",
        "long_night_vision",
        "invisibility",
        "long_invisibility",
        "leaping",
        "long_leaping",
        "strong_leaping",
        "fire_resistance",
        "long_fire_resistance",
        "swiftness",
        "long_swiftness",
        "strong_swiftness",
        "slowness",
        "long_slowness",
        "strong_slowness",
        "turtle_master",
        "long_turtle_master",
        "strong_turtle_master",
        "water_breathing",
        "long_water_breathing",
        "healing",
        "strong_healing",
        "harming",
        "strong_harming",
        "poison",
        "long_poison",
        "strong_poison",
        "regeneration",
        "long_regeneration",
        "strong_regeneration",
        "strength",
        "long_strength",
        "strong_strength",
        "weakness",
        "long_weakness",
        "luck",
        "slow_falling",
        "long_slow_falling",
        "wind_charged",
        "weaving",
        "oozing",
        "infested",
    ];
    for pot in all_potions {
        let p_in = ing_potion("minecraft:potion", pot);
        index.insert(JeiRecipe {
            id: Id::parse(&format!("jei_horizon:brewing_splash_{pot}")),
            kind: Id::parse("minecraft:brewing"),
            category: Category::Brewing,
            shape: Shape::Inputs(vec![
                ing_one("minecraft:gunpowder"),
                p_in.clone(),
                p_in.clone(),
                p_in,
            ]),
            outputs: vec![potion_stack("minecraft:splash_potion", pot)],
            cook_ticks: Some(400),
            experience: None,
            special: false,
            source: Source::Synced,
        });
        let sp_in = ing_potion("minecraft:splash_potion", pot);
        index.insert(JeiRecipe {
            id: Id::parse(&format!("jei_horizon:brewing_lingering_{pot}")),
            kind: Id::parse("minecraft:brewing"),
            category: Category::Brewing,
            shape: Shape::Inputs(vec![
                ing_one("minecraft:dragon_breath"),
                sp_in.clone(),
                sp_in.clone(),
                sp_in,
            ]),
            outputs: vec![potion_stack("minecraft:lingering_potion", pot)],
            cook_ticks: Some(400),
            experience: None,
            special: false,
            source: Source::Synced,
        });
    }

    // Mob Drops & Chest Loot Tables (Recipes -> Loot / Drops tab)
    let loots: &[(&str, &str, &str, u32)] = &[
        (
            "zombie_flesh",
            "minecraft:zombie_head",
            "minecraft:rotten_flesh",
            2,
        ),
        (
            "drowned_flesh",
            "minecraft:trident",
            "minecraft:rotten_flesh",
            2,
        ),
        (
            "skeleton_bone",
            "minecraft:skeleton_skull",
            "minecraft:bone",
            2,
        ),
        ("skeleton_arrow", "minecraft:bow", "minecraft:arrow", 2),
        (
            "creeper_gunpowder",
            "minecraft:creeper_head",
            "minecraft:gunpowder",
            2,
        ),
        ("spider_string", "minecraft:cobweb", "minecraft:string", 2),
        (
            "spider_eye_drop",
            "minecraft:fermented_spider_eye",
            "minecraft:spider_eye",
            1,
        ),
        (
            "enderman_pearl",
            "minecraft:ender_eye",
            "minecraft:ender_pearl",
            1,
        ),
        (
            "blaze_rod_drop",
            "minecraft:brewing_stand",
            "minecraft:blaze_rod",
            1,
        ),
        (
            "ghast_tear_drop",
            "minecraft:fire_charge",
            "minecraft:ghast_tear",
            1,
        ),
        (
            "slime_ball_drop",
            "minecraft:slime_block",
            "minecraft:slime_ball",
            2,
        ),
        (
            "phantom_membrane_drop",
            "minecraft:elytra",
            "minecraft:phantom_membrane",
            1,
        ),
        (
            "wither_skull_drop",
            "minecraft:soul_sand",
            "minecraft:wither_skeleton_skull",
            1,
        ),
        (
            "shulker_shell_drop",
            "minecraft:shulker_box",
            "minecraft:shulker_shell",
            1,
        ),
        (
            "breeze_rod_drop",
            "minecraft:wind_charge",
            "minecraft:breeze_rod",
            2,
        ),
        (
            "dungeon_saddle",
            "minecraft:mossy_cobblestone",
            "minecraft:saddle",
            1,
        ),
        (
            "dungeon_nametag",
            "minecraft:mossy_cobblestone",
            "minecraft:name_tag",
            1,
        ),
        (
            "dungeon_egap",
            "minecraft:chest",
            "minecraft:enchanted_golden_apple",
            1,
        ),
        (
            "evoker_totem",
            "minecraft:emerald",
            "minecraft:totem_of_undying",
            1,
        ),
        (
            "elder_guardian_sponge",
            "minecraft:prismarine",
            "minecraft:wet_sponge",
            1,
        ),
        (
            "wither_star",
            "minecraft:wither_skeleton_skull",
            "minecraft:nether_star",
            1,
        ),
        (
            "dragon_egg",
            "minecraft:end_stone",
            "minecraft:dragon_egg",
            1,
        ),
        (
            "buried_heart",
            "minecraft:sand",
            "minecraft:heart_of_the_sea",
            1,
        ),
        (
            "bastion_upgrade",
            "minecraft:gilded_blackstone",
            "minecraft:netherite_upgrade_smithing_template",
            1,
        ),
    ];
    for (slug, src, drop, count) in loots {
        index.insert(JeiRecipe {
            id: Id::parse(&format!("jei_horizon:loot_{slug}")),
            kind: Id::parse("jei_horizon:loot_table"),
            category: Category::LootTable,
            shape: Shape::Single(ing_one(src)),
            outputs: vec![JeiStack::of(drop, *count)],
            cook_ticks: None,
            experience: None,
            special: false,
            source: Source::Synced,
        });
    }
}

fn build(
    host: &mut dyn ClientHost,
    tooltips: &HashMap<String, String>,
    machines: &[MachineRecipe],
) -> Option<Viewer> {
    let item_keys = host.item_keys();
    if item_keys.is_empty() {
        return None;
    }
    let types = recipe_types(&*host);
    let mut keys = HashMap::with_capacity(item_keys.len());
    let mut ids = Vec::with_capacity(item_keys.len());
    for key in item_keys {
        let id = item_id(&*host, key);
        if id == "minecraft:air" {
            continue;
        }
        keys.insert(id.clone(), key);
        ids.push((id, key));
    }

    let mut index = RecipeIndex::new();
    for kind in &types {
        for recipe in host.recipes_of_type(kind).iter() {
            if let Some(r) = convert(&*host, recipe) {
                index.insert(r);
            }
        }
    }

    // Tags: expand every tag a recipe names, through the game's own merged tags.
    let mut tag_names = BTreeSet::new();
    for r in index.all() {
        for ing in r.inputs() {
            tag_names.extend(ing.tags.iter().cloned());
        }
    }
    let mut tags = HashMap::new();
    for tag in tag_names {
        let json = format!("\"#{}\"", tag.0);
        if let Ok(Some(ing)) = host.recipe_ingredient(&json) {
            tags.insert(tag, ing.order.iter().map(|i| Id::parse(i)).collect());
        }
    }
    index.tags_mut().set_all(tags);
    machines::add(&mut index, machines, |id| keys.contains_key(id));
    add_builtin_recipes(&mut index);
    index.rebuild();

    let mut entries: Vec<Entry> = ids
        .iter()
        .map(|(id, key)| {
            let item = Id::parse(id);
            let name = host.hover_name(&ItemStack::of(*key));
            let tags = index.tags().tags_of(&item).to_vec();
            let tooltip = tooltips
                .get(id)
                .map(|t| vec![t.clone()])
                .unwrap_or_default();
            let mod_name = item.namespace().to_string();
            Entry::new(item, &name, &mod_name, tooltip, tags)
        })
        .collect();
    variants::expand_entries(host, &keys, &index, &mut entries);
    let shown = (0..entries.len()).collect();
    Some(Viewer {
        index,
        keys,
        entries,
        shown,
    })
}

/// One game recipe as the viewer's: read from its file (every vanilla format and the common
/// fields of other mods' types), falling back on the game's own typed parse.
fn convert(host: &dyn ClientHost, recipe: &mod_api::Recipe) -> Option<JeiRecipe> {
    let id = Id::parse(&recipe.id);
    let typed_outputs: Vec<JeiStack> = recipe
        .results
        .iter()
        .map(|s| JeiStack {
            item: Id::parse(&item_id(host, s.item())),
            count: s.count(),
            components: None,
        })
        .collect();
    match jei::parse::parse_value(&id, &recipe.json, Source::Synced) {
        Ok(mut r) => {
            if r.special {
                return None; // computed by code (armour dyeing...): no fixed result to show
            }
            if r.outputs.is_empty() {
                r.outputs = typed_outputs;
            }
            if r.inputs().iter().all(|i| i.is_empty()) && !recipe.ingredients.is_empty() {
                r.shape = Shape::Inputs(recipe.ingredients.iter().map(typed_ingredient).collect());
            }
            (!r.outputs.is_empty()).then_some(r)
        }
        Err(_) if !typed_outputs.is_empty() => Some(JeiRecipe {
            id,
            kind: Id::parse(&recipe.kind),
            category: Category::Modded(Id::parse(&recipe.kind)),
            shape: Shape::Inputs(recipe.ingredients.iter().map(typed_ingredient).collect()),
            outputs: typed_outputs,
            cook_ticks: recipe.cooking_time,
            experience: recipe.experience,
            special: false,
            source: Source::Synced,
        }),
        Err(_) => None,
    }
}

fn typed_ingredient(ing: &mod_api::Ingredient) -> Ingredient {
    Ingredient {
        items: ing.order.iter().map(|i| Id::parse(i)).collect(),
        tags: vec![],
        variants: vec![],
    }
}

// ---------------------------------------------------------------- item panel

fn item_tooltip_lines(
    host: &dyn ClientHost,
    stack: &ItemStack,
    extra_lines: &[String],
    mod_ns: &str,
) -> Vec<Text> {
    let is_ench_book = item_id(host, stack.item()) == "minecraft:enchanted_book";
    let mut lines: Vec<Text> = mod_api::ItemResource::of(stack)
        .tooltip(host, false, true)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|el| match el {
            mod_api::TooltipElement::Text(mut t, color) => {
                if color != u32::MAX {
                    let r = (color >> 24) & 0xFF;
                    let g = (color >> 16) & 0xFF;
                    let b = (color >> 8) & 0xFF;
                    t.style.color = Some(format!("#{r:02X}{g:02X}{b:02X}"));
                }
                Some(t)
            }
            _ => None,
        })
        .collect();
    if is_ench_book
        && let Some(first) = lines.first_mut()
        && first.style.color.is_none()
    {
        first.style.color = Some("aqua".to_string());
    }
    if lines.is_empty() {
        lines.push(Text::literal(host.hover_name(stack)));
        for block in extra_lines {
            for l in block.lines() {
                if !l.is_empty() {
                    lines.push(Text::literal(l.to_string()));
                }
            }
        }
    }
    let show_mod = host.setting_bool("show_mod_name").unwrap_or(true);
    let already_has_mod = lines.last().is_some_and(|t| plain(t).trim() == mod_ns);
    if show_mod && !already_has_mod {
        let mut mod_text = Text::literal(mod_ns.to_string());
        mod_text.style.color = Some("blue".to_string());
        mod_text.style.italic = Some(true);
        lines.push(mod_text);
    }
    lines
}

/// Sends the item list (filtered by the search), or an empty one when hidden (Ctrl+O).
fn show_items(host: &mut dyn ClientHost, state: &mut State) {
    let Some(v) = state.viewer.as_mut() else {
        return;
    };
    let query = Query::parse(&state.search);
    v.shown = (0..v.entries.len())
        .filter(|&i| v.keys.contains_key(&v.entries[i].id.0) && query.matches(&v.entries[i]))
        .take(PANEL_MAX)
        .collect();
    let items = if state.hidden {
        Vec::new()
    } else {
        v.shown
            .iter()
            .filter_map(|&i| {
                let e = &v.entries[i];
                v.keys.get(&e.id.0).map(|&item| Stack {
                    item,
                    count: 1,
                    components: e.components.clone(),
                })
            })
            .collect()
    };
    host.panel_items(MOD_ID, items);
}

// ---------------------------------------------------------------- recipe screen

/// The page's tabs: (category, its recipes), as JEI orders them.
fn groups<'a>(v: &'a Viewer, page: &Page) -> Vec<(Category, Vec<&'a JeiRecipe>)> {
    if let Some(cat) = &page.category {
        let list: Vec<&'a JeiRecipe> = v.index.all().filter(|r| &r.category == cat).collect();
        return if list.is_empty() {
            vec![]
        } else {
            vec![(cat.clone(), list)]
        };
    }
    let focus = Id::parse(&page.focus);
    let comp = page.focus_comp.as_deref();
    if page.uses {
        v.index.uses_of_variant(&focus, comp)
    } else {
        v.index.recipes_for_variant(&focus, comp)
    }
}

fn push_lookup_history(state: &mut State, item: &str) {
    state.lookup_history.retain(|x| x != item);
    state.lookup_history.insert(0, item.to_string());
    state.lookup_history.truncate(16);
}

/// R / U on an item: opens its recipes or uses, keeping the page it came from for Back.
/// Nothing opens for an item without any, as in JEI.
fn open(state: &mut State, item: &str, uses: bool) -> bool {
    open_variant(state, item, None, uses)
}

fn open_variant(state: &mut State, item: &str, comp: Option<String>, uses: bool) -> bool {
    let Some(v) = state.viewer.as_ref() else {
        return false;
    };
    let page = Page {
        focus: item.to_string(),
        focus_comp: comp,
        uses,
        tab: 0,
        page: 0,
        category: None,
    };
    if groups(v, &page).is_empty() {
        return false;
    }
    push_lookup_history(state, item);
    if let Some(prev) = state.page.take()
        && (prev.focus != page.focus
            || prev.focus_comp != page.focus_comp
            || prev.uses != page.uses
            || prev.category != page.category)
    {
        state.history.push(prev);
    }
    state.page = Some(page);
    true
}

fn open_category(state: &mut State, cat: Category) -> bool {
    let Some(v) = state.viewer.as_ref() else {
        return false;
    };
    let page = Page {
        focus: String::new(),
        focus_comp: None,
        uses: false,
        tab: 0,
        page: 0,
        category: Some(cat),
    };
    if groups(v, &page).is_empty() {
        return false;
    }
    if let Some(prev) = state.page.take()
        && prev.category != page.category
    {
        state.history.push(prev);
    }
    state.page = Some(page);
    true
}

fn back(state: &mut State) {
    state.page = state.history.pop();
}

fn close(state: &mut State) {
    state.page = None;
    state.history.clear();
}

/// Everything about the open page this frame: window, geometry, tab list.
struct PageView<'a> {
    win: window::Rect,
    groups: Vec<(Category, Vec<&'a JeiRecipe>)>,
    geometry: window::Geometry,
}

fn page_view<'a>(
    v: &'a Viewer,
    page: &Page,
    container: window::Rect,
    screen_h: f32,
) -> Option<PageView<'a>> {
    let groups = groups(v, page);
    let (_, list) = groups.get(page.tab.min(groups.len().checked_sub(1)?))?;
    let win = window::window_sized(container, screen_h);
    let geometry = window::geometry(win, groups.len(), list, page.page);
    Some(PageView {
        win,
        groups,
        geometry,
    })
}

/// The item (with optional variant components) a slot shows now.
fn slot_stack(v: &Viewer, ing: &Ingredient, seconds: f64) -> Option<JeiStack> {
    if !ing.variants.is_empty() {
        let alts = &ing.variants[..ing.variants.len().min(CYCLE_MAX)];
        return alts.get(window::cycle(seconds, alts.len())).cloned();
    }
    let alts = v.index.expand(ing);
    let alts = &alts[..alts.len().min(CYCLE_MAX)];
    alts.get(window::cycle(seconds, alts.len()))
        .cloned()
        .map(|item| JeiStack {
            item,
            count: 1,
            components: None,
        })
}

fn slot_item(v: &Viewer, ing: &Ingredient, seconds: f64) -> Option<Id> {
    slot_stack(v, ing, seconds).map(|s| s.item)
}

fn resolve_jei_stack(host: &dyn ClientHost, v: &Viewer, st: &JeiStack) -> Option<ItemStack> {
    let &key = v.keys.get(&st.item.0)?;
    if let Some(comp) = &st.components {
        if let Some(entry) = v
            .entries
            .iter()
            .find(|e| e.id == st.item && e.components == *comp)
            && let Some(es) = &entry.stack
        {
            return Some(es.clone());
        }
        let snbt = format!("{{id:\"{}\",count:1,components:{}}}", st.item.0, comp);
        if let Some(parsed) = host.item_from_snbt(&snbt) {
            return Some(parsed);
        }
    }
    Some(ItemStack::of(key))
}

/// The item under the pointer on the recipe screen, if any.
fn hovered_item(
    v: &Viewer,
    page: &Page,
    pv: &PageView<'_>,
    mouse: [f32; 2],
    seconds: f64,
) -> Option<Id> {
    let list = &pv.groups[page.tab.min(pv.groups.len() - 1)].1;
    match window::hit(pv.win, &pv.geometry, mouse, false) {
        Hit::Input { recipe, input } => slot_item(v, list[recipe].inputs()[input], seconds),
        Hit::Output { recipe, output } => list[recipe].outputs.get(output).map(|s| s.item.clone()),
        Hit::Tab(i) => pv.groups.get(i).and_then(|(c, l)| {
            c.catalyst()
                .or_else(|| l.first()?.outputs.first().map(|s| s.item.clone()))
        }),
        _ => None,
    }
}

/// JEI's line under a recipe: experience and cooking time.
fn note(r: &JeiRecipe) -> String {
    let time = r.cook_ticks.map(|t| {
        if t % 20 == 0 {
            format!("{}s", t / 20)
        } else {
            format!("{:.1}s", t as f32 / 20.0)
        }
    });
    let summary = match (r.experience, time) {
        (Some(xp), Some(t)) => format!("{xp} XP  {t}"),
        (None, Some(t)) => t,
        (Some(xp), None) => format!("{xp} XP"),
        (None, None) => String::new(),
    };
    match &r.source {
        Source::Machine(details) if !details.is_empty() => format!("{summary} {details}"),
        _ => summary,
    }
}

fn nine_slice(
    draw: &mut dyn DrawContext,
    sprite: &str,
    tex_w: f32,
    tex_h: f32,
    border: f32,
    r: window::Rect,
) -> bool {
    let [x, y, w, h] = r;
    if w <= 0.0 || h <= 0.0 {
        return false;
    }
    let bx = border.min(w / 2.0);
    let by = border.min(h / 2.0);
    let sbx = border.min(tex_w / 2.0);
    let sby = border.min(tex_h / 2.0);
    let scw = (tex_w - 2.0 * sbx).max(0.0);
    let sch = (tex_h - 2.0 * sby).max(0.0);
    let cw = (w - 2.0 * bx).max(0.0);
    let ch = (h - 2.0 * by).max(0.0);

    if !draw.sprite(sprite, [0.0, 0.0, sbx, sby], [x, y, bx, by], None) {
        return false;
    }
    draw.sprite(
        sprite,
        [tex_w - sbx, 0.0, sbx, sby],
        [x + w - bx, y, bx, by],
        None,
    );
    draw.sprite(
        sprite,
        [0.0, tex_h - sby, sbx, sby],
        [x, y + h - by, bx, by],
        None,
    );
    draw.sprite(
        sprite,
        [tex_w - sbx, tex_h - sby, sbx, sby],
        [x + w - bx, y + h - by, bx, by],
        None,
    );
    if cw > 0.0 {
        draw.sprite(sprite, [sbx, 0.0, scw, sby], [x + bx, y, cw, by], None);
        draw.sprite(
            sprite,
            [sbx, tex_h - sby, scw, sby],
            [x + bx, y + h - by, cw, by],
            None,
        );
    }
    if ch > 0.0 {
        draw.sprite(sprite, [0.0, sby, sbx, sch], [x, y + by, bx, ch], None);
        draw.sprite(
            sprite,
            [tex_w - sbx, sby, sbx, sch],
            [x + w - bx, y + by, bx, ch],
            None,
        );
    }
    if cw > 0.0 && ch > 0.0 {
        draw.sprite(sprite, [sbx, sby, scw, sch], [x + bx, y + by, cw, ch], None);
    }
    true
}

fn panel_box(draw: &mut dyn DrawContext, r: window::Rect) {
    if nine_slice(
        draw,
        "jei_horizon:gui/gui_background_v2",
        64.0,
        64.0,
        16.0,
        r,
    ) {
        return;
    }
    draw.fill([r[0], r[1], r[2], r[3]], EDGE_DARK);
    draw.fill([r[0], r[1], r[2] - 1.0, r[3] - 1.0], EDGE_LIGHT);
    draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], BG);
}

fn slot_box(draw: &mut dyn DrawContext, x: f32, y: f32) {
    if draw.sprite(
        "jei_horizon:gui/slot",
        [0.0, 0.0, SLOT, SLOT],
        [x, y, SLOT, SLOT],
        None,
    ) {
        return;
    }
    draw.fill([x, y, SLOT, SLOT], EDGE_LIGHT);
    draw.fill([x, y, SLOT - 1.0, SLOT - 1.0], SLOT_DARK);
    draw.fill([x + 1.0, y + 1.0, SLOT - 2.0, SLOT - 2.0], SLOT_BG);
}

fn button(draw: &mut dyn DrawContext, r: window::Rect, label: &str, hot: bool) {
    let sprite = if hot {
        "jei_horizon:gui/button_highlight_v2"
    } else {
        "jei_horizon:gui/button_enabled_v2"
    };
    if !nine_slice(draw, sprite, 20.0, 20.0, 6.0, r) {
        draw.fill(r, if hot { 0xFF7F_89BF } else { 0xFF6F_6F6F });
        draw.fill([r[0], r[1], r[2], 1.0], 0xFFAA_AAAA);
    }
    let w = draw.text_width(label);
    draw.text(
        label,
        [r[0] + (r[2] - w) / 2.0, r[1] + 2.0],
        0xFFFF_FFFF,
        true,
    );
}

fn button_icon(
    draw: &mut dyn DrawContext,
    r: window::Rect,
    icon: &str,
    icon_size: [f32; 2],
    fallback_label: &str,
    hot: bool,
) {
    button_icon_state(draw, r, icon, icon_size, fallback_label, hot, true);
}

fn button_icon_state(
    draw: &mut dyn DrawContext,
    r: window::Rect,
    icon: &str,
    icon_size: [f32; 2],
    fallback_label: &str,
    hot: bool,
    enabled: bool,
) {
    let sprite = if !enabled {
        "jei_horizon:gui/button_disabled_v2"
    } else if hot {
        "jei_horizon:gui/button_highlight_v2"
    } else {
        "jei_horizon:gui/button_enabled_v2"
    };
    if nine_slice(draw, sprite, 20.0, 20.0, 6.0, r) {
        let dw = icon_size[0].min(r[2] - 2.0);
        let dh = icon_size[1].min(r[3] - 2.0);
        let dx = r[0] + (r[2] - dw) / 2.0;
        let dy = r[1] + (r[3] - dh) / 2.0;
        let tint = (!enabled).then_some(0xFF90_9090);
        if draw.sprite(
            icon,
            [0.0, 0.0, icon_size[0], icon_size[1]],
            [dx, dy, dw, dh],
            tint,
        ) {
            return;
        }
    }
    button(draw, r, fallback_label, hot && enabled);
}

/// A right-pointing arrow made of filled rows, like JEI's recipe arrow.
fn arrow(draw: &mut dyn DrawContext, x: f32, y: f32) {
    if draw.sprite(
        "jei_horizon:gui/recipe_arrow",
        [0.0, 0.0, 22.0, 16.0],
        [x, y, 22.0, 16.0],
        None,
    ) {
        return;
    }
    draw.fill([x, y + 6.0, 14.0, 4.0], SLOT_BG);
    for i in 0..8 {
        let h = 16.0 - 2.0 * i as f32;
        draw.fill([x + 14.0 + i as f32, y + i as f32, 1.0, h], SLOT_BG);
    }
}

/// Draws JEI's recipe screen for the open page.
#[allow(clippy::too_many_arguments)] // one call site; a struct would only rename them
#[derive(Clone, Copy, PartialEq, Eq)]
enum TransferBlock {
    NoGrid,
    LargerGrid,
    MissingIngredients,
}

impl TransferBlock {
    fn label(self) -> &'static str {
        match self {
            Self::NoGrid => "No crafting grid",
            Self::LargerGrid => "Requires 3x3 crafting grid",
            Self::MissingIngredients => "Missing Ingredients",
        }
    }
}

fn recipe_needs_large_grid(r: &JeiRecipe) -> bool {
    match &r.shape {
        Shape::Shaped {
            width,
            height,
            cells,
        } => {
            *width > 2
                || *height > 2
                || cells.iter().enumerate().any(|(i, cell)| {
                    cell.is_some()
                        && ((i % ((*width).max(1) as usize)) >= 2
                            || (i / ((*width).max(1) as usize)) >= 2)
                })
        }
        Shape::Shapeless(v) => v.len() > 4,
        _ => false,
    }
}

fn transfer_block_reason(
    state: &State,
    creative_screen: bool,
    r: &JeiRecipe,
) -> Option<TransferBlock> {
    if creative_screen || !state.has_crafting_grid {
        return Some(TransferBlock::NoGrid);
    }
    if state.missing_recipes.contains(&r.id.0) {
        return Some(TransferBlock::MissingIngredients);
    }
    if !state.has_3x3_grid && recipe_needs_large_grid(r) {
        return Some(TransferBlock::LargerGrid);
    }
    None
}

fn draw_page(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    state: &State,
    v: &Viewer,
    page: &Page,
    pv: &PageView<'_>,
    mouse: [f32; 2],
    seconds: f64,
    has_back: bool,
    creative_screen: bool,
) {
    let [sw, sh] = draw.size();
    draw.fill([0.0, 0.0, sw, sh], DIM);
    let win = pv.win;
    let tab = page.tab.min(pv.groups.len() - 1);
    let draw_tab = |draw: &mut dyn DrawContext, i: usize, r: window::Rect, selected: bool| {
        let (cat, list) = &pv.groups[i];
        let sprite = if selected {
            "jei_horizon:gui/tab_selected"
        } else {
            "jei_horizon:gui/tab_unselected"
        };
        if !draw.sprite(sprite, [0.0, 0.0, 24.0, 24.0], r, None) {
            panel_box(draw, r);
        }
        let icon = cat.catalyst().or_else(|| {
            list.first()
                .and_then(|r| r.outputs.first())
                .map(|s| s.item.clone())
        });
        if let Some(k) = icon.and_then(|i| v.keys.get(&i.0).copied()) {
            let dy = if selected { 4.0 } else { 5.0 };
            draw.item(k, [r[0] + 4.0, r[1] + dy], 16.0);
        }
    };
    // Unselected tabs sit behind the window border; the selected tab overlaps and erases it.
    for (i, &r) in pv.geometry.tabs.iter().enumerate() {
        if i != tab {
            draw_tab(draw, i, r, false);
        }
    }
    panel_box(draw, win);
    if let Some(&r) = pv.geometry.tabs.get(tab) {
        draw_tab(draw, tab, r, true);
    }
    let (cat, list) = &pv.groups[tab];
    let g = &pv.geometry;
    // Row 1: Category bar (< Title >)
    draw.fill(
        [
            g.cat_prev[0] + g.cat_prev[2],
            g.cat_prev[1],
            g.cat_next[0] - (g.cat_prev[0] + g.cat_prev[2]),
            g.cat_prev[3],
        ],
        NAV_BG,
    );
    let multi_cat = pv.groups.len() > 1;
    button_icon_state(
        draw,
        g.cat_prev,
        "jei_horizon:gui/icons/arrow_previous_v2",
        [9.0, 7.0],
        "<",
        contains(g.cat_prev, mouse),
        multi_cat,
    );
    button_icon_state(
        draw,
        g.cat_next,
        "jei_horizon:gui/icons/arrow_next_v2",
        [9.0, 7.0],
        ">",
        contains(g.cat_next, mouse),
        multi_cat,
    );
    let title = cat.title();
    let tw = draw.text_width(&title);
    draw.text(
        &title,
        [
            (g.cat_prev[0] + g.cat_prev[2] + g.cat_next[0] - tw) / 2.0,
            g.cat_prev[1] + 3.0,
        ],
        NAV_TEXT,
        true,
    );
    if has_back {
        button_icon(
            draw,
            g.back,
            "jei_horizon:gui/icons/history_button_enabled",
            [16.0, 16.0],
            "\u{2190}",
            contains(g.back, mouse),
        );
    }
    // Row 2: Page bar (< 1/N >)
    draw.fill(
        [
            g.prev[0] + g.prev[2],
            g.prev[1],
            g.next[0] - (g.prev[0] + g.prev[2]),
            g.prev[3],
        ],
        NAV_BG,
    );
    let multi_page = g.pages > 1;
    button_icon_state(
        draw,
        g.prev,
        "jei_horizon:gui/icons/arrow_previous_v2",
        [9.0, 7.0],
        "<",
        contains(g.prev, mouse),
        multi_page,
    );
    button_icon_state(
        draw,
        g.next,
        "jei_horizon:gui/icons/arrow_next_v2",
        [9.0, 7.0],
        ">",
        contains(g.next, mouse),
        multi_page,
    );
    let label = format!("{}/{}", page.page.min(g.pages - 1) + 1, g.pages);
    let w = draw.text_width(&label);
    draw.text(
        &label,
        [
            (g.prev[0] + g.prev[2] + g.next[0] - w) / 2.0,
            g.prev[1] + 3.0,
        ],
        NAV_TEXT,
        true,
    );
    for pl in &g.placed {
        let r = list[pl.index];
        let [ox, oy] = pl.origin;
        for s in &pl.layout.slots {
            slot_box(draw, ox + s[0], oy + s[1]);
        }
        if pl.layout.outputs.len() == 1 {
            let out = pl.layout.outputs[0];
            draw.sprite(
                "jei_horizon:gui/output_slot",
                [0.0, 0.0, 26.0, 26.0],
                [ox + out[0] - 4.0, oy + out[1] - 4.0, 26.0, 26.0],
                None,
            );
        }
        if r.category == Category::Fuel {
            draw.sprite(
                "jei_horizon:gui/icons/flame",
                [0.0, 0.0, 14.0, 14.0],
                [ox + 28.0, oy + 17.0, 14.0, 14.0],
                None,
            );
            if let Some(ticks) = r.cook_ticks {
                let items = (ticks as f32 / 200.0 * 10.0).round() / 10.0;
                draw.text(
                    &format!("Smelts {items} items"),
                    [ox + 46.0, oy + 20.0],
                    TEXT_GREY,
                    false,
                );
            }
        }
        if r.category == Category::Brewing {
            draw.sprite(
                "jei_horizon:gui/brewing_stand_bubbles",
                [0.0, 0.0, 11.0, 28.0],
                [ox + 2.0, oy + 2.0, 11.0, 28.0],
                None,
            );
            draw.sprite(
                "jei_horizon:gui/brewing_stand_blaze_heat",
                [0.0, 0.0, 18.0, 4.0],
                [ox + 16.0, oy + 29.0, 18.0, 4.0],
                None,
            );
            draw.sprite(
                "jei_horizon:gui/brewing_stand_arrow",
                [0.0, 0.0, 7.0, 27.0],
                [ox + 60.0, oy + 2.0, 7.0, 27.0],
                None,
            );
        }
        if matches!(
            r.category,
            Category::Smelting | Category::Blasting | Category::Smoking | Category::Campfire
        ) {
            slot_box(draw, ox, oy + 36.0);
            draw.sprite(
                "jei_horizon:gui/icons/flame",
                [0.0, 0.0, 14.0, 14.0],
                [ox + 1.0, oy + 20.0, 14.0, 14.0],
                None,
            );
        }
        for (ing, at) in r.inputs().into_iter().zip(&pl.layout.inputs) {
            if let Some(jst) = slot_stack(v, ing, seconds)
                && let Some(st) = resolve_jei_stack(host, v, &jst)
            {
                draw.gui_draw_item_with(&st, [ox + at[0] + 1.0, oy + at[1] + 1.0], None);
            }
        }
        for (out, at) in r.outputs.iter().zip(&pl.layout.outputs) {
            if let Some(st) = resolve_jei_stack(host, v, out) {
                let count = (out.count > 1).then(|| out.count.to_string());
                draw.gui_draw_item_with(
                    &st,
                    [ox + at[0] + 1.0, oy + at[1] + 1.0],
                    count.as_deref(),
                );
            }
        }
        if !matches!(r.category, Category::Brewing | Category::Fuel) {
            arrow(draw, ox + pl.layout.arrow[0], oy + pl.layout.arrow[1]);
        }
        if pl.layout.shapeless
            && !draw.sprite(
                "jei_horizon:gui/icons/shapeless_icon_v2",
                [0.0, 0.0, 32.0, 32.0],
                [ox + pl.layout.size[0] - 10.0, oy, 9.0, 9.0],
                None,
            )
        {
            draw.text(
                "~",
                [ox + pl.layout.size[0] - 6.0, oy - 1.0],
                TEXT_GREY,
                false,
            );
        }
        let n = note(r);
        if !n.is_empty() {
            draw.text(&n, [ox, oy + pl.layout.size[1] + 2.0], TEXT_GREY, false);
        }
        if let Some(p) = pl.plus {
            let blocked = transfer_block_reason(state, creative_screen, r).is_some();
            button_icon_state(
                draw,
                p,
                "jei_horizon:gui/icons/recipe_transfer",
                [7.0, 7.0],
                "+",
                contains(p, mouse) && !blocked,
                !blocked,
            );
            if blocked {
                draw.fill(p, 0x70FF_2222);
            }
        }
    }
    // Hover highlight and tooltip, with the recipe's mod like JEI's "Recipe by".
    match window::hit(win, g, mouse, has_back) {
        Hit::Input { recipe, input } => {
            let pl = g.placed.iter().find(|p| p.index == recipe).unwrap();
            let at = pl.layout.inputs[input];
            hover_stack(
                host,
                draw,
                v,
                [pl.origin[0] + at[0], pl.origin[1] + at[1]],
                slot_stack(v, list[recipe].inputs()[input], seconds),
                None,
                mouse,
            );
        }
        Hit::Output { recipe, output } => {
            let pl = g.placed.iter().find(|p| p.index == recipe).unwrap();
            let at = pl.layout.outputs[output];
            let by = format!("Recipe by: {}", list[recipe].id.namespace());
            hover_stack(
                host,
                draw,
                v,
                [pl.origin[0] + at[0], pl.origin[1] + at[1]],
                list[recipe].outputs.get(output).cloned(),
                Some(by),
                mouse,
            );
        }
        Hit::Plus(i) => {
            let msg = list
                .get(i)
                .and_then(|r| transfer_block_reason(state, creative_screen, r))
                .map(|b| b.label())
                .unwrap_or("Move Items");
            let _ = draw.gui_tooltip(&[Text::literal(msg)], mouse);
        }
        Hit::Tab(i) => {
            let _ = draw.gui_tooltip(&[Text::literal(pv.groups[i].0.title())], mouse);
        }
        Hit::CatTitle => {
            let _ = draw.gui_tooltip(&[Text::literal("CLICK to show all recipes.")], mouse);
        }
        _ => {}
    }
}

fn hover_stack(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    v: &Viewer,
    at: [f32; 2],
    jst: Option<JeiStack>,
    extra: Option<String>,
    mouse: [f32; 2],
) {
    draw.fill([at[0] + 1.0, at[1] + 1.0, 16.0, 16.0], HOVER);
    let Some(jst) = jst else { return };
    let Some(st) = resolve_jei_stack(host, v, &jst) else {
        return;
    };
    let mut lines = item_tooltip_lines(host, &st, &[], jst.item.namespace());
    if let Some(e) = extra
        && host.setting_bool("show_recipe_by").unwrap_or(true)
    {
        let mut by_text = Text::literal(e);
        by_text.style.color = Some("gray".to_string());
        let insert_at = lines.len().saturating_sub(1);
        lines.insert(insert_at, by_text);
    }
    let _ = draw.gui_tooltip(&lines, mouse);
}

// ---------------------------------------------------------------- bookmarks

fn load_bookmarks(host: &dyn ClientHost, state: &mut State) {
    if state.bookmarks_loaded {
        return;
    }
    state.bookmarks_loaded = true;
    let Ok(path) = ConfigPath::new(BOOKMARKS_FILE) else {
        return;
    };
    if let Ok(bytes) = host.data_files().read(&path) {
        state.bookmarks = String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
    }
}

fn toggle_bookmark(host: &dyn ClientHost, state: &mut State, item: &str) {
    load_bookmarks(host, state);
    match state.bookmarks.iter().position(|b| b == item) {
        Some(i) => {
            state.bookmarks.remove(i);
        }
        None => state.bookmarks.push(item.to_string()),
    }
    if let Ok(path) = ConfigPath::new(BOOKMARKS_FILE) {
        let _ = host.data_files().write(
            &path,
            state
                .bookmarks
                .join(
                    "
",
                )
                .as_bytes(),
        );
    }
}

/// Leave room for the bookmark and history buttons on every page.
fn bookmark_rows_ui(screen_height: f32) -> usize {
    (((screen_height - BOOKMARK_TOP - 28.0).max(SLOT) / SLOT)
        .floor()
        .max(1.0)) as usize
}

fn bookmark_toggle_rect(screen_height: f32) -> window::Rect {
    [6.0, (screen_height - 26.0).max(BOOKMARK_TOP), 20.0, 20.0]
}

fn history_toggle_rect(screen_height: f32) -> window::Rect {
    [28.0, (screen_height - 26.0).max(BOOKMARK_TOP), 20.0, 20.0]
}

fn bookmark_cols(container_left: f32) -> usize {
    (((container_left - 8.0).max(0.0) / SLOT).floor().max(0.0) as usize).min(8)
}

fn bookmark_at(
    state: &State,
    screen_height: f32,
    mouse: [f32; 2],
    container_left: f32,
) -> Option<String> {
    if state.bookmarks_hidden {
        return None;
    }
    let rows = bookmark_rows_ui(screen_height);
    if mouse[0] < 2.0 || mouse[1] < BOOKMARK_TOP {
        return None;
    }
    let col = ((mouse[0] - 2.0) / SLOT) as usize;
    let row = ((mouse[1] - BOOKMARK_TOP) / SLOT) as usize;
    let cols = bookmark_cols(container_left);
    if row >= rows || col >= cols {
        return None;
    }
    let per_page = cols * rows;
    let pages = state.bookmarks.len().div_ceil(per_page).max(1);
    let page = state.bookmark_page.min(pages - 1);
    state
        .bookmarks
        .get(page * per_page + row * cols + col)
        .cloned()
}

fn draw_bookmarks(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    state: &State,
    v: &Viewer,
    container_left: f32,
    mouse: [f32; 2],
) {
    let sh = draw.size()[1];
    let toggle_r = bookmark_toggle_rect(sh);
    if container_left >= 30.0 {
        let icon = if state.bookmarks_hidden {
            "jei_horizon:gui/icons/bookmark_button_disabled"
        } else {
            "jei_horizon:gui/icons/bookmark_button_enabled"
        };
        button_icon(
            draw,
            toggle_r,
            icon,
            [16.0, 16.0],
            "B",
            contains(toggle_r, mouse),
        );
    }
    let hist_r = history_toggle_rect(sh);
    if container_left >= 52.0 {
        let icon = if state.show_history {
            "jei_horizon:gui/icons/history_button_enabled"
        } else {
            "jei_horizon:gui/icons/history_button_disabled"
        };
        button_icon(
            draw,
            hist_r,
            icon,
            [16.0, 16.0],
            "H",
            contains(hist_r, mouse),
        );
    }
    if state.show_history && !state.lookup_history.is_empty() && container_left >= 30.0 {
        let hy = (sh - 46.0).max(BOOKMARK_TOP);
        let max_hist = ((container_left - 8.0) / SLOT).floor().max(0.0) as usize;
        for (i, id) in state.lookup_history.iter().take(max_hist).enumerate() {
            let hx = 6.0 + i as f32 * SLOT;
            let Some(&key) = v.keys.get(id) else { continue };
            if contains([hx, hy, SLOT, SLOT], mouse) {
                draw.fill([hx, hy, SLOT, SLOT], HOVER);
            }
            draw.item(key, [hx + 1.0, hy + 1.0], 16.0);
        }
    }
    if state.bookmarks_hidden {
        return;
    }
    let cols = bookmark_cols(container_left);
    let rows = bookmark_rows_ui(sh);
    if cols == 0 || state.bookmarks.is_empty() {
        return;
    }
    let per_page = (cols * rows).max(1);
    let pages = state.bookmarks.len().div_ceil(per_page).max(1);
    let page = state.bookmark_page.min(pages - 1);
    let header_w = (cols as f32 * SLOT).max(60.0).min(container_left - 8.0);
    if header_w >= 40.0 {
        let prev = [4.0, 4.0, 16.0, 16.0];
        let next = [4.0 + header_w - 16.0, 4.0, 16.0, 16.0];
        button_icon_state(
            draw,
            prev,
            "jei_horizon:gui/icons/arrow_previous_v2",
            [9.0, 7.0],
            "<",
            contains(prev, mouse),
            pages > 1,
        );
        button_icon_state(
            draw,
            next,
            "jei_horizon:gui/icons/arrow_next_v2",
            [9.0, 7.0],
            ">",
            contains(next, mouse),
            pages > 1,
        );
        let label = format!("{}/{}", page + 1, pages);
        let lw = draw.text_width(&label);
        draw.text(&label, [4.0 + (header_w - lw) / 2.0, 8.0], NAV_TEXT, true);
    }
    let start = page * per_page;
    let end = (start + per_page).min(state.bookmarks.len());
    let mut hovered_bm: Option<&str> = None;
    for (n, id) in state.bookmarks[start..end].iter().enumerate() {
        let row = n / cols;
        let col = n % cols;
        let x = 2.0 + col as f32 * SLOT;
        if x + SLOT > container_left {
            break;
        }
        let y = BOOKMARK_TOP + row as f32 * SLOT;
        let Some(&key) = v.keys.get(id) else { continue };
        if contains([x, y, SLOT, SLOT], mouse) {
            draw.fill([x, y, SLOT, SLOT], HOVER);
            hovered_bm = Some(id.as_str());
        }
        draw.item(key, [x + 1.0, y + 1.0], 16.0);
    }
    if let Some(id) = hovered_bm
        && let Some(&key) = v.keys.get(id)
    {
        let mut lines = vec![Text::literal(host.hover_name(&ItemStack::of(key)))];
        if host.setting_bool("show_mod_name").unwrap_or(true) {
            lines.push(Text::literal(Id::parse(id).namespace().to_string()));
        }
        let _ = draw.gui_tooltip(&lines, mouse);
    }
}

struct CreativePanel {
    rect: window::Rect,
    prev: window::Rect,
    next: window::Rect,
    grid_x: f32,
    grid_y: f32,
    cols: usize,
    rows: usize,
    per_page: usize,
    pages: usize,
    page: usize,
}

fn creative_panel_layout(
    container: window::Rect,
    screen: [f32; 2],
    total_items: usize,
    page: usize,
) -> Option<CreativePanel> {
    let min_x = container[0] + container[2] + 6.0;
    let avail_w = (screen[0] - min_x - 6.0).floor();
    if avail_w < SLOT + 8.0 || screen[1] < 64.0 {
        return None;
    }
    let cols = ((avail_w - 8.0) / SLOT).floor().max(1.0) as usize;
    let panel_w = cols as f32 * SLOT + 8.0;
    let panel_x = screen[0] - panel_w - 6.0;
    let top_y = 6.0;
    let header_h = 18.0;
    let grid_y = top_y + header_h + 2.0;
    let footer_h = 24.0;
    let rows = ((screen[1] - grid_y - footer_h - 6.0) / SLOT)
        .floor()
        .max(1.0) as usize;
    let per_page = (cols * rows).max(1);
    let pages = total_items.div_ceil(per_page).max(1);
    let page = page.min(pages - 1);
    let panel_h = (grid_y - top_y) + rows as f32 * SLOT + 4.0;
    Some(CreativePanel {
        rect: [panel_x, top_y, panel_w, panel_h],
        prev: [panel_x + 4.0, top_y + 3.0, 14.0, 14.0],
        next: [panel_x + panel_w - 18.0, top_y + 3.0, 14.0, 14.0],
        grid_x: panel_x + 4.0,
        grid_y,
        cols,
        rows,
        per_page,
        pages,
        page,
    })
}

fn creative_panel_item_at(cp: &CreativePanel, v: &Viewer, mouse: [f32; 2]) -> Option<usize> {
    let grid_w = cp.cols as f32 * SLOT;
    let grid_h = cp.rows as f32 * SLOT;
    if !contains([cp.grid_x, cp.grid_y, grid_w, grid_h], mouse) {
        return None;
    }
    let col = ((mouse[0] - cp.grid_x) / SLOT) as usize;
    let row = ((mouse[1] - cp.grid_y) / SLOT) as usize;
    let idx = cp.page * cp.per_page + row * cp.cols + col;
    v.shown.get(idx).copied()
}

fn draw_creative_panel(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    s: &State,
    v: &Viewer,
    container: window::Rect,
    mouse: [f32; 2],
) {
    let Some(cp) = creative_panel_layout(container, draw.size(), v.shown.len(), s.creative_page)
    else {
        return;
    };
    draw.fill(
        [
            cp.prev[0] + cp.prev[2],
            cp.prev[1],
            cp.next[0] - (cp.prev[0] + cp.prev[2]),
            cp.prev[3],
        ],
        NAV_BG,
    );
    button_icon_state(
        draw,
        cp.prev,
        "jei_horizon:gui/icons/arrow_previous_v2",
        [9.0, 7.0],
        "<",
        contains(cp.prev, mouse),
        cp.pages > 1,
    );
    button_icon_state(
        draw,
        cp.next,
        "jei_horizon:gui/icons/arrow_next_v2",
        [9.0, 7.0],
        ">",
        contains(cp.next, mouse),
        cp.pages > 1,
    );
    let label = format!("{}/{}", cp.page + 1, cp.pages);
    let lw = draw.text_width(&label);
    draw.text(
        &label,
        [cp.rect[0] + (cp.rect[2] - lw) / 2.0, cp.prev[1] + 3.0],
        NAV_TEXT,
        true,
    );
    let footer_y = draw.size()[1] - 26.0;
    let search_w = (cp.rect[2] - 22.0).max(20.0);
    let search_rect = [cp.rect[0], footer_y, search_w, 20.0];
    let config_rect = [cp.rect[0] + search_w + 2.0, footer_y, 20.0, 20.0];
    if s.creative_search_focused {
        draw.fill(search_rect, 0xFFAA_AAAA);
    } else {
        draw.fill(search_rect, 0xFFA0_A0A0);
    }
    draw.fill(
        [
            search_rect[0] + 1.0,
            search_rect[1] + 1.0,
            search_rect[2] - 2.0,
            search_rect[3] - 2.0,
        ],
        0xFF00_0000,
    );
    let search_label = if s.search.is_empty() && !s.creative_search_focused {
        "Search...".to_string()
    } else if s.creative_search_focused {
        format!("{}_", s.search)
    } else {
        s.search.clone()
    };
    let search_color = if s.search.is_empty() && !s.creative_search_focused {
        TEXT_GREY
    } else {
        NAV_TEXT
    };
    draw.text(
        &search_label,
        [search_rect[0] + 5.0, search_rect[1] + 6.0],
        search_color,
        false,
    );
    let cfg_icon = if cheat_mode(host) {
        "jei_horizon:gui/icons/config_button_cheat"
    } else {
        "jei_horizon:gui/icons/config_button"
    };
    button_icon(
        draw,
        config_rect,
        cfg_icon,
        [16.0, 16.0],
        "*",
        contains(config_rect, mouse),
    );
    let start = cp.page * cp.per_page;
    let end = (start + cp.per_page).min(v.shown.len());
    let mut hovered: Option<&Entry> = None;
    for (slot_i, &entry_idx) in v.shown[start..end].iter().enumerate() {
        let c = slot_i % cp.cols;
        let r = slot_i / cp.cols;
        let x = cp.grid_x + c as f32 * SLOT;
        let y = cp.grid_y + r as f32 * SLOT;
        let entry = &v.entries[entry_idx];
        let Some(&key) = v.keys.get(&entry.id.0) else {
            continue;
        };
        if contains([x, y, SLOT, SLOT], mouse) {
            draw.fill([x, y, SLOT, SLOT], HOVER);
            hovered = Some(entry);
        }
        if let Some(st) = entry.stack.as_ref() {
            draw.gui_draw_item_with(st, [x + 1.0, y + 1.0], None);
        } else {
            draw.item(key, [x + 1.0, y + 1.0], 16.0);
        }
    }
    if let Some(entry) = hovered
        && let Some(&key) = v.keys.get(&entry.id.0)
    {
        let st = entry.stack.clone().unwrap_or_else(|| ItemStack::of(key));
        let lines = item_tooltip_lines(host, &st, &entry.tooltip, entry.id.namespace());
        let _ = draw.gui_tooltip(&lines, mouse);
    }
}

// ---------------------------------------------------------------- keys

/// JEI's keys over an item: R recipes, U uses, A bookmark.
fn key_char(key: &str, shift: bool) -> Option<char> {
    let k = key.strip_prefix("key.keyboard.")?;
    if k.len() == 1 {
        let c = k.chars().next()?;
        if c.is_ascii_alphabetic() {
            return Some(if shift { c.to_ascii_uppercase() } else { c });
        }
        return Some(match (c, shift) {
            ('2', true) => '@',
            ('3', true) => '#',
            ('4', true) => '$',
            ('5', true) => '%',
            ('8', true) => '*',
            ('-', true) => '_',
            _ => c,
        });
    }
    match (k, shift) {
        ("minus", true) => Some('_'),
        ("minus", false) => Some('-'),
        ("period", false) => Some('.'),
        ("slash", false) => Some('/'),
        _ => None,
    }
}

fn item_key(key: &str) -> Option<char> {
    match key {
        "key.keyboard.r" => Some('r'),
        "key.keyboard.u" => Some('u'),
        "key.keyboard.a" => Some('a'),
        _ => None,
    }
}

fn matches_key_setting(host: &dyn ClientHost, setting: &str, default_key: &str, key: &str) -> bool {
    let want = host
        .setting(MOD_ID, setting)
        .unwrap_or_else(|| default_key.to_string())
        .trim()
        .to_ascii_lowercase();
    let expected = if want.starts_with("key.keyboard.") {
        want
    } else {
        format!("key.keyboard.{want}")
    };
    key.eq_ignore_ascii_case(&expected)
}

fn item_key_for(host: &dyn ClientHost, key: &str) -> Option<char> {
    if matches_key_setting(host, "key_recipe", "r", key) {
        Some('r')
    } else if matches_key_setting(host, "key_uses", "u", key) {
        Some('u')
    } else if matches_key_setting(host, "key_bookmark", "a", key) {
        Some('a')
    } else {
        None
    }
}

fn queue_ui_click(s: &mut State) {
    s.pending.push(Pending::UiClick);
}

fn draw_left_inventory_effects(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    container: [f32; 4],
    mouse: [f32; 2],
) {
    let Some(player) = host.local_player() else {
        return;
    };
    let Some(effects) = mod_api::LivingRef::new(player.entity()).effects(host) else {
        return;
    };
    let shown: Vec<_> = effects.into_iter().filter(|e| e.show_icon).collect();
    if shown.is_empty() {
        return;
    }
    let left_space = container[0] - 4.0;
    if left_space < 32.0 {
        return;
    }
    let compact = left_space < 120.0;
    let right_edge = container[0] - 2.0;
    let mut y = container[1];
    let step_y: f32 = 34.0;
    let mut hovered_tip: Option<Vec<Text>> = None;

    for eff in shown {
        let raw_id = eff.id.id(host);
        let short_id = raw_id.split(':').nth(1).unwrap_or(&raw_id);
        let mut title = crate::jei::model::title_case(short_id);
        if eff.amplifier > 0 {
            let amp = match eff.amplifier {
                1 => "II".to_string(),
                2 => "III".to_string(),
                3 => "IV".to_string(),
                4 => "V".to_string(),
                n => format!("{}", n + 1),
            };
            title.push(' ');
            title.push_str(&amp);
        }
        let dur_str = if eff.duration < 0 {
            "∞".to_string()
        } else {
            let total_secs = eff.duration / 20;
            format!("{}:{:02}", total_secs / 60, total_secs % 60)
        };

        let box_h = 32.0_f32;
        let box_w = if compact {
            32.0_f32
        } else {
            let name_w = draw.text_width(&title);
            let dur_w = draw.text_width(&dur_str);
            (28.0_f32 + name_w.max(dur_w) + 8.0_f32).min(left_space)
        };
        let box_x = right_edge - box_w;

        let drew_bg = if compact {
            draw.sprite(
                "container/inventory/effect_background_small",
                [0.0, 0.0, 32.0, 32.0],
                [box_x, y, box_w, box_h],
                None,
            ) || draw.sprite(
                "gui/sprites/container/inventory/effect_background_small",
                [0.0, 0.0, 32.0, 32.0],
                [box_x, y, box_w, box_h],
                None,
            )
        } else {
            draw.sprite(
                "container/inventory/effect_background_large",
                [0.0, 0.0, 120.0, 32.0],
                [box_x, y, box_w, box_h],
                None,
            ) || draw.sprite(
                "gui/sprites/container/inventory/effect_background_large",
                [0.0, 0.0, 120.0, 32.0],
                [box_x, y, box_w, box_h],
                None,
            )
        };
        if !drew_bg {
            draw.fill([box_x, y, box_w, box_h], 0xFF1E1E1E);
            draw.fill([box_x + 1.0, y + 1.0, box_w - 2.0, box_h - 2.0], 0xFF3A3A3A);
            draw.fill([box_x + 2.0, y + 2.0, box_w - 4.0, box_h - 4.0], 0xFF262626);
        }

        let icon_no_ns = if let Some((ns, path)) = raw_id.split_once(':') {
            if ns == "minecraft" {
                format!("mob_effect/{path}")
            } else {
                format!("{ns}:mob_effect/{path}")
            }
        } else {
            format!("mob_effect/{raw_id}")
        };
        let icon_gui_path = if let Some((ns, path)) = raw_id.split_once(':') {
            if ns == "minecraft" {
                format!("gui/sprites/mob_effect/{path}")
            } else {
                format!("{ns}:gui/sprites/mob_effect/{path}")
            }
        } else {
            format!("gui/sprites/mob_effect/{raw_id}")
        };
        let icon_x = if compact { box_x + 7.0 } else { box_x + 6.0 };
        if !draw.sprite(
            &icon_no_ns,
            [0.0, 0.0, 18.0, 18.0],
            [icon_x, y + 7.0, 18.0, 18.0],
            None,
        ) {
            let _ = draw.sprite(
                &icon_gui_path,
                [0.0, 0.0, 18.0, 18.0],
                [icon_x, y + 7.0, 18.0, 18.0],
                None,
            );
        }

        if !compact {
            draw.text(&title, [box_x + 28.0, y + 7.0], 0xFFFFFFFF, true);
            draw.text(&dur_str, [box_x + 28.0, y + 18.0], 0xFF7F7F7F, true);
        }

        if contains([box_x, y, box_w, box_h], mouse) {
            let mut l1 = Text::literal(&title);
            l1.style.color = Some("white".to_string());
            let mut l2 = Text::literal(&dur_str);
            l2.style.color = Some("gray".to_string());
            hovered_tip = Some(vec![l1, l2]);
        }

        y += step_y;
    }

    if let Some(lines) = hovered_tip {
        let _ = draw.gui_tooltip(&lines, mouse);
    }
}

fn cheat_mode(host: &dyn ClientHost) -> bool {
    host.setting_bool("cheat_mode").unwrap_or(false)
}

/// Match the Cheat Mode tooltip across the item list, recipe slots and creative panel.
fn give_count(right: bool) -> u32 {
    if right { 1 } else { 64 }
}

// ---------------------------------------------------------------- hooks

#[derive(Default)]
struct Jei;

#[mod_api::horizon_mod]
impl Hooks for Jei {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let _ = r.register_setting(
            SettingSpec::toggle("cheat_mode", "jei_horizon.setting.cheat_mode", false)
                .tooltip("jei_horizon.setting.cheat_mode.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::toggle(
                "centred_search",
                "jei_horizon.setting.centred_search",
                false,
            )
            .tooltip("jei_horizon.setting.centred_search.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::toggle("show_bookmarks", "jei_horizon.setting.show_bookmarks", true)
                .tooltip("jei_horizon.setting.show_bookmarks.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::toggle("show_mod_name", "jei_horizon.setting.show_mod_name", true)
                .tooltip("jei_horizon.setting.show_mod_name.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::toggle("show_recipe_by", "jei_horizon.setting.show_recipe_by", true)
                .tooltip("jei_horizon.setting.show_recipe_by.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::choice(
                "key_recipe",
                "jei_horizon.setting.key_recipe",
                ["r", "g", "c", "v"],
                0,
            )
            .tooltip("jei_horizon.setting.key_recipe.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::choice(
                "key_uses",
                "jei_horizon.setting.key_uses",
                ["u", "h", "b", "x"],
                0,
            )
            .tooltip("jei_horizon.setting.key_uses.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::choice(
                "key_bookmark",
                "jei_horizon.setting.key_bookmark",
                ["a", "f", "k", "z"],
                0,
            )
            .tooltip("jei_horizon.setting.key_bookmark.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::choice(
                "key_back",
                "jei_horizon.setting.key_back",
                ["backspace", "left", "b"],
                0,
            )
            .tooltip("jei_horizon.setting.key_back.tooltip"),
        );
        let _ = r.register_setting(
            SettingSpec::choice(
                "key_toggle_overlay",
                "jei_horizon.setting.key_toggle_overlay",
                ["o", "h", "p"],
                0,
            )
            .tooltip("jei_horizon.setting.key_toggle_overlay.tooltip"),
        );
    }

    /// Server: send the joining client every recipe type, other mods' machines included, so
    /// data-pack and `/reload` recipes reach the viewer (NeoForge's OnDatapackSyncEvent).
    fn datapack_sync(&self, host: &mut dyn ServerHost, event: &mut DatapackSyncEvent<'_>) {
        for kind in recipe_types(&*host) {
            if !event.recipe_types.contains(&kind) {
                event.recipe_types.push(kind);
            }
        }
    }

    fn screen_render_inventory_mob_effects(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenRenderInventoryMobEffectsEvent<'_>,
    ) -> Flow {
        let id = event.screen.id.to_ascii_lowercase();
        if id.contains("inventory") || id.contains("creative") {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn client_player_logging_in(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingInEvent,
    ) {
        with_state(|s| {
            *s = State {
                rebuild: true,
                ..State::default()
            }
        });
    }

    fn client_player_logging_out(
        &self,
        _host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingOutEvent,
    ) {
        with_state(|s| *s = State::default());
    }

    /// The server's recipes arrived (join, `/reload`): rebuild with them.
    fn recipes_received(&self, _host: &mut dyn ClientHost, _event: &mut RecipesReceivedEvent<'_>) {
        with_state(|s| {
            s.machines = None;
            s.rebuild = true;
        });
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        with_state(|s| {
            if (s.rebuild || s.viewer.is_none())
                && let Some(v) = build(host, &s.tooltips, s.machines.as_deref().unwrap_or_default())
            {
                s.viewer = Some(v);
                s.rebuild = false;
                load_bookmarks(host, s);
                let centred = host.setting_bool("centred_search").unwrap_or(false);
                host.panel_style(
                    MOD_ID,
                    PanelStyle::Classic {
                        centred_search: centred,
                        window_width: 0,
                    },
                );
                show_items(host, s);
                // A page whose item has no recipes any more closes.
                if let (Some(v), Some(p)) = (s.viewer.as_ref(), s.page.as_ref())
                    && groups(v, p).is_empty()
                {
                    close(s);
                }
            }
            s.seconds += 0.05;
            for p in std::mem::take(&mut s.pending) {
                match p {
                    Pending::Transfer { recipe, max } => host.transfer_recipe_id(&recipe, max),
                    Pending::UiClick => {
                        let _ = host.play_local_sound(
                            &mod_api::SoundPlay::ui("minecraft:ui.button.click"),
                            0,
                        );
                    }
                    Pending::Give {
                        item,
                        components,
                        count,
                    } => {
                        if let Some(comp) = components.filter(|c| !c.is_empty()) {
                            let _ = host.send_chat(&format!("/give @s {item}{comp} {count}"));
                        } else if let Some(&k) = s.viewer.as_ref().and_then(|v| v.keys.get(&item)) {
                            let _ = host.give(k, count);
                        }
                    }
                }
            }
            if s.refresh_panel {
                s.refresh_panel = false;
                show_items(host, s);
            }
            s.missing_recipes.clear();
            if !s.last_screen_id.is_empty()
                && let Some(menu) = host.local_player().and_then(|p| p.container_menu(&*host))
                && let Some(kinds) = menu.slot_kinds(&*host)
            {
                let grid_slots = kinds
                    .iter()
                    .filter(|k| matches!(k, mod_api::MenuSlotKind::CraftingGrid))
                    .count();
                let screen_lc = s.last_screen_id.to_ascii_lowercase();
                let screen_is_crafting =
                    screen_lc.contains("crafting") || screen_lc.contains("workbench");
                s.has_crafting_grid = grid_slots > 0 || screen_is_crafting;
                s.has_3x3_grid = grid_slots >= 9 || (grid_slots == 0 && screen_is_crafting);

                if let (Some(v), Some(page)) = (s.viewer.as_ref(), s.page.as_ref()) {
                    let has_classified_player = kinds
                        .iter()
                        .any(|k| matches!(k, mod_api::MenuSlotKind::Player(_)));
                    let mut have: HashMap<String, u32> = HashMap::new();
                    for (slot, kind) in kinds.iter().enumerate() {
                        let read_slot = if has_classified_player {
                            matches!(
                                kind,
                                mod_api::MenuSlotKind::Player(_)
                                    | mod_api::MenuSlotKind::CraftingGrid
                            )
                        } else {
                            !matches!(kind, mod_api::MenuSlotKind::Result)
                        };
                        if read_slot && let Some(Some(st)) = menu.slot(&*host, slot) {
                            let id = item_id(&*host, st.item());
                            *have.entry(id).or_insert(0) += st.count();
                        }
                    }
                    let groups = groups(v, page);
                    if let Some((_, list)) =
                        groups.get(page.tab.min(groups.len().saturating_sub(1)))
                    {
                        for r in list {
                            if r.category != Category::Crafting {
                                continue;
                            }
                            let mut avail = have.clone();
                            let mut missing = false;
                            for ing in r.inputs() {
                                if ing.is_empty() {
                                    continue;
                                }
                                let alts = v.index.expand(ing);
                                if let Some(found) = alts
                                    .iter()
                                    .find(|id| avail.get(&id.0).copied().unwrap_or(0) > 0)
                                {
                                    if let Some(c) = avail.get_mut(&found.0) {
                                        *c -= 1;
                                    }
                                } else {
                                    missing = true;
                                    break;
                                }
                            }
                            if missing {
                                s.missing_recipes.insert(r.id.0.clone());
                            }
                        }
                    }
                }
            } else {
                s.has_crafting_grid = false;
                s.has_3x3_grid = false;
            }
        });
    }

    fn setting_changed(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::SettingChangedEvent<'_>,
    ) {
        if event.key == "centred_search" {
            let centred = host.setting_bool("centred_search").unwrap_or(false);
            host.panel_style(
                MOD_ID,
                PanelStyle::Classic {
                    centred_search: centred,
                    window_width: 0,
                },
            );
        }
    }

    fn panel_event(&self, host: &mut dyn ClientHost, event: &mut PanelEventEvent<'_>) {
        if event.mod_id != MOD_ID {
            return;
        }
        with_state(|s| match event.event {
            PanelEvent::Clicked { index, right } => {
                let Some(v) = s.viewer.as_ref() else { return };
                let Some(&i) = v.shown.get(*index as usize) else {
                    return;
                };
                let id = v.entries[i].id.clone();
                let comp = v.entries[i].components.clone();
                let comp_opt = (!comp.is_empty()).then_some(comp);
                if cheat_mode(host) {
                    let count = give_count(*right);
                    if let Some(c) = comp_opt.as_deref() {
                        if host
                            .send_chat(&format!("/give @s {}{} {}", id.0, c, count))
                            .is_ok()
                        {
                            return;
                        }
                    } else if let Some(&key) = v.keys.get(&id.0)
                        && host.give(key, count).is_ok()
                    {
                        return;
                    }
                }
                open_variant(s, &id.0, comp_opt, *right);
            }
            PanelEvent::Search(text) => {
                s.search = text.clone();
                show_items(host, s);
            }
            PanelEvent::Key { key, stack } => {
                let id = item_id(&*host, stack.item);
                match item_key_for(&*host, key) {
                    Some('r') => {
                        open(s, &id, false);
                    }
                    Some('u') => {
                        open(s, &id, true);
                    }
                    Some('a') => toggle_bookmark(host, s, &id),
                    _ => {}
                }
            }
            _ => {}
        });
    }

    /// Clicks on the recipe screen (tabs, pages, slots, "+") and on bookmarks.
    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if !is_jei_container_screen(&event.screen.id) {
            return Flow::Continue;
        }
        let creative = is_creative_screen(&event.screen.id);
        let (container, mouse) = (event.screen.rect, event.screen.mouse);
        let handled = with_state(|s| {
            s.creative_screen = creative;
            on_click(host, s, container, mouse, event.button, event.modifiers)
        });
        cancel_if(handled, &mut event.cancelled)
    }

    /// Esc closes the recipe screen, Backspace goes back, R/U/A over a slot or a bookmark,
    /// Ctrl+O hides the list.
    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if !is_jei_container_screen(&event.screen.id) {
            return Flow::Continue;
        }
        let creative = is_creative_screen(&event.screen.id);
        let (container, mouse) = (event.screen.rect, event.screen.mouse);
        let handled = with_state(|s| {
            s.creative_screen = creative;
            on_key(host, s, container, mouse, event.key, event.modifiers)
        });
        cancel_if(handled, &mut event.cancelled)
    }

    /// The wheel turns the recipe pages.
    fn screen_mouse_scrolled_pre(
        &self,
        _host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if !is_jei_container_screen(&event.screen.id) {
            return Flow::Continue;
        }
        let creative = is_creative_screen(&event.screen.id);
        let (container, mouse, dy) = (event.screen.rect, event.screen.mouse, event.scroll[1]);
        let handled = with_state(|s| {
            s.creative_screen = creative;
            on_scroll(s, container, mouse, dy)
        });
        cancel_if(handled, &mut event.cancelled)
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        with_state(|s| {
            s.has_crafting_grid = false;
            s.has_3x3_grid = false;
            s.last_screen_id.clear();
        });
        with_state(|s| {
            s.creative_screen = false;
            close(s);
        });
    }

    /// Draws the recipe screen over the container, and the bookmark column.
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !is_jei_container_screen(&event.screen.id) {
            return;
        }
        let creative = is_creative_screen(&event.screen.id);
        let (container, mouse) = (event.screen.rect, event.screen.mouse);
        let draw: &mut dyn DrawContext = &mut *event.draw;
        let sid = event.screen.id.to_string();
        let is_inv = {
            let low = sid.to_ascii_lowercase();
            low.contains("inventory") || low.contains("creative")
        };
        with_state(|s| {
            s.creative_screen = creative;
            s.last_screen_id = sid;
            if is_inv && s.page.is_none() {
                draw_left_inventory_effects(host, draw, container, mouse);
            }
            on_render(host, draw, s, container, mouse);
        });
    }

    /// Keeps each item's tooltip text for `#` searches, as the game builds tooltips.
    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        let id = item_id(host, event.stack.item());
        let text: Vec<String> = event.lines.iter().skip(1).map(|(t, _)| plain(t)).collect();
        if text.is_empty() {
            return;
        }
        with_state(|s| {
            if s.tooltips.len() < 20_000 && !s.tooltips.contains_key(&id) {
                let joined = text.join(
                    "
",
                );
                if let Some(v) = s.viewer.as_mut() {
                    for e in v
                        .entries
                        .iter_mut()
                        .filter(|e| e.id.0 == id && e.stack.is_none())
                    {
                        *e = Entry::new(
                            e.id.clone(),
                            &e.name,
                            &e.mod_name,
                            vec![joined.clone()],
                            e.tags.clone(),
                        );
                    }
                }
                s.tooltips.insert(id, joined);
            }
        });
    }
}

// ---------------------------------------------------------------- screen input and drawing
// The screen hooks hand these the container's box and the pointer, so tests run them too
// (only the game can build a `ScreenView`).

fn is_creative_screen(screen_id: &str) -> bool {
    screen_id.to_ascii_lowercase().contains("creative")
}

fn is_jei_container_screen(screen_id: &str) -> bool {
    let id = screen_id.to_ascii_lowercase();
    if id.is_empty()
        || id.contains("pause")
        || id.contains("title")
        || id.contains("chat")
        || id.contains("settings")
        || id.contains("options")
        || id.contains("mod")
    {
        return false;
    }
    id.contains("inventory")
        || id.contains("creative")
        || id.contains("container")
        || id.contains("crafting")
}

fn cancel_if(handled: Option<bool>, cancelled: &mut bool) -> Flow {
    if handled == Some(true) {
        *cancelled = true;
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

fn on_click(
    host: &dyn ClientHost,
    s: &mut State,
    container: window::Rect,
    mouse: [f32; 2],
    button: i32,
    modifiers: u32,
) -> bool {
    let right = button == 1;
    if let (Some(v), Some(page)) = (s.viewer.as_ref(), s.page.clone()) {
        let Some(pv) = page_view(v, &page, container, s.screen_size[1]) else {
            return false;
        };
        let has_back = !s.history.is_empty();
        let hit = window::hit(pv.win, &pv.geometry, mouse, has_back);
        let list = &pv.groups[page.tab.min(pv.groups.len() - 1)].1;
        let target = match &hit {
            Hit::Input { recipe, input } => slot_item(v, list[*recipe].inputs()[*input], s.seconds),
            Hit::Output { recipe, output } => {
                list[*recipe].outputs.get(*output).map(|o| o.item.clone())
            }
            _ => None,
        };
        let transfer = match hit {
            Hit::Plus(i) if transfer_block_reason(s, s.creative_screen, list[i]).is_none() => {
                Some(list[i].id.0.clone())
            }
            _ => None,
        };
        let pages = pv.geometry.pages;
        let tabs = pv.groups.len().max(1);
        let active_cat = pv.groups[page.tab.min(tabs - 1)].0.clone();
        if matches!(hit, Hit::Outside) {
            return bookmark_click(host, s, container, mouse, right, modifiers);
        }
        match hit {
            Hit::Tab(_i) => queue_ui_click(s),
            Hit::CatPrev | Hit::CatNext if tabs > 1 => queue_ui_click(s),
            Hit::Prev | Hit::Next if pages > 1 => queue_ui_click(s),
            Hit::Back if has_back => queue_ui_click(s),
            Hit::Plus(_) if transfer.is_some() => queue_ui_click(s),
            _ => {}
        }
        let p = s.page.as_mut().unwrap();
        match hit {
            Hit::Outside => unreachable!(),
            Hit::Tab(i) => {
                p.tab = i;
                p.page = 0;
            }
            Hit::CatPrev => {
                p.tab = if p.tab == 0 { tabs - 1 } else { p.tab - 1 };
                p.page = 0;
            }
            Hit::CatNext => {
                p.tab = (p.tab + 1) % tabs;
                p.page = 0;
            }
            Hit::Prev => {
                p.page = if p.page == 0 { pages - 1 } else { p.page - 1 };
            }
            Hit::Next => {
                p.page = (p.page + 1) % pages;
            }
            Hit::Back => {
                queue_ui_click(s);
                back(s);
            }
            Hit::Plus(_) => {
                if let Some(id) = transfer {
                    queue_ui_click(s);
                    s.pending.push(Pending::Transfer {
                        recipe: id,
                        max: modifiers & MOD_SHIFT != 0,
                    });
                    close(s); // JEI goes back to the container to show the moved items
                }
            }
            Hit::Input { .. } | Hit::Output { .. } => {
                if let Some(item) = target {
                    if cheat_mode(host) && s.creative_screen {
                        s.pending.push(Pending::Give {
                            item: item.0,
                            components: None,
                            count: give_count(right),
                        });
                    } else {
                        open(s, &item.0, right);
                    }
                }
            }
            Hit::CatTitle => {
                open_category(s, active_cat);
            }
            Hit::Window => {}
        }
        return true; // the recipe screen covers the container: nothing reaches its slots
    }
    if bookmark_click(host, s, container, mouse, right, modifiers) {
        return true;
    }
    if s.creative_screen
        && !s.hidden
        && let Some(v) = s.viewer.as_ref()
        && let Some(cp) =
            creative_panel_layout(container, s.screen_size, v.shown.len(), s.creative_page)
    {
        let footer_y = s.screen_size[1] - 26.0;
        let search_w = (cp.rect[2] - 22.0).max(20.0);
        let search_rect = [cp.rect[0], footer_y, search_w, 20.0];
        let config_rect = [cp.rect[0] + search_w + 2.0, footer_y, 20.0, 20.0];
        if contains(search_rect, mouse) {
            s.creative_search_focused = true;
            if right {
                s.search.clear();
                s.creative_page = 0;
                s.refresh_panel = true;
            }
            return true;
        }
        s.creative_search_focused = false;
        if contains(config_rect, mouse) {
            queue_ui_click(s);
            let next = !cheat_mode(host);
            s.creative_cheat = next;
            host.set_setting(MOD_ID, "cheat_mode", if next { "true" } else { "false" });
            return true;
        }
        if contains(cp.prev, mouse) {
            s.creative_page = if cp.page == 0 {
                cp.pages - 1
            } else {
                cp.page - 1
            };
            return true;
        }
        if contains(cp.next, mouse) {
            s.creative_page = (cp.page + 1) % cp.pages;
            return true;
        }
        if let Some(entry_idx) = creative_panel_item_at(&cp, v, mouse) {
            let entry = &v.entries[entry_idx];
            let id = entry.id.0.clone();
            let comp = (!entry.components.is_empty()).then(|| entry.components.clone());
            if cheat_mode(host) {
                s.pending.push(Pending::Give {
                    item: id,
                    components: comp,
                    count: give_count(right),
                });
            } else {
                open_variant(s, &id, comp, right);
            }
            return true;
        }
    }
    false
}

fn on_key(
    host: &dyn ClientHost,
    s: &mut State,
    container: window::Rect,
    mouse: [f32; 2],
    key: &str,
    modifiers: u32,
) -> bool {
    if matches_key_setting(host, "key_toggle_overlay", "o", key) && modifiers & MOD_CONTROL != 0 {
        s.hidden = !s.hidden;
        s.refresh_panel = true;
        return true;
    }
    if s.page.is_some() {
        if key == "key.keyboard.escape" {
            close(s);
            return true;
        }
        if matches_key_setting(host, "key_back", "backspace", key) {
            back(s);
            return true;
        }
        let item = {
            let (Some(v), Some(page)) = (s.viewer.as_ref(), s.page.as_ref()) else {
                return false;
            };
            page_view(v, page, container, s.screen_size[1])
                .and_then(|pv| hovered_item(v, page, &pv, mouse, s.seconds))
        };
        if let (Some(item), Some(k)) = (item, item_key(key)) {
            match k {
                'r' => {
                    open(s, &item.0, false);
                }
                'u' => {
                    open(s, &item.0, true);
                }
                _ => toggle_bookmark(host, s, &item.0),
            }
        }
        return true; // keys don't reach the covered container (E would close it)
    }
    if let Some(item) = bookmark_at(s, s.screen_size[1], mouse, container[0]) {
        match item_key(key) {
            Some('r') => {
                open(s, &item, false);
            }
            Some('u') => {
                open(s, &item, true);
            }
            Some('a') => toggle_bookmark(host, s, &item),
            _ => return false,
        }
        return true;
    }
    if s.creative_screen && s.creative_search_focused {
        match key {
            "key.keyboard.escape" | "key.keyboard.enter" => {
                s.creative_search_focused = false;
                return true;
            }
            "key.keyboard.backspace" => {
                s.search.pop();
                s.creative_page = 0;
                s.refresh_panel = true;
                return true;
            }
            "key.keyboard.space" => {
                s.search.push(' ');
                s.creative_page = 0;
                s.refresh_panel = true;
                return true;
            }
            _ => {
                if let Some(ch) = key_char(key, modifiers & MOD_SHIFT != 0) {
                    s.search.push(ch);
                    s.creative_page = 0;
                    s.refresh_panel = true;
                    return true;
                }
            }
        }
    }
    if s.creative_screen
        && !s.hidden
        && let Some(v) = s.viewer.as_ref()
        && let Some(cp) =
            creative_panel_layout(container, s.screen_size, v.shown.len(), s.creative_page)
        && let Some(entry_idx) = creative_panel_item_at(&cp, v, mouse)
    {
        let (id, comp) = {
            let e = &v.entries[entry_idx];
            (
                e.id.0.clone(),
                (!e.components.is_empty()).then(|| e.components.clone()),
            )
        };
        match item_key(key) {
            Some('r') => {
                open_variant(s, &id, comp, false);
            }
            Some('u') => {
                open_variant(s, &id, comp, true);
            }
            Some('a') => toggle_bookmark(host, s, &id),
            _ => return false,
        }
        return true;
    }
    false
}

fn on_scroll(s: &mut State, container: window::Rect, mouse: [f32; 2], dy: f64) -> bool {
    if s.page.is_none()
        && s.creative_screen
        && !s.hidden
        && let Some(v) = s.viewer.as_ref()
        && let Some(cp) =
            creative_panel_layout(container, s.screen_size, v.shown.len(), s.creative_page)
        && contains(cp.rect, mouse)
    {
        s.creative_page = if dy < 0.0 {
            (cp.page + 1) % cp.pages
        } else if cp.page == 0 {
            cp.pages - 1
        } else {
            cp.page - 1
        };
        return true;
    }
    let (Some(v), Some(page)) = (s.viewer.as_ref(), s.page.clone()) else {
        return false;
    };
    let Some(pv) = page_view(v, &page, container, s.screen_size[1]) else {
        return false;
    };
    if !contains(pv.win, mouse) {
        return false;
    }
    let pages = pv.geometry.pages;
    let p = s.page.as_mut().unwrap();
    p.page = if dy < 0.0 {
        (p.page + 1).min(pages - 1)
    } else {
        p.page.saturating_sub(1)
    };
    true
}

fn on_render(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    s: &mut State,
    container: window::Rect,
    mouse: [f32; 2],
) {
    s.screen_size = draw.size();
    let Some(v) = s.viewer.as_ref() else { return };
    if !s.hidden {
        if host.setting_bool("show_bookmarks").unwrap_or(true) {
            draw_bookmarks(host, draw, s, v, container[0], mouse);
        }
        if s.creative_screen && s.page.is_none() {
            draw_creative_panel(host, draw, s, v, container, mouse);
        }
    }
    if let Some(page) = s.page.as_ref()
        && let Some(pv) = page_view(v, page, container, s.screen_size[1])
    {
        draw_page(
            host,
            draw,
            s,
            v,
            page,
            &pv,
            mouse,
            s.seconds,
            !s.history.is_empty(),
            s.creative_screen,
        );
    }
}

/// A click outside the recipe screen: on a bookmark, left recipes, right uses, Shift+click removes.
fn bookmark_click(
    host: &dyn ClientHost,
    s: &mut State,
    container: window::Rect,
    mouse: [f32; 2],
    right: bool,
    modifiers: u32,
) -> bool {
    if container[0] >= 30.0 && contains(bookmark_toggle_rect(s.screen_size[1]), mouse) {
        queue_ui_click(s);
        s.bookmarks_hidden = !s.bookmarks_hidden;
        return true;
    }
    if container[0] >= 52.0 && contains(history_toggle_rect(s.screen_size[1]), mouse) {
        queue_ui_click(s);
        s.show_history = !s.show_history;
        return true;
    }
    if s.show_history && !s.lookup_history.is_empty() && container[0] >= 30.0 {
        let hy = (s.screen_size[1] - 46.0).max(BOOKMARK_TOP);
        let max_hist = ((container[0] - 8.0) / SLOT).floor().max(0.0) as usize;
        for (i, id) in s
            .lookup_history
            .iter()
            .take(max_hist)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .enumerate()
        {
            let hx = 6.0 + i as f32 * SLOT;
            if contains([hx, hy, SLOT, SLOT], mouse) {
                open(s, &id, right);
                return true;
            }
        }
    }
    if !s.bookmarks_hidden && !s.bookmarks.is_empty() {
        let cols = bookmark_cols(container[0]);
        let rows = bookmark_rows_ui(s.screen_size[1]);
        if cols > 0 {
            let per_page = (cols * rows).max(1);
            let pages = s.bookmarks.len().div_ceil(per_page).max(1);
            let page = s.bookmark_page.min(pages - 1);
            let header_w = (cols as f32 * SLOT).max(60.0).min(container[0] - 8.0);
            if header_w >= 40.0 {
                let prev = [4.0, 4.0, 16.0, 16.0];
                let next = [4.0 + header_w - 16.0, 4.0, 16.0, 16.0];
                if contains(prev, mouse) {
                    s.bookmark_page = if page == 0 { pages - 1 } else { page - 1 };
                    return true;
                }
                if contains(next, mouse) {
                    s.bookmark_page = (page + 1) % pages;
                    return true;
                }
            }
        }
    }
    let Some(item) = bookmark_at(s, s.screen_size[1], mouse, container[0]) else {
        return false;
    };
    if modifiers & MOD_SHIFT != 0 {
        toggle_bookmark(host, s, &item);
    } else {
        open(s, &item, right);
    }
    true
}

/// A text's literal parts (and translation fallbacks), in reading order, for searching.
fn plain(text: &Text) -> String {
    fn walk(t: &Text, out: &mut String) {
        match &t.content {
            mod_api::text::TextContent::Literal(s) => out.push_str(s),
            mod_api::text::TextContent::Translatable {
                fallback: Some(f), ..
            } => out.push_str(f),
            _ => {}
        }
        t.visit_children(|child, relation| {
            if matches!(relation, mod_api::text::TextRelation::Child) {
                walk(child, out);
            }
        });
    }
    let mut out = String::new();
    walk(text, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(json: &str) -> JeiRecipe {
        jei::parse::parse_value(
            &Id::parse("t:r"),
            &mod_api::serde_json::from_str(json).unwrap(),
            Source::Synced,
        )
        .unwrap()
    }

    #[test]
    fn notes_match_jei() {
        let r = recipe(
            r#"{"type":"minecraft:smelting","ingredient":"minecraft:raw_iron","result":{"id":"minecraft:iron_ingot"},"experience":0.7,"cookingtime":200}"#,
        );
        assert_eq!(note(&r), "0.7 XP  10s");
        let r = recipe(
            r#"{"type":"minecraft:blasting","ingredient":"minecraft:raw_iron","result":{"id":"minecraft:iron_ingot"},"cookingtime":50}"#,
        );
        assert_eq!(note(&r), "2.5s");
    }

    #[test]
    fn bookmark_column_hit_test() {
        let s = State {
            bookmarks: (0..30).map(|i| format!("m:i{i}")).collect(),
            ..State::default()
        };
        assert_eq!(bookmark_rows_ui(240.0), 10);
        assert_eq!(
            bookmark_at(&s, 240.0, [5.0, 25.0], 100.0),
            Some("m:i0".into())
        );
        assert_eq!(
            bookmark_at(&s, 240.0, [21.0, 25.0], 100.0),
            Some("m:i1".into()),
            "second column of the first row"
        );
        assert_eq!(
            bookmark_at(&s, 240.0, [5.0, 43.0], 100.0),
            Some("m:i5".into())
        );
        assert_eq!(bookmark_at(&s, 240.0, [5.0, 205.0], 30.0), None);
        assert_eq!(bookmark_at(&s, 240.0, [5.0, 10.0], 100.0), None);
        assert_eq!(
            bookmark_at(&s, 240.0, [21.0, 25.0], 30.0),
            None,
            "would overlap the container"
        );
    }

    #[test]
    fn plain_text_reads_the_whole_tree() {
        let mut t = Text::literal("Sharp");
        t.children.push(Text::literal(" blade"));
        assert_eq!(plain(&t), "Sharp blade");
    }

    #[test]
    fn jei_keys() {
        assert_eq!(item_key("key.keyboard.r"), Some('r'));
        assert_eq!(item_key("key.keyboard.u"), Some('u'));
        assert_eq!(item_key("key.keyboard.a"), Some('a'));
        assert_eq!(item_key("key.keyboard.e"), None);
    }
}
