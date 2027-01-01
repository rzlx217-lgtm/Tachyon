//! One command from a player's instance to what drops into a game folder: the content mods
//! (`horizon-mods/`), the quest book (`config/horizon_quests/quests/`), the packs each new
//! world starts with (`new-world-datapacks/`) and the resource packs. A content mod may only
//! hold its own files, so what replaces another mod's, and the instance's data packs, go into
//! world data packs, which the game layers over every mod.
use crate::{
    carry, datapacks, ftb_quests, import, inventory::Record, pipeline, pipeline::Log, upgrade,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// Mods the game or Horizon brings itself: Create and Aeronautics are imported by the client
/// from the player's jars, quests are `horizon-quests`. Carried recipes count them as loaded,
/// and their folders are never written over.
const NATIVE: [&str; 11] = [
    "create",
    "sable",
    "aeronautics",
    "simulated",
    "offroad",
    "ftblibrary",
    "ftbquests",
    "ftbteams",
    "ftbfiltersystem",
    "ftbxmodcompat",
    "minecraft",
];

/// Which mods to carry: every one with content, or those of some waves of a plan
/// (a CSV with `jar_file`, `mod_id` and `wave` columns).
#[derive(Debug, Default)]
pub struct Selection {
    pub plan: Option<PathBuf>,
    pub waves: Vec<String>,
}

impl Selection {
    /// The jar names and mod ids the plan lists in the waves; `None` without a plan.
    fn listed(&self) -> Result<Option<BTreeSet<String>>, String> {
        let Some(plan) = &self.plan else {
            return Ok(None);
        };
        let text = fs::read_to_string(plan).map_err(|e| format!("{}: {e}", plan.display()))?;
        let mut lines = text.lines().map(crate::classify::csv_fields);
        let head = lines.next().unwrap_or_default();
        let column = |name: &str| {
            head.iter()
                .position(|h| h.trim_start_matches('\u{feff}') == name)
                .ok_or_else(|| format!("{}: no {name} column", plan.display()))
        };
        let (jar, id, wave) = (column("jar_file")?, column("mod_id")?, column("wave")?);
        Ok(Some(
            lines
                .filter(|l| l.get(wave).is_some_and(|w| self.waves.contains(w)))
                .flat_map(|l| [l.get(jar).cloned(), l.get(id).cloned()])
                .flatten()
                .collect(),
        ))
    }
}

/// One carried mod in the summary.
#[derive(Debug, Default, Serialize)]
pub struct Carried {
    pub id: String,
    pub blocks: usize,
    pub items: usize,
    pub recipes: usize,
    pub worldgen: usize,
    /// Java classes of the jar: behaviour none of which is ported.
    pub classes: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
    pub mods: Vec<Carried>,
    /// Selected mods left out, and why.
    pub left_out: BTreeMap<String, String>,
    /// Data packs for new worlds, with their recipe files.
    pub datapacks: BTreeMap<String, usize>,
    /// Data pack files the game would not read, by why.
    pub skipped_pack_files: BTreeMap<String, usize>,
    pub quest_chapters: usize,
    pub quests: usize,
}

/// Whether a jar holds anything the carry takes.
fn has_content(r: &Record) -> bool {
    r.info.as_ref().is_some_and(|i| {
        let c = &i.census;
        c.blockstates + c.item_models + c.recipes + c.data_files > 0
            || c.textures + c.sounds + c.languages > 0
    })
}

fn move_dir(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::rename(from, to).map_err(|e| format!("{}: {e}", to.display()))
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    entries
        .into_iter()
        .flat_map(|p| if p.is_dir() { walk(&p) } else { vec![p] })
        .collect()
}

/// A tag whose entries may be missing: one unknown entry would drop the whole tag, with the
/// other packs' members.
fn optional_entries(tag: &mut Value) {
    let values = tag.get_mut("values").and_then(Value::as_array_mut);
    for v in values.into_iter().flatten() {
        if let Some(id) = v.as_str().filter(|id| !id.starts_with('#')) {
            *v = json!({"id": id, "required": false});
        }
    }
}

/// One data file of a 1.21.1 pack as 26.3 reads it; `Err` says why the game would not.
fn pack_file(
    name: &str,
    bytes: &[u8],
    loaded: &dyn Fn(&str) -> bool,
) -> Result<Vec<u8>, &'static str> {
    let kind = name.split('/').nth(2).unwrap_or_default();
    if carry::renamed_in_1_21(name).is_some() {
        return Err("in a folder 1.21 renamed: the pack's own Minecraft 1.21.1 ignores it too");
    }
    if !name.ends_with(".json") {
        return Ok(bytes.to_vec());
    }
    let mut v = carry::lenient_json(bytes).ok_or("not JSON")?;
    match kind {
        // A file with nothing in it takes the recipe of its id away.
        "recipe" if v.as_object().is_some_and(serde_json::Map::is_empty) => {}
        "recipe" => {
            carry::drop_enabled_conditions(&mut v);
            carry::renamed_ids(&mut v);
            if carry::refused_serializer(&v) {
                return Err("a recipe type no mod registers, which would stop every recipe");
            }
            if v["type"]
                .as_str()
                .is_some_and(|t| t.starts_with("minecraft:"))
            {
                // A recipe whose conditions fail is no recipe, also where it replaces one.
                if !crate::lithostitched::conditions_pass(&v, loaded) {
                    return Ok(b"{}".to_vec());
                }
                if let Some(o) = v.as_object_mut() {
                    o.remove("neoforge:conditions");
                }
                carry::upgrade_recipe(&mut v);
            }
        }
        "tags" => optional_entries(&mut v),
        "loot_table" => {
            carry::upgrade_loot(&mut v);
            carry::renamed_ids(&mut v);
        }
        "advancement" => {
            carry::upgrade_advancement(&mut v);
        }
        _ => {}
    }
    serde_json::to_vec_pretty(&v).map_err(|_| "not JSON")
}

/// Writes the data pack `out` from `files` (`data/...`), if any.
fn write_data_pack(
    out: &Path,
    mut files: BTreeMap<String, Vec<u8>>,
    description: &str,
    summary: &mut Summary,
) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let recipes = files.keys().filter(|n| n.contains("/recipe/")).count();
    let meta = upgrade::mcmeta(json!({"pack": {"description": description}}));
    files.insert(
        "pack.mcmeta".into(),
        serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?,
    );
    upgrade::write_pack(files, out)?;
    let name = out.file_name().unwrap_or_default().to_string_lossy();
    summary.datapacks.insert(name.into_owned(), recipes);
    Ok(())
}

/// What carried mods replace or add in other mods' namespaces, as one data pack: recipes of
/// loaded mods whose conditions pass, and tags.
fn overrides(
    work: &Path,
    records: &[&Record],
    loaded: &dyn Fn(&str) -> bool,
    summary: &mut Summary,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for r in records {
        let dir = work.join("mods").join(&r.key);
        let Ok(report) = pipeline::read_json::<Value>(&dir.join("carry-report.json")) else {
            continue;
        };
        let listed = |key: &str| -> BTreeSet<String> {
            report[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        };
        let (off, removed) = (listed("recipes_off"), listed("removed"));
        let own: BTreeSet<String> = listed("namespaces")
            .into_iter()
            .chain([r.key.clone()])
            .collect();
        for file in walk(&dir.join("outside/data")) {
            let Ok(rel) = file.strip_prefix(dir.join("outside")) else {
                continue;
            };
            let name = rel.to_string_lossy().replace('\\', "/");
            let mut parts = name.splitn(4, '/').skip(1);
            let (Some(ns), Some(kind)) = (parts.next(), parts.next()) else {
                continue;
            };
            if !matches!(kind, "recipe" | "tags")
                || own.contains(ns)
                || off.contains(&name)
                || removed.contains(&name)
                // `c` tags are the mods' to share; Curios' are read from packs.
                || !(loaded(ns) || (kind == "tags" && ns == "curios"))
                || horizon_mod_package::content::check_path(&name).is_err()
            {
                continue;
            }
            let bytes = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            if kind == "recipe"
                && !carry::lenient_json(&bytes)
                    .is_some_and(|v| crate::lithostitched::conditions_pass(&v, loaded))
            {
                continue;
            }
            match pack_file(&name, &bytes, loaded) {
                Ok(mut bytes) => {
                    // Two mods adding to one tag both count.
                    if kind == "tags"
                        && let Some(before) = files.get(&name)
                        && let (Some(mut a), Some(b)) =
                            (carry::lenient_json(before), carry::lenient_json(&bytes))
                        && let (Some(into), Some(more)) =
                            (a["values"].as_array_mut(), b["values"].as_array())
                    {
                        into.extend(more.iter().cloned());
                        bytes = serde_json::to_vec_pretty(&a).map_err(|e| e.to_string())?;
                    }
                    files.insert(name, bytes);
                }
                Err(why) => *summary.skipped_pack_files.entry(why.into()).or_default() += 1,
            }
        }
    }
    Ok(files)
}

/// The instance's own data packs and Paxi's, upgraded, into `out`. Their folder names put
/// Paxi's over the instance's own, as Paxi loads them: a world turns its packs on by name,
/// the later over the earlier.
fn instance_packs(
    game: &Path,
    out: &Path,
    loaded: &dyn Fn(&str) -> bool,
    summary: &mut Summary,
) -> Result<(), String> {
    let packs = |folder: &str| -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = fs::read_dir(game.join(folder))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir() || p.extension().is_some_and(|x| x == "zip"))
            .collect();
        found.sort();
        found
    };
    let paxi = packs("config/paxi/datapacks");
    let paxi_files: Vec<_> = paxi
        .iter()
        .filter_map(|p| upgrade::read_pack(p).ok())
        .collect();
    let own = packs("datapacks")
        .into_iter()
        // The same files in both places load once, as Paxi's.
        .filter(|p| upgrade::read_pack(p).map_or(true, |f| !paxi_files.contains(&f)));
    for (rank, path) in own
        .map(|p| ("aoc-10", p))
        .chain(paxi.iter().map(|p| ("aoc-20-paxi", p.clone())))
    {
        let title = path.file_stem().unwrap_or_default().to_string_lossy();
        let slug: String = title
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let files = match upgrade::read_pack(&path) {
            Ok(files) => files,
            Err(e) => {
                summary.left_out.insert(title.into_owned(), e);
                continue;
            }
        };
        let mut data = BTreeMap::new();
        for (name, bytes) in files {
            if !name.starts_with("data/") {
                continue;
            }
            match pack_file(&name, &bytes, loaded) {
                Ok(bytes) => {
                    data.insert(name, bytes);
                }
                Err(why) => *summary.skipped_pack_files.entry(why.into()).or_default() += 1,
            }
        }
        write_data_pack(&out.join(format!("{rank}-{slug}")), data, &title, summary)?;
    }
    Ok(())
}

/// Builds `out`, which must not exist, from the instance folder `instance`.
pub fn build(
    instance: &Path,
    out: &Path,
    selection: &Selection,
    log: Log,
) -> Result<Summary, String> {
    if out.exists() {
        return Err(format!(
            "{} already exists: use a new folder",
            out.display()
        ));
    }
    let listed = selection.listed()?;
    let game = import::game_dir(instance)?;
    let work = out.join(".work");
    pipeline::import(instance, &work, log)?;
    let records = pipeline::inventory(&work, true, log)?;
    let wanted = |r: &&Record| {
        listed.as_ref().is_none_or(|l| {
            l.contains(&r.key) || l.contains(r.path.rsplit('/').next().unwrap_or(&r.path))
        })
    };
    let mut summary = Summary::default();
    let mut chosen = Vec::new();
    for r in records.iter().filter(wanted) {
        if NATIVE.contains(&r.key.as_str()) {
            summary
                .left_out
                .insert(r.key.clone(), "the game or Horizon brings its own".into());
        } else if has_content(r) {
            chosen.push(r);
        }
    }
    let only: Vec<String> = chosen.iter().map(|r| r.key.clone()).collect();
    if only.is_empty() {
        return Err("no selected mod has content to carry".into());
    }
    pipeline::carry_with(&work, None, &only, &NATIVE, log)?;

    let mods = out.join("horizon-mods");
    let mut folders = Vec::new();
    for r in &chosen {
        let from = work.join("mods").join(&r.key).join("carry");
        let Some(id) = carry::folder_id(&r.key).filter(|_| from.is_dir()) else {
            summary
                .left_out
                .insert(r.key.clone(), "could not be carried".into());
            continue;
        };
        // A folder with only its manifest adds nothing.
        if !from.join("data").is_dir() && !from.join("assets").is_dir() {
            summary
                .left_out
                .insert(r.key.clone(), "nothing of its own to carry".into());
            continue;
        }
        // What the game's own loader would refuse must not reach the game folder.
        let read = horizon_mod_package::Package::read(&from)
            .and_then(|p| horizon_mod_package::Content::read(&from, &p.manifest));
        match read {
            Ok(content) => {
                let recipes = walk(&from.join("data"))
                    .iter()
                    .filter(|p| p.components().any(|c| c.as_os_str() == "recipe"))
                    .count();
                let report: Value =
                    pipeline::read_json(&work.join("mods").join(&r.key).join("carry-report.json"))?;
                summary.mods.push(Carried {
                    worldgen: report["worldgen"].as_u64().unwrap_or(0) as usize,
                    id: id.clone(),
                    blocks: content.blocks.len(),
                    items: content.items.len(),
                    recipes,
                    classes: r.info.as_ref().map_or(0, |i| i.census.classes),
                });
                let to = mods.join(&id);
                move_dir(&from, &to)?;
                folders.push(to);
            }
            Err(e) => {
                summary.left_out.insert(r.key.clone(), e);
            }
        }
    }
    for line in pipeline::loadable(&folders).1 {
        log(line);
    }

    let loaded_ids: BTreeSet<&str> = chosen
        .iter()
        .map(|r| r.key.as_str())
        .chain(NATIVE)
        .collect();
    // `c` is the loaders' convention, not a mod's.
    let loaded = |m: &str| m == "c" || loaded_ids.contains(m);
    let worlds = out.join(datapacks::NEW_WORLD_FOLDER);
    let replaced = overrides(&work, &chosen, &loaded, &mut summary)?;
    write_data_pack(
        &worlds.join("aoc-00-mod-overrides"),
        replaced,
        "What carried mods replace in other mods",
        &mut summary,
    )?;
    instance_packs(&game, &worlds, &loaded, &mut summary)?;

    if let Some(folder) = ftb_quests::locate(&game) {
        let converted = ftb_quests::convert(&folder, "en_us")?;
        ftb_quests::write(&out.join("config/horizon_quests"), &converted)?;
        summary.quest_chapters = converted.report.chapters;
        summary.quests = converted.report.quests;
    }
    let resource_packs = work.join("resourcepacks");
    if resource_packs.is_dir() {
        move_dir(&resource_packs, &out.join("resourcepacks"))?;
    }
    fs::remove_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    pipeline::write_json(&out.join("summary.json"), &summary)?;
    fs::write(out.join("README.txt"), readme(&summary)).map_err(|e| format!("README.txt: {e}"))?;
    Ok(summary)
}

fn readme(s: &Summary) -> String {
    let total = |f: fn(&Carried) -> usize| s.mods.iter().map(f).sum::<usize>();
    let mut out = format!(
        "Carried over by horizon-port-pack from your own instance, for your use only.\n\n\
         Copy horizon-mods/, config/, new-world-datapacks/ and resourcepacks/ into the game folder.\n\
         Import Create in the game first: this pack leaves horizon-mods/create alone.\n\
         Worlds made before don't get the data packs.\n\n\
         {} mods, {} blocks, {} items, {} recipes; {} quest chapters, {} quests.\n\
         Data only: none of the mods' Java behaviour is ported, and nothing here was play-tested.\n\n",
        s.mods.len(),
        total(|m| m.blocks),
        total(|m| m.items),
        total(|m| m.recipes),
        s.quest_chapters,
        s.quests,
    );
    for m in &s.mods {
        let behaviour = match m.classes {
            0 => "data only mod".to_owned(),
            n => format!("behaviour missing ({n} Java classes)"),
        };
        out.push_str(&format!(
            "{}: {} blocks, {} items, {} recipes, {} worldgen files; {behaviour}\n",
            m.id, m.blocks, m.items, m.recipes, m.worldgen
        ));
    }
    out.push_str("\nData packs for new worlds (recipe files):\n");
    for (name, n) in &s.datapacks {
        out.push_str(&format!("  {name}: {n}\n"));
    }
    out.push_str("\nLeft out:\n");
    for (name, why) in &s.left_out {
        out.push_str(&format!("  {name}: {why}\n"));
    }
    for (why, n) in &s.skipped_pack_files {
        out.push_str(&format!("\n{n} data pack files skipped: {why}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip(path: &Path, files: &[(&str, &str)]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    fn json_at(path: &Path) -> Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    /// One mod of the chosen wave: its own files become a content mod, what it puts over
    /// Create's and the instance's packs become data packs, Paxi's named to load last.
    #[test]
    fn an_instance_becomes_a_folder_for_the_game() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("horizon-playtest-{nonce}"));
        let game = dir.join("instance");
        let recipe = |result: &str| {
            format!(
                r#"{{"type": "minecraft:crafting_shapeless",
                    "ingredients": [{{"item": "minecraft:wheat"}}], "result": {{"id": "{result}"}}}}"#
            )
        };
        let toml =
            |id: &str| format!("license = \"MIT\"\n[[mods]]\nmodId = \"{id}\"\nversion = \"1\"\n");
        zip(
            &game.join("mods/gem.jar"),
            &[
                ("META-INF/neoforge.mods.toml", &toml("gem")),
                ("gem/Gem.class", "x"),
                ("assets/gem/models/item/gem.json", "{}"),
                ("data/gem/recipe/gem.json", &recipe("gem:gem")),
                ("data/create/recipe/bread.json", &recipe("gem:gem")),
                (
                    "data/curios/tags/item/ring.json",
                    r#"{"values": ["gem:gem"]}"#,
                ),
                (
                    "data/gem/recipe/odd.json",
                    r#"{"type": "create:toolbox_dyeing"}"#,
                ),
            ],
        );
        zip(
            &game.join("mods/create.jar"),
            &[
                ("META-INF/neoforge.mods.toml", &toml("create")),
                ("data/create/recipe/bread.json", &recipe("minecraft:bread")),
            ],
        );
        zip(
            &game.join("mods/later.jar"),
            &[
                ("META-INF/neoforge.mods.toml", &toml("later")),
                ("assets/later/models/item/thing.json", "{}"),
            ],
        );
        let mcmeta = r#"{"pack": {"pack_format": 48, "description": "d"}}"#;
        zip(
            &game.join("datapacks/more.zip"),
            &[
                ("pack.mcmeta", mcmeta),
                ("data/x/recipe/a.json", &recipe("minecraft:bread")),
                ("data/x/recipes/old.json", &recipe("minecraft:bread")),
            ],
        );
        zip(
            &game.join("datapacks/over.zip"),
            &[("data/x/recipe/a.json", "{}"), ("pack.mcmeta", mcmeta)],
        );
        zip(
            &game.join("config/paxi/datapacks/over.zip"),
            &[("pack.mcmeta", mcmeta), ("data/x/recipe/a.json", "{}")],
        );
        let plan = dir.join("plan.csv");
        fs::write(
            &plan,
            "jar_file,mod_id,wave\ngem.jar,gem,W1\ncreate.jar,create,W1\nlater.jar,later,W5\n",
        )
        .unwrap();
        let out = dir.join("out");
        let selection = Selection {
            plan: Some(plan),
            waves: vec!["W1".into()],
        };
        let summary = build(&game, &out, &selection, &|_| {}).unwrap();

        assert_eq!(
            summary.mods.iter().map(|m| &m.id).collect::<Vec<_>>(),
            ["gem"]
        );
        assert!(!out.join("horizon-mods/create").exists());
        let own = out.join("horizon-mods/gem/data/gem/recipe");
        assert!(own.join("gem.json").is_file());
        assert!(!own.join("odd.json").exists());
        let packs = out.join("new-world-datapacks");
        let over = packs.join("aoc-00-mod-overrides/data");
        assert_eq!(
            json_at(&over.join("create/recipe/bread.json"))["result"]["id"],
            "gem:gem"
        );
        assert_eq!(
            json_at(&over.join("curios/tags/item/ring.json"))["values"][0],
            json!({"id": "gem:gem", "required": false})
        );
        assert!(packs.join("aoc-10-more/data/x/recipe/a.json").is_file());
        assert!(!packs.join("aoc-10-more/data/x/recipes").exists());
        assert_eq!(
            json_at(&packs.join("aoc-20-paxi-over/data/x/recipe/a.json")),
            json!({})
        );
        assert_eq!(
            json_at(&packs.join("aoc-20-paxi-over/pack.mcmeta"))["pack"]["pack_format"],
            upgrade::PACK_FORMAT
        );
        assert!(!packs.join("aoc-10-over").exists());
        assert!(!out.join(".work").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
