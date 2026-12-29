//! Processing recipes selected by the game's active data packs. The caller
//! supplies one winning resource per path and the server's enabled mod IDs.
use crate::{industry, slicer};
use std::{collections::BTreeMap, sync::Arc};

pub mod column;
pub mod enchanter;
pub mod energiser;
pub mod grindstone;
pub mod lantern;
pub mod medium_engine;
pub mod printer;
mod small_engine;
mod tank;
mod timed;
pub use small_engine::{
    MediumEngineData, PoweredShaft, SmallEngineData, SmallEngineDrive, SmallEngineMount,
};
pub use timed::{DistillationTankData, Heat, MachineClock, MachineTick};

// Enchantment Industry's ExperienceHelper, shared by the Printer and Blaze Enchanter.
fn experience_for_next_level(level: i32) -> Option<i32> {
    match level {
        ..0 => None,
        0..15 => Some(level * 2 + 7),
        15..30 => Some(level * 5 - 38),
        _ => Some(level.checked_mul(9)? - 158),
    }
}

#[derive(Default, Debug)]
pub struct Recipes {
    machines: BTreeMap<String, Arc<industry::Recipe>>,
    cuts: BTreeMap<String, CutWinner>,
}

/// One intentionally narrow native recipe path.
struct Category<'a> {
    resource_owner: &'a str,
    recipe_owner: &'a str,
    kind: &'a str,
    cut_key: Option<String>,
    priority: u8,
}

#[derive(Debug)]
struct CutWinner {
    priority: u8,
    cut: Option<slicer::Cut>,
}

/// The same scope as the offline JAR census. The game also checks each
/// winning resource's type: sharing a directory does not make a recipe ours.
fn category(path: &str) -> Option<Category<'_>> {
    let (owner, rest) = path.strip_prefix("data/")?.split_once("/recipe/")?;
    let rest = rest.strip_suffix(".json")?;
    if owner == "farmersdelight" {
        let (kind, file) = rest.split_once('/')?;
        if kind != "cutting" || file.contains('/') || !valid_file(file) {
            return None;
        }
        return Some(Category {
            resource_owner: owner,
            recipe_owner: owner,
            kind,
            cut_key: Some(file.to_owned()),
            priority: 1,
        });
    }
    if owner == "createfood" {
        // Imported foreign-namespace replacements live in this private path.
        // Their canonical filename shadows Farmer's Delight's same-named cut.
        if let Some(file) = rest.strip_prefix("tachyon/farmersdelight/cutting/")
            && !file.contains('/')
            && valid_file(file)
        {
            return Some(Category {
                resource_owner: owner,
                recipe_owner: "farmersdelight",
                kind: "cutting",
                cut_key: Some(file.to_owned()),
                priority: 2,
            });
        }
        // CreateFood's own nested recipes are additions with a different tool
        // schema and opt-in conditions, so they do not enter the native cutter.
        return None;
    }
    let (kind, file) = rest.split_once('/')?;
    if !valid_file(file) {
        return None;
    }
    match (owner, kind) {
        ("create_new_age", "energising")
        | ("createdieselgenerators", "distillation")
        | (
            "petrochem",
            "distilling" | "diesel_engine_fuel" | "gasoline_engine_fuel" | "turbine_fuel",
        )
        | ("create_dragons_plus", "ending" | "freezing")
        | ("create_enchantment_industry", "grinding") => Some(Category {
            resource_owner: owner,
            recipe_owner: owner,
            kind,
            cut_key: None,
            priority: 0,
        }),
        _ => None,
    }
}

fn valid_file(file: &str) -> bool {
    file.split('/').all(|segment| {
        !matches!(segment, "" | "." | "..")
            && segment
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
    })
}

impl Recipes {
    /// `DataStore.files` uses `recipe/<namespace>:<path>` keys. Translate them
    /// to the importer's canonical resource paths before choosing a recipe.
    /// Only the top layer may win, including when that layer fails to decode.
    pub fn from_resolved_files(
        files: &[(String, Vec<Vec<u8>>)],
        loaded: impl Fn(&str) -> bool,
    ) -> (Self, Vec<(String, String)>) {
        let mut recipes = Self::default();
        let mut diagnostics = Vec::new();
        for (key, layers) in files {
            let Some((namespace, id)) = key.strip_prefix("recipe/").and_then(|k| k.split_once(':'))
            else {
                continue;
            };
            let Some(bytes) = layers.last() else {
                continue;
            };
            let path = format!("data/{namespace}/recipe/{id}.json");
            if let Err(error) = recipes.load(&path, bytes, &loaded) {
                diagnostics.push((path, error));
            }
        }
        (recipes, diagnostics)
    }

    fn inactive_cut(&mut self, key: &str, priority: u8) {
        let priority = self
            .cuts
            .get(key)
            .map_or(priority, |winner| winner.priority.max(priority));
        self.cuts.insert(
            key.to_owned(),
            CutWinner {
                priority,
                cut: None,
            },
        );
    }

    pub fn accepts(path: &str) -> bool {
        category(path).is_some()
    }

    /// Inactive or unsupported winners must not leave a lower-priority
    /// version active. Malformed supported data is reported per resource.
    pub fn load(
        &mut self,
        path: &str,
        bytes: &[u8],
        loaded: impl Fn(&str) -> bool,
    ) -> Result<bool, String> {
        let Some(category) = category(path) else {
            return Ok(false);
        };
        let cutter_dependencies_loaded = category.recipe_owner != "farmersdelight"
            || (loaded("farmersdelight") && loaded("sliceanddice"));
        if !loaded(category.resource_owner) {
            if let Some(key) = category.cut_key.as_deref() {
                if !cutter_dependencies_loaded {
                    // Both cutting sources depend on Farmer's Delight and
                    // Slice & Dice. Keep the highest-priority inactive winner
                    // until an eligible source is loaded in this reload.
                    self.inactive_cut(key, category.priority);
                } else if self
                    .cuts
                    .get(key)
                    .is_some_and(|winner| winner.priority == category.priority)
                {
                    // Only this source went away. Preserve an eligible lower-
                    // priority base cut that may already have been loaded.
                    self.cuts.remove(key);
                }
            } else {
                self.machines.remove(path);
            }
            return Ok(false);
        }
        if !cutter_dependencies_loaded {
            if let Some(key) = category.cut_key.as_deref() {
                self.inactive_cut(key, category.priority);
            } else {
                self.machines.remove(path);
            }
            return Ok(false);
        }
        // Claim the path before decoding: an invalid replacement must also
        // mask the previous recipe. Skip lower-priority cuts altogether.
        if let Some(key) = category.cut_key.as_deref() {
            if self
                .cuts
                .get(key)
                .is_some_and(|winner| winner.priority > category.priority)
            {
                return Ok(false);
            }
            self.inactive_cut(key, category.priority);
        } else {
            self.machines.remove(path);
        }
        let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if value["type"] != format!("{}:{}", category.recipe_owner, category.kind)
            || value.get("fabric:load_conditions").is_some()
        {
            return Ok(false);
        }
        if let Some(key) = category.cut_key {
            if value.get("neoforge:conditions").is_some() {
                return Ok(false);
            }
            let Some(cut) = slicer::Cut::parse_with_tags(bytes)? else {
                return Ok(false);
            };
            self.cuts.insert(
                key,
                CutWinner {
                    priority: category.priority,
                    cut: Some(cut),
                },
            );
        } else {
            let Some(recipe) = industry::Recipe::parse(bytes, loaded)? else {
                return Ok(false);
            };
            self.machines.insert(path.to_owned(), Arc::new(recipe));
        }
        Ok(true)
    }

    pub fn machines(&self) -> impl Iterator<Item = &industry::Recipe> {
        self.machines.values().map(Arc::as_ref)
    }

    pub fn cuts(&self) -> impl Iterator<Item = &slicer::Cut> {
        self.cuts.values().filter_map(|winner| winner.cut.as_ref())
    }

    pub fn machine_count(&self) -> usize {
        self.machines.len()
    }
    pub fn cut_count(&self) -> usize {
        self.cuts
            .values()
            .filter(|winner| winner.cut.is_some())
            .count()
    }
    pub fn machine(&self, path: &str) -> Option<&industry::Recipe> {
        self.machines.get(path).map(Arc::as_ref)
    }
    pub fn cut(&self, path: &str) -> Option<&slicer::Cut> {
        self.cuts.get(path).and_then(|winner| winner.cut.as_ref())
    }

    /// Exact ingredients only, for hosts without an item tag registry.
    pub fn find_cut(&self, input: &str, tool_tag: &str) -> Option<&slicer::Cut> {
        self.cuts()
            .find(|r| r.tool_tag() == tool_tag && r.matches_input(input, |_, _| false))
    }

    /// Check both stacks against the active item registry. A tool may belong
    /// to more than one tag, so keep the same resource path order for all.
    pub fn find_cut_with_tags(
        &self,
        input_id: &str,
        tool_id: &str,
        tag_matches: impl Fn(&str, &str) -> bool,
    ) -> Option<&slicer::Cut> {
        self.cuts().find(|cut| {
            cut.matches_input(input_id, &tag_matches) && tag_matches(cut.tool_tag(), tool_id)
        })
    }

    pub fn find_machine(
        &self,
        mode: industry::Mode,
        input: &str,
        tag_matches: impl Fn(&str, &str) -> bool,
    ) -> Option<&industry::Recipe> {
        self.selected_machine(mode, input, tag_matches)
            .map(Arc::as_ref)
    }

    fn selected_machine(
        &self,
        mode: industry::Mode,
        input: &str,
        tag_matches: impl Fn(&str, &str) -> bool,
    ) -> Option<&Arc<industry::Recipe>> {
        self.machines
            .values()
            .find(|r| r.mode() == mode && r.matches_input(input, &tag_matches))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_files_use_only_the_top_layer_and_report_bad_winners() {
        let cut = br#"{"type":"farmersdelight:cutting","ingredients":[{"item":"minecraft:beef"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"farmersdelight:minced_beef","count":2}}]}"#;
        let files = vec![
            (
                "recipe/farmersdelight:cutting/beef".to_owned(),
                vec![cut.to_vec(), b"{".to_vec()],
            ),
            (
                "recipe/create_dragons_plus:freezing/pear".to_owned(),
                vec![
                    br#"{"type":"create_dragons_plus:freezing",
                    "ingredients":[{"item":"orchard:pear"}],"results":[{"id":"orchard:frozen"}]}"#
                        .to_vec(),
                ],
            ),
            (
                "recipe/other:freezing/pear".to_owned(),
                vec![b"not native recipe data".to_vec()],
            ),
            (
                "loot_table/create_dragons_plus:freezing/pear".to_owned(),
                vec![b"also not a recipe".to_vec()],
            ),
            (
                "recipe/create_dragons_plus:freezing/missing".to_owned(),
                vec![],
            ),
        ];
        let (recipes, diagnostics) = Recipes::from_resolved_files(&files, |_| true);
        assert_eq!(recipes.cut_count(), 0);
        assert_eq!(recipes.machine_count(), 1);
        assert!(
            recipes
                .machine("data/create_dragons_plus/recipe/freezing/pear.json")
                .is_some()
        );
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].0,
            "data/farmersdelight/recipe/cutting/beef.json"
        );
    }

    #[test]
    fn resolved_createfood_override_masks_only_when_its_owner_is_active() {
        let files = vec![
            (
                "recipe/createfood:tachyon/farmersdelight/cutting/beef".to_owned(),
                vec![br#"{"type":"farmersdelight:cutting","neoforge:conditions":[{"type":"neoforge:false"}]}"#.to_vec()],
            ),
            (
                "recipe/farmersdelight:cutting/beef".to_owned(),
                vec![br#"{"type":"farmersdelight:cutting","ingredients":[{"item":"minecraft:beef"}],
                    "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
                    "result":[{"item":{"id":"farmersdelight:minced_beef","count":2}}]}"#.to_vec()],
            ),
        ];
        let (with, errors) = Recipes::from_resolved_files(&files, |_| true);
        assert!(errors.is_empty());
        assert!(with.cut("beef").is_none());
        let (without, errors) = Recipes::from_resolved_files(&files, |id| id != "createfood");
        assert!(errors.is_empty());
        assert_eq!(without.cut("beef").unwrap().input(), "minecraft:beef");
    }

    #[test]
    fn matching_winning_recipe_applies_mode_and_dependency_checks() {
        let mut recipes = Recipes::default();
        let path = "data/create_dragons_plus/recipe/freezing/compat/fruit.json";
        let recipe = br#"{"type":"create_dragons_plus:freezing",
            "neoforge:conditions":[{"type":"neoforge:mod_loaded","modid":"orchard"}],
            "ingredients":[{"tag":"orchard:fruit"}],"results":[{"id":"orchard:frozen"}]}"#;
        assert!(!recipes.load(path, recipe, |m| m != "orchard").unwrap());
        assert!(recipes.load(path, recipe, |_| true).unwrap());
        assert!(
            recipes
                .find_machine(industry::Mode::Ending, "orchard:pear", |_, _| true)
                .is_none()
        );
        let matches = |tag: &str, id: &str| tag == "orchard:fruit" && id == "orchard:pear";
        let r = recipes
            .find_machine(industry::Mode::Freezing, "orchard:pear", matches)
            .unwrap();
        let mut input = industry::Product {
            id: "orchard:pear".into(),
            amount: 1,
        };
        let mut out = [industry::Output {
            capacity: 1,
            contents: None,
        }];
        r.process(
            industry::Mode::Freezing,
            &mut input,
            &mut 0,
            &mut out,
            matches,
        )
        .unwrap();
        assert_eq!(input.amount, 0);
        assert_eq!(out[0].contents.as_ref().unwrap().id, "orchard:frozen");
        assert_eq!(r.input(), ("orchard:fruit", true));
        assert!(
            recipes
                .machines()
                .any(|recipe| recipe.mode() == industry::Mode::Freezing)
        );
        assert!(
            !recipes
                .load(path, br#"{"type":"other:custom"}"#, |_| true)
                .unwrap()
        );
        assert!(recipes.machine(path).is_none());
        assert!(!Recipes::accepts(
            "data/create_dragons_plus/recipe/freezing/../outside.json"
        ));
    }

    #[test]
    fn malformed_machine_replacement_disables_the_last_successful_recipe() {
        let path = "data/create_dragons_plus/recipe/freezing/fruit.json";
        let recipe = br#"{"type":"create_dragons_plus:freezing",
            "ingredients":[{"item":"orchard:pear"}],"results":[{"id":"orchard:frozen"}]}"#;
        let mut recipes = Recipes::default();
        for bad in [
            b"{".as_slice(),
            br#"{"type":"create_dragons_plus:freezing"}"#,
        ] {
            assert!(recipes.load(path, recipe, |_| true).unwrap());
            assert!(recipes.load(path, bad, |_| true).is_err());
            assert!(recipes.machine(path).is_none());
            assert_eq!(recipes.machine_count(), 0);
        }
    }

    #[test]
    fn malformed_cut_masks_a_previous_winner_in_either_load_order() {
        let path = "data/farmersdelight/recipe/cutting/beef.json";
        let overlay = "data/createfood/recipe/tachyon/farmersdelight/cutting/beef.json";
        let recipe = br#"{"type":"farmersdelight:cutting","ingredients":[{"item":"minecraft:beef"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"farmersdelight:minced_beef","count":2}}]}"#;
        let mut recipes = Recipes::default();
        assert!(recipes.load(path, recipe, |_| true).unwrap());
        assert!(recipes.load(path, b"{", |_| true).is_err());
        assert_eq!(recipes.cut_count(), 0);
        assert!(recipes.load(path, recipe, |_| true).unwrap());
        assert!(recipes.load(overlay, b"{", |_| true).is_err());
        assert!(!recipes.load(path, recipe, |_| true).unwrap());
        assert_eq!(recipes.cut_count(), 0);
        assert!(recipes.load(overlay, recipe, |_| true).unwrap());
        assert!(!recipes.load(path, b"{", |_| true).unwrap());
        assert_eq!(recipes.cut_count(), 1);
    }

    #[test]
    fn dough_needs_the_active_ingredient_and_mounted_tool_tags() {
        let path = "data/farmersdelight/recipe/cutting/tag_dough.json";
        let recipe = br#"{"type":"farmersdelight:cutting","ingredients":[{"tag":"c:foods/dough"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"farmersdelight:raw_pasta","count":1}}]}"#;
        let mut recipes = Recipes::default();
        assert!(recipes.load(path, recipe, |_| true).unwrap());
        let dough = "farmersdelight:wheat_dough";
        let knife = "farmersdelight:iron_knife";
        let tags = |tag: &str, id: &str| {
            (tag == "c:foods/dough" && id == dough) || (tag == "c:tools/knife" && id == knife)
        };
        assert!(recipes.find_cut("c:foods/dough", "c:tools/knife").is_none());
        assert!(
            recipes
                .find_cut_with_tags("minecraft:wheat", knife, tags)
                .is_none()
        );
        assert!(
            recipes
                .find_cut_with_tags(dough, "minecraft:iron_axe", tags)
                .is_none()
        );
        let cut = recipes.find_cut_with_tags(dough, knife, tags).unwrap();
        let mut machine = slicer::Slicer {
            input: slicer::Product {
                id: dough.into(),
                count: 2,
            },
            tool_tag: cut.tool_tag().into(),
            durability: 4,
            outputs: vec![None],
        };
        let before = machine.clone();
        // A changed ingredient tag between lookup and completion cancels the cut.
        assert!(
            machine
                .complete_with_tags(cut, 32.0, |_, _| false, |_| 64, || unreachable!())
                .is_err()
        );
        assert_eq!(machine, before);
        machine
            .complete_with_tags(cut, 32.0, tags, |_| 64, || unreachable!())
            .unwrap();
        assert_eq!((machine.input.count, machine.durability), (1, 3));
        let pasta = machine.outputs[0].as_ref().unwrap();
        assert_eq!(
            (pasta.id.as_str(), pasta.count),
            ("farmersdelight:raw_pasta", 1)
        );
    }

    #[test]
    fn createfood_winner_is_gated_and_shadows_the_original_cut() {
        let base_path = "data/farmersdelight/recipe/cutting/beef.json";
        let overlay_path = "data/createfood/recipe/tachyon/farmersdelight/cutting/beef.json";
        let base = br#"{"type":"farmersdelight:cutting","ingredients":[{"item":"minecraft:beef"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"farmersdelight:minced_beef","count":2}}]}"#;
        let overlay = br#"{"type":"farmersdelight:cutting","neoforge:conditions":[{"type":"createfood:enabled","id":"beef_cuts"}],
            "ingredients":[{"item":"minecraft:beef"}],"tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"createfood:beef_cuts","count":2}}]}"#;
        assert!(Recipes::accepts(overlay_path));
        let all = |_: &str| true;
        let only_native = |id: &str| id != "createfood";

        let mut disabled_overlay = Recipes::default();
        assert!(
            !disabled_overlay
                .load(overlay_path, overlay, only_native)
                .unwrap()
        );
        assert!(disabled_overlay.load(base_path, base, all).unwrap());
        assert_eq!(disabled_overlay.cut_count(), 1);

        for overlay_first in [false, true] {
            let mut recipes = Recipes::default();
            if overlay_first {
                assert!(!recipes.load(overlay_path, overlay, all).unwrap());
                assert!(!recipes.load(base_path, base, all).unwrap());
            } else {
                assert!(recipes.load(base_path, base, all).unwrap());
                assert!(!recipes.load(overlay_path, overlay, all).unwrap());
            }
            assert_eq!(recipes.cut_count(), 0);
            assert!(recipes.cuts().next().is_none());
            assert!(
                recipes
                    .find_cut("minecraft:beef", "c:tools/knife")
                    .is_none()
            );
        }

        let enabled = br#"{"type":"farmersdelight:cutting","ingredients":[{"item":"minecraft:beef"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"createfood:beef_cuts","count":2},"chance":0.5}]}"#;
        let mut recipes = Recipes::default();
        assert!(recipes.load(base_path, base, all).unwrap());
        assert!(recipes.load(overlay_path, enabled, all).unwrap());
        let cut = recipes.cut("beef").unwrap();
        assert_eq!(
            cut.outputs().collect::<Vec<_>>(),
            [("createfood:beef_cuts", 2, 0.5)]
        );
    }

    #[test]
    fn conditional_replacement_never_revives_lower_priority_cut() {
        let mut recipes = Recipes::default();
        let path = "data/farmersdelight/recipe/cutting/plant.json";
        let cut=br#"{"type":"farmersdelight:cutting","ingredients":[{"item":"example:plant"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"example:leaf","count":2}}]}"#;
        assert!(!recipes.load(path, cut, |m| m != "sliceanddice").unwrap());
        assert!(recipes.load(path, cut, |_| true).unwrap());
        assert!(
            recipes
                .find_cut("example:plant", "minecraft:axes")
                .is_none()
        );
        assert!(recipes.find_cut("example:plant", "c:tools/knife").is_some());
        let off=br#"{"type":"farmersdelight:cutting","neoforge:conditions":[{"type":"neoforge:false"}]}"#;
        assert!(!recipes.load(path, off, |_| true).unwrap());
        assert_eq!(recipes.cut_count(), 0);
        assert!(
            !recipes
                .load("data/other/recipe/cutting/test.json", b"not JSON", |_| true)
                .unwrap()
        );
    }
    #[test]
    fn dependency_disabled_reload_keeps_winner_inactive_then_allows_base_cut() {
        let base_path = "data/farmersdelight/recipe/cutting/beef.json";
        let overlay_path = "data/createfood/recipe/tachyon/farmersdelight/cutting/beef.json";
        let base = br#"{"type":"farmersdelight:cutting","ingredients":[{"item":"minecraft:beef"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"farmersdelight:minced_beef","count":2}}]}"#;
        let overlay = br#"{"type":"farmersdelight:cutting","ingredients":[{"item":"minecraft:beef"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"createfood:beef_cuts","count":2}}]}"#;
        let all = |_: &str| true;
        let without_slice_and_dice = |id: &str| id != "sliceanddice";
        let without_createfood = |id: &str| id != "createfood";

        let mut recipes = Recipes::default();
        assert!(recipes.load(base_path, base, all).unwrap());
        assert!(recipes.load(overlay_path, overlay, all).unwrap());
        assert_eq!(recipes.cut_count(), 1);
        assert!(
            recipes
                .cut("beef")
                .unwrap()
                .outputs()
                .any(|(id, _, _)| id == "createfood:beef_cuts")
        );

        // A dependency-disabled reload must clear the prior winner, including
        // when both resource paths are visited in the same reload.
        assert!(
            !recipes
                .load(base_path, base, without_slice_and_dice)
                .unwrap()
        );
        assert!(
            !recipes
                .load(overlay_path, overlay, without_slice_and_dice)
                .unwrap()
        );
        assert_eq!(recipes.cut_count(), 0);
        assert!(recipes.cuts().next().is_none());

        // Once CreateFood is unloaded and the cutter dependencies are back,
        // Farmer's Delight's eligible base recipe can become active again.
        assert!(
            !recipes
                .load(overlay_path, overlay, without_createfood)
                .unwrap()
        );
        assert!(recipes.load(base_path, base, all).unwrap());
        assert_eq!(recipes.cut_count(), 1);
        assert!(
            recipes
                .cut("beef")
                .unwrap()
                .outputs()
                .any(|(id, _, _)| id == "farmersdelight:minced_beef")
        );
    }
}
