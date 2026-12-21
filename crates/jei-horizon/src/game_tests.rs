//! The mod's hooks against a fake game client built on Horizon's own host traits: the game holds
//! vanilla recipes and another mod's (one in the old JSON format, one of the mod's own recipe
//! type), and the tests drive the hooks the way the game calls them, then read back what the
//! mod asked the game to show and what it drew.

use super::*;
use mod_api::prelude::*;
use mod_api::{
    ConfigEntry, ConfigFileError, ConfigFiles, ConfigStat, Host, RecipeJsonError, TextFormError,
    serde_json,
};
use std::sync::{Arc, Mutex as StdMutex};

/// The mod keeps one state per game window; the tests share it, so they take turns.
static TURN: StdMutex<()> = StdMutex::new(());

const ITEMS: &[&str] = &[
    "minecraft:air",
    "minecraft:stick",
    "minecraft:oak_planks",
    "minecraft:birch_planks",
    "minecraft:crafting_table",
    "minecraft:raw_iron",
    "minecraft:iron_ingot",
    "minecraft:furnace",
    "minecraft:blast_furnace",
    "examplemod:ruby",
    "examplemod:ruby_sword",
    "examplemod:zinc_ingot",
    "minecraft:copper_ingot",
    "examplemod:brass_ingot",
    "examplemod:ruby_planks",
];

fn key(id: &str) -> ItemKey {
    let slot = ITEMS
        .iter()
        .position(|i| *i == id)
        .unwrap_or_else(|| panic!("no fake item {id}"));
    mod_api::__private::parts_installation::item_key(slot as u32)
}

pub(super) fn id_of(key: ItemKey) -> String {
    ITEMS[mod_api::__private::parts_installation::item_key_slot(key) as usize].to_string()
}

#[derive(Debug, Clone, PartialEq)]
enum Shown {
    Items(Vec<String>),
    Style(PanelStyle),
    Transfer(String, bool),
    Give(String, u32),
}

/// An in-memory `horizon-mod-data/jei_horizon/`.
#[derive(Default)]
struct Files(StdMutex<HashMap<String, Vec<u8>>>);
impl ConfigFiles for Files {
    fn read(&self, file: &ConfigPath) -> Result<Vec<u8>, ConfigFileError> {
        self.0
            .lock()
            .unwrap()
            .get(&String::from(file))
            .cloned()
            .ok_or(ConfigFileError::NotFound)
    }
    fn write(&self, file: &ConfigPath, bytes: &[u8]) -> Result<(), ConfigFileError> {
        self.0
            .lock()
            .unwrap()
            .insert(String::from(file), bytes.to_vec());
        Ok(())
    }
    fn list(
        &self,
        _: &ConfigPath,
        _: Option<&str>,
        _: u32,
    ) -> Result<Vec<ConfigEntry>, ConfigFileError> {
        Ok(vec![])
    }
    fn stat(&self, _: &ConfigPath) -> Result<Option<ConfigStat>, ConfigFileError> {
        Ok(None)
    }
}

struct Game {
    recipes: Vec<mod_api::Recipe>,
    tags: HashMap<String, Vec<String>>,
    shown: Vec<Shown>,
    files: &'static Files,
    cheat: bool,
}

impl Game {
    fn new() -> Game {
        let r = |id: &str, kind: &str, json: &str| {
            mod_api::Recipe::new(id, kind, Arc::new(serde_json::from_str(json).unwrap()))
        };
        Game {
            recipes: vec![
                r(
                    "minecraft:stick",
                    "minecraft:crafting",
                    r###"{"type":"minecraft:crafting_shaped","key":{"#":"#minecraft:planks"},"pattern":["#","#"],"result":{"count":4,"id":"minecraft:stick"}}"###,
                ),
                r(
                    "minecraft:crafting_table",
                    "minecraft:crafting",
                    r###"{"type":"minecraft:crafting_shaped","key":{"#":"#minecraft:planks"},"pattern":["##","##"],"result":{"id":"minecraft:crafting_table"}}"###,
                ),
                r(
                    "minecraft:iron_ingot_from_smelting_raw_iron",
                    "minecraft:smelting",
                    r###"{"type":"minecraft:smelting","cookingtime":200,"experience":0.7,"ingredient":"minecraft:raw_iron","result":{"id":"minecraft:iron_ingot"}}"###,
                ),
                r(
                    "minecraft:iron_ingot_from_blasting_raw_iron",
                    "minecraft:blasting",
                    r###"{"type":"minecraft:blasting","cookingtime":100,"experience":0.7,"ingredient":"minecraft:raw_iron","result":{"id":"minecraft:iron_ingot"}}"###,
                ),
                r(
                    "minecraft:armor_dye",
                    "minecraft:crafting",
                    r###"{"type":"minecraft:crafting_special_armordye"}"###,
                ),
                // Another mod: a crafting recipe in the old JSON format, using a common tag.
                r(
                    "examplemod:ruby_sword",
                    "minecraft:crafting",
                    r###"{"type":"minecraft:crafting_shaped","pattern":[" R "," R "," S "],"key":{"R":{"item":"examplemod:ruby"},"S":{"tag":"c:rods/wooden"}},"result":{"item":"examplemod:ruby_sword"}}"###,
                ),
                // ...and its own machine's recipe type.
                r(
                    "examplemod:mixing/brass",
                    "examplemod:mixing",
                    r###"{"type":"examplemod:mixing","ingredients":[{"tag":"c:ingots/copper"},{"item":"examplemod:zinc_ingot"}],"results":[{"id":"examplemod:brass_ingot","count":2}],"processingTime":100}"###,
                ),
            ],
            tags: HashMap::from([
                (
                    "minecraft:planks".into(),
                    vec![
                        "minecraft:oak_planks".into(),
                        "minecraft:birch_planks".into(),
                        "examplemod:ruby_planks".into(),
                    ],
                ),
                ("c:rods/wooden".into(), vec!["minecraft:stick".into()]),
                (
                    "c:ingots/copper".into(),
                    vec!["minecraft:copper_ingot".into()],
                ),
            ]),
            shown: vec![],
            files: Box::leak(Box::default()),
            cheat: false,
        }
    }
    fn last_items(&self) -> Vec<String> {
        self.shown
            .iter()
            .rev()
            .find_map(|s| {
                if let Shown::Items(i) = s {
                    Some(i.clone())
                } else {
                    None
                }
            })
            .unwrap()
    }
}

impl Host for Game {}
impl RecipesHost for Game {
    fn recipes_of_type(&self, kind: &str) -> Arc<[mod_api::Recipe]> {
        self.recipes
            .iter()
            .filter(|r| r.kind == kind)
            .cloned()
            .collect()
    }
    fn recipe_ingredient(
        &self,
        json: &str,
    ) -> Result<Option<mod_api::Ingredient>, RecipeJsonError> {
        let v: String = serde_json::from_str(json).map_err(|_| RecipeJsonError::InvalidJson)?;
        let tag = v.strip_prefix('#').unwrap_or(&v);
        Ok(self
            .tags
            .get(tag)
            .map(|items| mod_api::Ingredient::of(items.clone())))
    }
}
impl KeysHost for Game {
    fn item_keys(&self) -> Vec<ItemKey> {
        (0..ITEMS.len()).map(|i| key(ITEMS[i])).collect()
    }
    /// The `minecraft:recipe_type` registry: vanilla's types and the other mod's machine.
    fn registry_entries(&self, registry: &str) -> Option<Vec<mod_api::Identifier>> {
        (registry == "minecraft:recipe_type").then(|| {
            let mut t: Vec<String> = self.recipes.iter().map(|r| r.kind.clone()).collect();
            t.push("minecraft:smoking".into()); // a type with no recipes
            t.sort();
            t.dedup();
            t.iter()
                .map(|k| mod_api::Identifier::parse(k).unwrap())
                .collect()
        })
    }
}
impl ConfigHost for Game {
    fn setting(&self, _: &str, _: &str) -> Option<String> {
        None
    }
    fn data_files(&self) -> &'static dyn ConfigFiles {
        self.files
    }
}
mod_api::impl_host_areas!(Game, except(recipes, keys, config));

impl ClientHost for Game {}
impl EffectsClientHost for Game {
    fn play_local_sound(&self, _: &mod_api::SoundPlay, _: u32) -> Option<mod_api::SoundRef> {
        None
    }
}
impl RecipesClientHost for Game {
    fn panel_items(&mut self, mod_id: &str, items: Vec<Stack>) {
        assert_eq!(mod_id, MOD_ID);
        self.shown
            .push(Shown::Items(items.iter().map(|s| id_of(s.item)).collect()));
    }
    fn panel_style(&mut self, _: &str, style: PanelStyle) {
        self.shown.push(Shown::Style(style));
    }
    fn transfer_recipe_id(&mut self, recipe: &str, max: bool) {
        self.shown.push(Shown::Transfer(recipe.into(), max));
    }
}
impl ItemsClientHost for Game {
    fn hover_name(&self, stack: &ItemStack) -> String {
        let id = id_of(stack.item());
        crate::jei::model::title_case(id.split(':').nth(1).unwrap())
    }
    fn give(&mut self, item: ItemKey, count: u32) -> Result<(), String> {
        self.shown.push(Shown::Give(id_of(item), count));
        Ok(())
    }
}
impl ConfigClientHost for Game {
    fn setting_bool(&self, key: &str) -> Option<bool> {
        (key == "cheat_mode").then_some(self.cheat)
    }
}
mod_api::impl_client_host_areas!(Game, except(recipes, items, config, effects));

// ---------------------------------------------------------------- a fake draw context

/// Records what the mod draws.
#[derive(Default)]
struct Draw {
    items: Vec<(String, [f32; 2], Option<String>)>,
    texts: Vec<String>,
    tooltips: Vec<Vec<String>>,
}

impl DrawContext for Draw {
    fn sprite(&mut self, _: &str, _: [f32; 4], _: [f32; 4], _: Option<u32>) -> bool {
        false
    }
    fn size(&self) -> [f32; 2] {
        SCREEN
    }
    fn item(&mut self, item: ItemKey, at: [f32; 2], _size: f32) -> bool {
        self.items.push((id_of(item), at, None));
        true
    }
    fn gui_draw_item_with(&mut self, stack: &ItemStack, at: [f32; 2], text: Option<&str>) {
        self.items
            .push((id_of(stack.item()), at, text.map(str::to_string)));
    }
    fn fill(&mut self, _rect: [f32; 4], _argb: u32) {}
    fn text(&mut self, text: &str, _at: [f32; 2], _argb: u32, _shadow: bool) {
        self.texts.push(text.to_string());
    }
    fn text_width(&self, text: &str) -> f32 {
        text.len() as f32 * 6.0
    }
    fn gui_tooltip(&mut self, lines: &[Text], _at: [f32; 2]) -> Result<(), TextFormError> {
        self.tooltips.push(lines.iter().map(plain).collect());
        Ok(())
    }
}

impl Draw {
    fn has_text(&self, t: &str) -> bool {
        self.texts.iter().any(|x| x == t)
    }
    /// Where an item was drawn (first time), the pointer placed on it.
    fn at(&self, item: &str) -> [f32; 2] {
        let (_, p, _) = self
            .items
            .iter()
            .find(|(i, _, _)| i == item)
            .unwrap_or_else(|| panic!("{item} not drawn: {:?}", self.items));
        [p[0] + 4.0, p[1] + 4.0]
    }
    fn drawn(&self) -> Vec<String> {
        self.items.iter().map(|(i, _, _)| i.clone()).collect()
    }
}

// ---------------------------------------------------------------- the scenario

const SCREEN: [f32; 2] = [400.0, 240.0];
/// A 176x166 container centred on a 400x240 GUI.
const CONTAINER: [f32; 4] = [112.0, 37.0, 176.0, 166.0];

fn tick(game: &mut Game) {
    Jei.client_tick_post(game, &mut ClientTickPostEvent {});
}

fn join() -> Game {
    let mut game = Game::new();
    Jei.client_player_logging_in(
        &mut game,
        &mut ClientPlayerLoggingInEvent {
            player_id: 1,
            uuid: 1,
        },
    );
    tick(&mut game);
    game
}

fn panel(game: &mut Game, event: PanelEvent) {
    Jei.panel_event(
        game,
        &mut PanelEventEvent {
            mod_id: MOD_ID,
            event: &event,
        },
    );
}

fn press(game: &mut Game, key: &str, item: &str) {
    let stack = Stack {
        item: self::key(item),
        count: 1,
        components: String::new(),
    };
    panel(
        game,
        PanelEvent::Key {
            key: format!("key.keyboard.{key}"),
            stack,
        },
    );
}

fn click_item(game: &mut Game, item: &str, right: bool) {
    let index = game.last_items().iter().position(|i| i == item).unwrap() as u32;
    panel(game, PanelEvent::Clicked { index, right });
}

fn render(game: &Game, mouse: [f32; 2]) -> Draw {
    let mut d = Draw::default();
    with_state(|s| on_render(game, &mut d, s, CONTAINER, mouse)).unwrap();
    d
}

fn click(game: &Game, at: [f32; 2], button: i32, modifiers: u32) -> bool {
    with_state(|s| on_click(game, s, CONTAINER, at, button, modifiers)).unwrap()
}

fn screen_key(game: &Game, at: [f32; 2], key: &str, modifiers: u32) -> bool {
    with_state(|s| {
        on_key(
            game,
            s,
            CONTAINER,
            at,
            &format!("key.keyboard.{key}"),
            modifiers,
        )
    })
    .unwrap()
}

fn page() -> Option<Page> {
    with_state(|s| s.page.clone()).unwrap()
}

fn geometry() -> window::Geometry {
    with_state(|s| {
        let (v, p) = (s.viewer.as_ref().unwrap(), s.page.as_ref().unwrap());
        page_view(v, p, CONTAINER, 240.0).unwrap().geometry
    })
    .unwrap()
}

fn centre(r: [f32; 4]) -> [f32; 2] {
    [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
}

#[test]
fn jei_in_a_fake_game() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut game = join();

    // Joining: JEI's classic look and every item but air, in registry order.
    assert_eq!(
        game.shown[0],
        Shown::Style(PanelStyle::Classic {
            centred_search: false,
            window_width: 0
        })
    );
    assert_eq!(game.last_items().len(), ITEMS.len() - 1);
    assert_eq!(game.last_items()[0], "minecraft:stick");

    // Search: JEI's syntax filters the list.
    panel(&mut game, PanelEvent::Search("@examplemod".into()));
    assert_eq!(
        game.last_items(),
        [
            "examplemod:ruby",
            "examplemod:ruby_sword",
            "examplemod:zinc_ingot",
            "examplemod:brass_ingot",
            "examplemod:ruby_planks"
        ]
    );
    panel(&mut game, PanelEvent::Search("ingot -brass".into()));
    assert_eq!(
        game.last_items(),
        [
            "minecraft:iron_ingot",
            "examplemod:zinc_ingot",
            "minecraft:copper_ingot"
        ]
    );
    panel(&mut game, PanelEvent::Search("".into()));

    // No recipe screen yet: nothing drawn over the container, clicks reach it.
    assert!(render(&game, [200.0, 100.0]).items.is_empty());
    assert!(!click(&game, [200.0, 100.0], 0, 0));

    // Left click on another mod's item: its crafting recipe, drawn over the container.
    click_item(&mut game, "examplemod:ruby_sword", false);
    assert_eq!(page().unwrap().focus, "examplemod:ruby_sword");
    let d = render(&game, [0.0, 0.0]);
    assert!(d.has_text("Crafting"));
    assert_eq!(
        d.drawn(),
        [
            "minecraft:crafting_table",
            "examplemod:ruby",
            "examplemod:ruby",
            "minecraft:stick",
            "examplemod:ruby_sword"
        ]
    );
    // The pattern's middle column, inside the container's box.
    let ruby = d.at("examplemod:ruby");
    let stick = d.at("minecraft:stick");
    assert_eq!(ruby[0], stick[0]);
    assert!(window::contains(CONTAINER, ruby) && window::contains(CONTAINER, stick));
    // Hover the output: name, "Recipe by" and the mod, like JEI's tooltip.
    let d = render(&game, d.at("examplemod:ruby_sword"));
    assert_eq!(
        d.tooltips,
        [vec![
            "Ruby Sword".to_string(),
            "Recipe by: examplemod".into(),
            "examplemod".into()
        ]]
    );
    // Clicks and keys on the recipe screen don't reach the container below (E would close it).
    assert!(click(
        &game,
        [CONTAINER[0] + 5.0, CONTAINER[1] + 150.0],
        0,
        0
    ));
    assert!(screen_key(&game, [0.0, 0.0], "e", 0));

    // "+" moves the ingredients into the grid (Shift: as many as possible) and closes the page.
    with_state(|s| {
        s.has_crafting_grid = true;
        s.has_3x3_grid = true;
    });
    let plus = geometry().placed[0].plus.unwrap();
    assert!(click(&game, centre(plus), 0, 1));
    tick(&mut game);
    assert!(
        game.shown
            .contains(&Shown::Transfer("examplemod:ruby_sword".into(), true))
    );
    assert_eq!(page(), None);

    // Right click on the stick slot: its uses, the other mod's sword among them; Backspace back.
    click_item(&mut game, "examplemod:ruby_sword", false);
    let d = render(&game, [0.0, 0.0]);
    assert!(click(&game, d.at("minecraft:stick"), 1, 0));
    let p = page().unwrap();
    assert_eq!((p.focus.as_str(), p.uses), ("minecraft:stick", true));
    let d = render(&game, [0.0, 0.0]);
    assert!(d.drawn().contains(&"examplemod:ruby_sword".to_string()));
    assert!(screen_key(&game, [0.0, 0.0], "backspace", 0));
    assert_eq!(page().unwrap().focus, "examplemod:ruby_sword");
    // R over a slot opens that item's recipes; the back button returns.
    let d = render(&game, [0.0, 0.0]);
    let stick = d.at("minecraft:stick");
    screen_key(&game, stick, "u", 0);
    assert!(page().unwrap().uses);
    let back_button = geometry().back;
    assert!(click(&game, centre(back_button), 0, 0));
    assert_eq!(page().unwrap().focus, "examplemod:ruby_sword");
    // Esc closes the recipe screen, not the container.
    assert!(screen_key(&game, [0.0, 0.0], "escape", 0));
    assert_eq!(page(), None);
    assert!(
        !screen_key(&game, [0.0, 0.0], "escape", 0),
        "then Esc reaches the container"
    );

    // R on iron: Smelting and Blasting tabs with the furnaces as icons, JEI's XP/time line.
    press(&mut game, "r", "minecraft:iron_ingot");
    let d = render(&game, [0.0, 0.0]);
    assert!(d.has_text("Smelting"));
    assert!(d.has_text("0.7 XP  10s"));
    // The active tab is painted last, but remains on the left.
    assert!(d.at("minecraft:furnace")[0] < d.at("minecraft:blast_furnace")[0]);
    assert!(d.drawn().contains(&"minecraft:raw_iron".to_string()));
    let tab = geometry().tabs[1];
    assert!(click(&game, centre(tab), 0, 0));
    let d = render(&game, [0.0, 0.0]);
    assert!(d.has_text("Blasting") && d.has_text("0.7 XP  5s"));

    // R on the other mod's machine product: its own tab, inputs, count and time.
    press(&mut game, "r", "examplemod:brass_ingot");
    let d = render(&game, [0.0, 0.0]);
    assert!(d.has_text("Mixing") && d.has_text("5s"));
    assert!(d.drawn().contains(&"minecraft:copper_ingot".to_string()));
    assert!(d.drawn().contains(&"examplemod:zinc_ingot".to_string()));
    assert!(
        d.items
            .iter()
            .any(|(i, _, n)| i == "examplemod:brass_ingot" && n.as_deref() == Some("2")),
        "count shown"
    );
    assert!(
        geometry().placed[0].plus.is_none(),
        "no + for a machine recipe"
    );

    // U on the other mod's planks (in minecraft:planks): vanilla recipes use them; the tag
    // slot cycles once a second through every plank.
    press(&mut game, "u", "examplemod:ruby_planks");
    let d = render(&game, [0.0, 0.0]);
    assert!(
        d.drawn().contains(&"minecraft:stick".to_string())
            && d.drawn().contains(&"minecraft:crafting_table".to_string())
    );
    let mut seen = BTreeSet::new();
    for _ in 0..3 {
        let frame = render(&game, [0.0, 0.0]);
        let planks = frame
            .items
            .iter()
            .find(|(id, at, _)| id.ends_with("_planks") && window::contains(CONTAINER, *at))
            .expect("planks in the recipe grid");
        seen.insert(planks.0.clone());
        for _ in 0..20 {
            tick(&mut game);
        }
    }
    assert_eq!(
        seen.len(),
        3,
        "oak, birch and ruby planks in turn: {seen:?}"
    );

    // U on the crafting table lists every crafting recipe; more than fit go to pages.
    press(&mut game, "u", "minecraft:crafting_table");
    let g = geometry();
    assert!(g.pages >= 2, "{} recipes per page", g.per_page);
    with_state(|s| on_scroll(s, CONTAINER, [200.0, 100.0], -1.0));
    assert_eq!(page().unwrap().page, 1);
    assert!(click(&game, centre(g.next), 0, 0));
    assert_eq!(page().unwrap().page, 0, "wraps round");
    with_state(close);

    // An item no recipe makes: nothing opens, as in JEI.
    press(&mut game, "r", "examplemod:ruby");
    assert_eq!(page(), None);

    // A bookmarks; the column is drawn left of the container; clicking one opens it.
    press(&mut game, "a", "minecraft:stick");
    press(&mut game, "a", "examplemod:ruby_sword");
    let saved = game
        .files
        .read(&ConfigPath::new(BOOKMARKS_FILE).unwrap())
        .unwrap();
    assert_eq!(
        String::from_utf8(saved).unwrap(),
        "minecraft:stick\nexamplemod:ruby_sword"
    );
    let d = render(&game, [0.0, 0.0]);
    let bookmarks: Vec<_> = d
        .items
        .iter()
        .filter(|(_, at, _)| at[0] < CONTAINER[0] && at[1] < 50.0)
        .map(|(id, _, _)| id.as_str())
        .collect();
    assert_eq!(bookmarks, ["minecraft:stick", "examplemod:ruby_sword"]);
    assert!(d.at("examplemod:ruby_sword")[0] < CONTAINER[0]);
    assert!(click(&game, d.at("examplemod:ruby_sword"), 0, 0));
    assert_eq!(page().unwrap().focus, "examplemod:ruby_sword");
    with_state(close);
    assert!(
        click(&game, d.at("minecraft:stick"), 0, MOD_SHIFT),
        "Shift+click removes"
    );
    let saved = game
        .files
        .read(&ConfigPath::new(BOOKMARKS_FILE).unwrap())
        .unwrap();
    assert_eq!(String::from_utf8(saved).unwrap(), "examplemod:ruby_sword");

    // Cheat mode (its setting on): left click gives a stack, right click one.
    game.cheat = true;
    click_item(&mut game, "minecraft:iron_ingot", false);
    assert_eq!(
        game.shown.last(),
        Some(&Shown::Give("minecraft:iron_ingot".into(), 64))
    );
    click_item(&mut game, "minecraft:iron_ingot", true);
    assert_eq!(
        game.shown.last(),
        Some(&Shown::Give("minecraft:iron_ingot".into(), 1))
    );
    game.cheat = false;

    // Ctrl+O hides the list (and the bookmarks), and shows it again.
    assert!(screen_key(&game, [0.0, 0.0], "o", MOD_CONTROL));
    tick(&mut game);
    assert!(game.last_items().is_empty());
    assert!(render(&game, [0.0, 0.0]).items.is_empty());
    screen_key(&game, [0.0, 0.0], "o", MOD_CONTROL);
    tick(&mut game);
    assert_eq!(game.last_items().len(), ITEMS.len() - 1);

    // The server sends its recipes (join, /reload): a data pack's new recipe shows, a removed
    // one is gone.
    game.recipes.retain(|r| r.id != "examplemod:ruby_sword");
    game.recipes.push(mod_api::Recipe::new(
        "mypack:cheap_ruby",
        "minecraft:crafting",
        Arc::new(serde_json::json!({"type":"minecraft:crafting_shapeless","ingredients":["minecraft:stick","minecraft:stick"],"result":{"id":"examplemod:ruby"}})),
    ));
    Jei.recipes_received(&mut game, &mut RecipesReceivedEvent { recipe_types: &[] });
    tick(&mut game);
    press(&mut game, "r", "examplemod:ruby");
    let d = render(&game, [0.0, 0.0]);
    // The bookmark column first, then the new recipe.
    assert_eq!(
        d.drawn(),
        [
            "examplemod:ruby_sword",
            "minecraft:crafting_table",
            "minecraft:stick",
            "minecraft:stick",
            "examplemod:ruby"
        ]
    );
    with_state(close);
    press(&mut game, "r", "examplemod:ruby_sword");
    assert_eq!(page(), None, "the removed recipe is gone");

    // Closing the container closes the recipe screen.
    press(&mut game, "r", "examplemod:ruby");
    with_state(close);
    assert_eq!(page(), None);

    // Bookmarks survive leaving and joining again (same data files).
    let files = game.files;
    Jei.client_player_logging_out(
        &mut game,
        &mut ClientPlayerLoggingOutEvent {
            player_id: Some(1),
            uuid: Some(1),
        },
    );
    let mut again = Game::new();
    again.files = files;
    Jei.client_player_logging_in(
        &mut again,
        &mut ClientPlayerLoggingInEvent {
            player_id: 1,
            uuid: 1,
        },
    );
    tick(&mut again);
    assert_eq!(
        with_state(|s| s.bookmarks.clone()).unwrap(),
        ["examplemod:ruby_sword"]
    );
}

#[test]
fn server_asks_for_every_recipe_type() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    // The server half's answer to datapack_sync: every registered type, the other mod's too.
    let game = Game::new();
    let types = recipe_types(&game);
    assert!(types.contains(&"examplemod:mixing".to_string()));
    assert!(types.contains(&"minecraft:smelting".to_string()));
    assert!(types.contains(&"minecraft:smoking".to_string()));
}
