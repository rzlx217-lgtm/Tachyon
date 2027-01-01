//! What the pack says about its mods from outside their jars, applied to a carried mod:
//! the removal filters (disable data packs, Reliable Remover) and the recipes a mod adds
//! under another mod's namespace.
use crate::{carry, zip_intake};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

const FILE: &str = "removals.json";

/// What the pack removes. Ids are `namespace:path`.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Removals {
    /// Recipes a data pack of the pack's replaces with nothing.
    pub recipes: BTreeSet<String>,
    /// Items Reliable Remover hides: no recipe makes them.
    pub items: BTreeSet<String>,
    pub enchantments: BTreeSet<String>,
}

/// `data/<ns>/recipe/<path>.json` (or 1.20's `recipes`) as `ns:path`.
fn recipe_id(name: &str) -> Option<String> {
    let (ns, rest) = name.strip_prefix("data/")?.split_once('/')?;
    let path = rest
        .strip_prefix("recipe/")
        .or_else(|| rest.strip_prefix("recipes/"))?
        .strip_suffix(".json")?;
    Some(format!("{ns}:{path}"))
}

/// A recipe file that only takes another away: `{}`, or one that never loads.
fn disables(bytes: &[u8]) -> bool {
    let Some(Value::Object(o)) = carry::lenient_json(bytes) else {
        return false;
    };
    let never = o
        .get("neoforge:conditions")
        .and_then(Value::as_array)
        .is_some_and(|l| l.iter().any(|c| c["type"] == "neoforge:false"));
    o.is_empty() || never
}

fn strings(v: &Value) -> impl Iterator<Item = String> + '_ {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
}

impl Removals {
    /// Reads the filters of the game folder `game`.
    pub fn read(game: &Path) -> Removals {
        let mut removals = Removals::default();
        let config = game.join("config");
        if let Some(v) = read_json(&config.join("reliable_remover.json"))
            && v["removeRecipes"] != false
        {
            removals.items.extend(strings(&v["blacklistedItems"]));
        }
        for file in list(&config.join("reliable_remover")) {
            if file.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(v) = read_json(&file) else { continue };
            let rules = match v {
                Value::Array(a) => a,
                v => vec![v],
            };
            for rule in &rules {
                match rule["action"].as_str() {
                    Some("remove") => removals.items.extend(strings(&rule["items"])),
                    Some("remove_enchantment") => {
                        removals.enchantments.extend(strings(&rule["items"]));
                    }
                    _ => {}
                }
            }
        }
        // Paxi's packs load above the instance's own, but a file that disables a recipe
        // counts from either.
        for folder in ["datapacks", "config/paxi/datapacks"] {
            for pack in list(&game.join(folder)) {
                removals.read_pack(&pack);
            }
        }
        removals
    }

    /// One data pack zip. A pack that cannot be read removes nothing.
    fn read_pack(&mut self, path: &Path) {
        if path.extension().is_none_or(|e| e != "zip") {
            return;
        }
        let Ok(mut zip) = fs::File::open(path)
            .map_err(|e| e.to_string())
            .and_then(|f| zip_intake::open(f).map_err(|e| e.to_string()))
        else {
            return;
        };
        let names: Vec<String> = zip
            .file_names()
            .filter_map(Result::ok)
            .map(|n| n.into_owned())
            .filter(|n| recipe_id(n).is_some())
            .collect();
        let mut budget = crate::entry::Budget::archive();
        for name in names {
            let Ok(mut entry) = zip.by_name(&name) else {
                continue;
            };
            let size = entry.size();
            let Ok(bytes) = budget.read(&mut entry, size, crate::entry::MAX_TEXT) else {
                continue;
            };
            if let Some(id) = recipe_id(&name).filter(|_| disables(&bytes)) {
                self.recipes.insert(id);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Removals::default()
    }

    /// `<work>/removals.json`, written at import.
    pub fn save(&self, work: &Path) -> Result<(), String> {
        crate::pipeline::write_json(&work.join(FILE), self)
    }

    pub fn load(work: &Path) -> Removals {
        crate::pipeline::read_json(&work.join(FILE)).unwrap_or_default()
    }

    /// Whether the pack removes this recipe, by its id or by what it makes.
    fn takes(&self, id: &str, recipe: &Value) -> bool {
        let made = |r: &Value| {
            r.as_str()
                .or_else(|| r["id"].as_str())
                .or_else(|| r["item"].as_str())
                .or_else(|| r["item"]["id"].as_str())
                .is_some_and(|i| self.items.contains(i))
        };
        self.recipes.contains(id)
            || made(&recipe["result"])
            || recipe["results"]
                .as_array()
                .is_some_and(|l| l.iter().any(made))
    }

    /// Takes what the pack removes out of the carried mod in `out`, into `outside/`.
    /// Returns the files taken, as paths below `carry/`.
    pub fn apply(&self, out: &Path) -> Result<Vec<String>, String> {
        let (inside, outside) = (out.join("carry"), out.join("outside"));
        let mut taken = Vec::new();
        if self.is_empty() {
            return Ok(taken);
        }
        for file in walk(&inside.join("data")) {
            let Some(name) = relative(&file, &inside) else {
                continue;
            };
            let mut parts = name.splitn(4, '/').skip(1);
            let (Some(ns), Some(kind), Some(rest)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let gone = match kind {
                "recipe" => {
                    // A recipe moved out of another namespace keeps the id it had there.
                    let id = match rest.strip_prefix("compat/").and_then(|r| r.split_once('/')) {
                        Some((from, path)) => format!("{from}:{path}"),
                        None => format!("{ns}:{rest}"),
                    };
                    let recipe = read_json(&file).unwrap_or_default();
                    self.takes(id.trim_end_matches(".json"), &recipe)
                }
                "enchantment" => self
                    .enchantments
                    .contains(&format!("{ns}:{}", rest.trim_end_matches(".json"))),
                "tags" if rest.starts_with("enchantment/") => {
                    self.untag(&file)?;
                    false
                }
                _ => false,
            };
            if gone {
                move_file(&file, &outside.join(&name))?;
                taken.push(name);
            }
        }
        taken.sort();
        Ok(taken)
    }

    /// Removed enchantments out of a tag: a tag naming a missing one fails to load.
    fn untag(&self, file: &Path) -> Result<(), String> {
        let Some(mut tag) = read_json(file) else {
            return Ok(());
        };
        let Some(values) = tag.get_mut("values").and_then(Value::as_array_mut) else {
            return Ok(());
        };
        let before = values.len();
        values.retain(|v| {
            let id = v.as_str().or_else(|| v["id"].as_str());
            id.is_none_or(|id| !self.enchantments.contains(id))
        });
        if values.len() != before {
            crate::pipeline::write_json(file, &tag)?;
        }
        Ok(())
    }
}

/// The recipes the carried mod `id` adds under the namespaces of other ported mods
/// (`data/create/recipe/...`), which a content mod may not hold, moved to
/// `data/<id>/recipe/compat/<ns>/`. One the other mod has itself (`theirs`) replaces it,
/// which a second copy would not: it stays outside, as does anything for vanilla's
/// namespace. Returns the jar entries moved.
pub fn adopt_recipes(
    out: &Path,
    id: &str,
    loaded: &dyn Fn(&str) -> bool,
    theirs: &dyn Fn(&str, &str) -> bool,
) -> Result<Vec<String>, String> {
    let (inside, outside) = (out.join("carry"), out.join("outside"));
    let mut moved = Vec::new();
    for file in walk(&outside.join("data")) {
        let Some(name) = relative(&file, &outside) else {
            continue;
        };
        let Some((ns, path)) = name
            .strip_prefix("data/")
            .and_then(|n| n.split_once("/recipe/"))
        else {
            continue;
        };
        if ns == id || ns == "minecraft" || ns.contains('/') || !loaded(ns) {
            continue;
        }
        if theirs(ns, &name) || horizon_mod_package::content::check_path(&name).is_err() {
            continue;
        }
        let Some(mut recipe) = read_json(&file) else {
            continue;
        };
        if !crate::lithostitched::conditions_pass(&recipe, loaded) {
            continue;
        }
        if recipe["type"]
            .as_str()
            .is_some_and(|t| t.starts_with("minecraft:"))
        {
            if let Some(o) = recipe.as_object_mut() {
                o.remove("neoforge:conditions");
            }
            // One the game cannot read stays outside.
            if carry::result_before_1_20_5(&recipe) || !carry::upgrade_recipe(&mut recipe) {
                continue;
            }
        }
        if carry::refused_serializer(&recipe) {
            continue;
        }
        carry::renamed_ids(&mut recipe);
        let to = inside.join(format!("data/{id}/recipe/compat/{ns}/{path}"));
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        crate::pipeline::write_json(&to, &recipe)?;
        fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        moved.push(name);
    }
    Ok(moved)
}

fn read_json(path: &Path) -> Option<Value> {
    carry::lenient_json(&fs::read(path).ok()?)
}

fn list(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    files
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in list(dir) {
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

/// `file` below `root`, with `/`.
fn relative(file: &Path, root: &Path) -> Option<String> {
    let rel = file.strip_prefix(root).ok()?;
    Some(rel.to_str()?.replace('\\', "/"))
}

fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::rename(from, to).map_err(|e| format!("{}: {e}", to.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("horizon-{tag}-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn the_packs_removal_filters_take_recipes_and_enchantments_out_of_a_carry() {
        let dir = temp_dir("removals");
        let game = dir.join("game");
        put(
            &game.join("config/reliable_remover.json"),
            r#"{"removeRecipes": true, "blacklistedItems": ["example:wand"]}"#,
        );
        put(
            &game.join("config/reliable_remover/enchant.json"),
            r#"{"action": "remove_enchantment", "items": ["example:greed"]}"#,
        );
        fs::create_dir_all(game.join("config/paxi/datapacks")).unwrap();
        let file = fs::File::create(game.join("config/paxi/datapacks/off.zip")).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        for (name, text) in [
            ("data/example/recipe/gem.json", "{\n\n}"),
            (
                "data/example/recipe/replaced.json",
                r#"{"type": "minecraft:smelting"}"#,
            ),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();

        let out = dir.join("out");
        let data = out.join("carry/data/example");
        for (name, result) in [
            ("gem", "example:gem"),
            ("wand", "example:wand"),
            ("replaced", "example:bar"),
        ] {
            put(
                &data.join(format!("recipe/{name}.json")),
                &json!({"type": "minecraft:smelting", "result": {"id": result}}).to_string(),
            );
        }
        put(&data.join("enchantment/greed.json"), "{}");
        let tag = out.join("carry/data/minecraft/tags/enchantment/treasure.json");
        put(&tag, r#"{"values": ["example:greed", "example:luck"]}"#);

        let removed = Removals::read(&game).apply(&out).unwrap();
        assert_eq!(
            removed,
            [
                "data/example/enchantment/greed.json",
                "data/example/recipe/gem.json",
                "data/example/recipe/wand.json",
            ]
        );
        assert!(data.join("recipe/replaced.json").is_file());
        assert!(out.join("outside/data/example/recipe/gem.json").is_file());
        assert_eq!(read_json(&tag).unwrap()["values"], json!(["example:luck"]));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A recipe the mod adds under another mod's namespace moves into its own; one that
    /// replaces the other mod's file, or whose mod isn't there, doesn't.
    #[test]
    fn recipes_added_under_another_mods_namespace_move_into_the_mods_own() {
        let dir = temp_dir("adopt");
        let out = dir.join("out");
        let recipe = r#"{"type": "minecraft:crafting_shapeless",
            "ingredients": [{"item": "minecraft:wheat"}], "result": {"id": "minecraft:bread"}}"#;
        for name in [
            "base/recipe/added.json",
            "base/recipe/replaces.json",
            "absent/recipe/added.json",
        ] {
            put(&out.join("outside/data").join(name), recipe);
        }
        let moved = adopt_recipes(&out, "example", &|m| m == "base", &|_, name| {
            name == "data/base/recipe/replaces.json"
        })
        .unwrap();
        assert_eq!(moved, ["data/base/recipe/added.json"]);
        let adopted = out.join("carry/data/example/recipe/compat/base/added.json");
        assert_eq!(
            read_json(&adopted).unwrap()["ingredients"],
            json!(["minecraft:wheat"])
        );
        assert!(!out.join("outside/data/base/recipe/added.json").exists());
        assert!(out.join("outside/data/base/recipe/replaces.json").is_file());
        assert!(out.join("outside/data/absent/recipe/added.json").is_file());
        fs::remove_dir_all(&dir).unwrap();
    }
}
