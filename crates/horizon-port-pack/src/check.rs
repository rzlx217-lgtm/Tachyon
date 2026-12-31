//! One mod jar on its own, as the launcher's mod browser installs it: what
//! of it Horizon runs, said before install (Works, Partly, Doesn't run),
//! from the jar itself. The jar is carried over ([`crate::carry`]) into a
//! folder content mod, and its classes are read ([`crate::classes`]) for
//! what the carry can't take: block entities, entities, Mixins, behaviour.
//!
//! - **Works**: content only. Its blocks, items, recipes, loot, tags and
//!   worldgen port, and its code only registers them.
//! - **Partly**: the content ports; the code features listed don't.
//! - **Doesn't run**: nothing to port (everything it does is Java code), or
//!   the jar can't be carried at all.
use crate::{carry, classes, jar};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    Works,
    Partly,
    No,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Works => "Works",
            Verdict::Partly => "Partly",
            Verdict::No => "Doesn't run",
        }
    }
}

/// What checking a jar found. Written as `check.json` beside the carry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub mod_id: String,
    pub name: String,
    pub version: String,
    /// `neoforge`, `forge`, `fabric`, `quilt`, or `` for a plain zip.
    pub loader: String,
    pub license: String,
    pub verdict: Verdict,
    /// One line: why this verdict.
    pub summary: String,
    /// What ports: "12 blocks", "40 recipes"...
    pub ports: Vec<String>,
    /// What doesn't, with why.
    pub skipped: Vec<String>,
    /// Required mods, by id.
    pub depends: Vec<String>,
    /// The folder mod's namespaces (its id first): two mods on at once may
    /// not share one.
    pub namespaces: Vec<String>,
    pub code: classes::Code,
}

/// The loader a jar is made for, from its metadata file.
fn loader(names: &[String]) -> &'static str {
    let has = |n: &str| names.iter().any(|x| x == n);
    if has("META-INF/neoforge.mods.toml") {
        "neoforge"
    } else if has("META-INF/mods.toml") {
        "forge"
    } else if has("fabric.mod.json") {
        "fabric"
    } else if has("quilt.mod.json") {
        "quilt"
    } else {
        ""
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Counts custom Ars Nouveau recipe serializers after the carry has upgraded
/// the ordinary Minecraft recipes.  The raw JSON stays in the content mod so
/// the native Ars engine can consume its `glyph`, `imbuement`, apparatus and
/// enchantment payloads on reload.
fn ars_recipe_types(root: &Path) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    let mut stack = vec![root.join("carry/data/ars_nouveau/recipe")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Ok(bytes) = fs::read(path) else { continue };
            let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            let Some(kind) = value["type"].as_str() else {
                continue;
            };
            if kind.starts_with("ars_nouveau:") {
                *found.entry(kind.to_owned()).or_insert(0) += 1;
            }
        }
    }
    found
}

/// Checks `jar` and carries it over into `out/carry/` (`out/check.json`,
/// `out/carry-report.json` beside it). The carry is the folder mod an
/// install copies.
pub fn check(jar_path: &Path, out: &Path) -> Result<Check, String> {
    let info = jar::read(jar_path)?;
    let file = fs::File::open(jar_path).map_err(|e| format!("{}: {e}", jar_path.display()))?;
    let mut zip =
        crate::zip_intake::open(file).map_err(|e| format!("{}: {e}", jar_path.display()))?;
    let names: Vec<String> = zip
        .file_names()
        .map(|name| name.map(|name| name.into_owned()))
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{}: {e}", jar_path.display()))?;
    // Each class under 16 MiB as before, and all of them under the jar's ceiling: many entries
    // just under the per-entry cap can't add up to more memory than that (crate::entry).
    let mut budget = crate::entry::Budget::archive();
    let mut bytes = Vec::new();
    for n in names.iter().filter(|n| n.ends_with(".class")) {
        let Ok(e) = zip.by_name(n) else {
            continue;
        };
        let declared = e.size();
        match budget.read(e, declared, (1 << 24) - 1) {
            Ok(b) => bytes.push(b),
            Err(e) if crate::entry::is_too_big(&e) && declared < 1 << 24 => {
                return Err(format!(
                    "{}: its classes unpack to more than 1 GiB",
                    jar_path.display()
                ));
            }
            Err(_) => {}
        }
    }
    let code = classes::census(bytes.iter().map(Vec::as_slice));
    let mut check = Check {
        mod_id: info.mod_id.clone(),
        name: info.name.clone(),
        version: info.version.clone(),
        loader: loader(&names).to_owned(),
        license: info.license.clone(),
        verdict: Verdict::No,
        summary: String::new(),
        ports: Vec::new(),
        skipped: Vec::new(),
        depends: info.depends.clone(),
        namespaces: Vec::new(),
        code,
    };
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let done = |check: Check| -> Result<Check, String> {
        crate::pipeline::write_json(&out.join("check.json"), &check)?;
        Ok(check)
    };
    if carry::old_layout(&names) {
        check.summary = carry::OLD_LAYOUT.into();
        return done(check);
    }
    let alone = |m: &str| m == info.mod_id || m == "minecraft";
    // The standalone importer has no pack inventory. An addon's compatibility
    // files must never take ownership of its base mod's namespace.
    let aquatic = info.mod_id == "create_aquatic_ambitions";
    let industry = info.mod_id == "create_enchantment_industry";
    // Ars Nouveau ships optional integration data under these namespaces. Its
    // Curios item tags are intentionally shared, while spirit-data and the
    // other compatibility files must not make an imported Ars folder claim a
    // namespace owned by a later mod import.
    let ars = info.mod_id == "ars_nouveau";
    let ars_support = ["carryon", "curios", "malum", "sable", "sereneseasons"];
    let pack = carry::Pack {
        loaded: &alone,
        mods: &|m| {
            alone(m)
                || (ars && ars_support.contains(&m))
                || (aquatic && m == "create")
                || (industry && m == "create_dragons_plus")
        },
    };
    let report = match carry::carry(
        jar_path,
        &info,
        out,
        None,
        &|_| true,
        &pack,
        &BTreeMap::new(),
    ) {
        Ok(r) => r,
        Err(e) => {
            check.summary = format!("Can't be carried over: {e}");
            return done(check);
        }
    };
    // The installed folder and its settings key are the folder mod's id.
    check.mod_id = carry::folder_id(&info.mod_id).unwrap_or_default();
    check.namespaces = std::iter::once(check.mod_id.clone())
        .chain(report.namespaces.iter().cloned())
        .collect();
    let c = &info.census;
    let recipes = report
        .recipes_upgraded
        .saturating_sub(report.recipes_unregistered.len());
    let loot = c.loot_tables + report.loot_tables_added;
    // Easy Magic registers no item or block of its own. Its carried tag is
    // the input to Tachyon's native enchanting table adapter.
    let magic = info.mod_id == "easymagic"
        && info.version == "21.1.4"
        && out
            .join("carry/data/easymagic/tags/item/enchanting_catalysts.json")
            .is_file();
    if magic {
        check
            .ports
            .push("Easy Magic catalyst tag for local table rerolls".into());
    }
    let channeling = if aquatic && info.version == "2.0.4" {
        report
            .recipes_kept
            .iter()
            .filter(|file| file.starts_with("channeling/"))
            .count()
    } else {
        0
    };
    if channeling > 0 {
        check
            .ports
            .push(format!("{channeling} channeling recipes for native Create"));
    }
    let ars_types = if info.mod_id == "ars_nouveau" {
        ars_recipe_types(out)
    } else {
        BTreeMap::new()
    };
    let ars_custom = ars_types.values().sum::<usize>();
    if ars_custom > 0 {
        let kinds = ars_types
            .iter()
            .map(|(kind, count)| format!("{} {}", count, kind.trim_start_matches("ars_nouveau:")))
            .collect::<Vec<_>>()
            .join(", ");
        check
            .ports
            .push(format!("{ars_custom} Ars Nouveau recipes ({kinds})"));
    }
    let content = report.blocks.len()
        + report.items
        + recipes
        + ars_custom
        + loot
        + report.worldgen
        + c.structures
        + usize::from(magic)
        + channeling;
    for (n, one, many) in [
        (report.blocks.len(), "block", "blocks"),
        (report.items, "item", "items"),
        (recipes + ars_custom, "recipe", "recipes"),
        (loot, "loot table", "loot tables"),
        (report.worldgen, "worldgen file", "worldgen files"),
        (c.textures, "texture", "textures"),
    ] {
        if n > 0 {
            check.ports.push(plural(n, one, many));
        }
    }
    if !report.blocks.is_empty() {
        check
            .ports
            .push("blocks take the closest vanilla block's shape, hardness and sounds".into());
    }
    let mut skipped = Vec::new();
    if !report.blocks_unknown.is_empty() {
        skipped.push(plural(
            report.blocks_unknown.len(),
            "block with no vanilla block to copy (left out)",
            "blocks with no vanilla block to copy (left out)",
        ));
    }
    if !report.recipes_unregistered.is_empty() {
        skipped.push(plural(
            report.recipes_unregistered.len(),
            "recipe for a left-out block",
            "recipes for left-out blocks",
        ));
    }
    let native_recipe_count = channeling + ars_custom;
    let unsupported_recipes = report
        .recipes_kept
        .len()
        .saturating_sub(native_recipe_count);
    if unsupported_recipes > 0 {
        skipped.push(plural(
            unsupported_recipes,
            "recipe of a type Horizon doesn't have",
            "recipes of types Horizon doesn't have",
        ));
    }
    if !report.unreadable.is_empty() {
        skipped.push(plural(
            report.unreadable.len(),
            "file the game can't read",
            "files the game can't read",
        ));
    }
    let wg = &report.worldgen_types;
    let dropped = wg.processors_dropped.values().sum::<usize>();
    if dropped > 0 {
        skipped.push(plural(
            dropped,
            "structure processor written in Java",
            "structure processors written in Java",
        ));
    }
    let unsupported = wg.unsupported.values().sum::<usize>();
    if unsupported > 0 {
        skipped.push(plural(
            unsupported,
            "worldgen file of a type written in Java",
            "worldgen files of types written in Java",
        ));
    }
    for (f, n) in &check.code.features {
        let mut line = f.describe(*n);
        if *f == classes::Feature::Events {
            let names: Vec<&str> = check
                .code
                .events
                .iter()
                .take(3)
                .map(String::as_str)
                .collect();
            line.push_str(&format!(" ({}", names.join(", ")));
            if check.code.events.len() > 3 {
                line.push_str(", ...");
            }
            line.push(')');
        }
        skipped.push(line);
    }
    check.skipped = skipped;
    let behaviour = check.code.behaviour();
    (check.verdict, check.summary) = if content == 0 {
        let what = if behaviour || check.code.classes > 0 {
            "everything it does is Java code, which Horizon doesn't run"
        } else {
            "it has no blocks, items, recipes or worldgen"
        };
        (Verdict::No, format!("Nothing to port: {what}."))
    } else if check.skipped.is_empty() {
        (
            Verdict::Works,
            format!(
                "Content only: {} port.",
                check.ports[..check.ports.len().min(3)].join(", ")
            ),
        )
    } else {
        (
            Verdict::Partly,
            format!(
                "{} port; not {}.",
                check.ports[..check.ports.len().min(2)].join(", "),
                check.skipped[..check.skipped.len().min(2)].join(", ")
            ),
        )
    };
    done(check)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn jar(dir: &Path, files: &[(&str, &[u8])]) -> std::path::PathBuf {
        let path = dir.join("m.jar");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    const TOML: &[u8] = br#"modLoader = "javafml"
license = "MIT"
[[mods]]
modId = "ruby"
version = "1.0"
displayName = "Ruby"
"#;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("port-pack-check-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ars_nouveau_custom_recipes_and_stateful_blocks_are_carried() {
        let dir = temp("ars-nouveau");
        let metadata: (&str, &[u8]) = (
            "META-INF/neoforge.mods.toml",
            b"[[mods]]\nmodId='ars_nouveau'\nversion='5.13.3'\n",
        );
        let state: (&str, &[u8]) = (
            "assets/ars_nouveau/blockstates/source_jar.json",
            br#"{"variants":{"fill=0":{"model":"ars_nouveau:block/source_jar/source_jar0"},"fill=1":{"model":"ars_nouveau:block/source_jar/source_jar10"}}}"#,
        );
        let item: (&str, &[u8]) = (
            "assets/ars_nouveau/models/item/glyph_rune.json",
            br#"{"parent":"minecraft:item/generated","textures":{"layer0":"ars_nouveau:item/rune"}}"#,
        );
        let recipe: (&str, &[u8]) = (
            "data/ars_nouveau/recipe/glyph_rune.json",
            br#"{"type":"ars_nouveau:glyph","exp":27,"inputs":[{"item":"ars_nouveau:manipulation_essence"}],"output":{"count":1,"id":"ars_nouveau:glyph_rune"}}"#,
        );
        let tag: (&str, &[u8]) = (
            "data/c/tags/item/gems/source.json",
            br#"{"values":["ars_nouveau:source_gem"]}"#,
        );
        let out = dir.join("out");
        let result = check(&jar(&dir, &[metadata, state, item, recipe, tag]), &out).unwrap();
        assert_eq!(result.mod_id, "ars_nouveau");
        assert!(
            result
                .ports
                .iter()
                .any(|p| p.contains("Ars Nouveau recipes"))
        );
        assert!(
            result
                .skipped
                .iter()
                .all(|p| !p.contains("recipe of a type"))
        );
        let declaration: Value = serde_json::from_slice(
            &fs::read(out.join("carry/data/ars_nouveau/horizon/block/source_jar.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(declaration["state_properties"]["fill"]["type"], "enum");
        let carried_recipe: Value = serde_json::from_slice(
            &fs::read(out.join("carry/data/ars_nouveau/recipe/glyph_rune.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            carried_recipe["inputs"][0]["item"],
            "ars_nouveau:manipulation_essence"
        );
        assert_eq!(carried_recipe["output"]["id"], "ars_nouveau:glyph_rune");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ars_optional_integration_does_not_claim_foreign_namespaces() {
        let dir = temp("ars-nouveau-namespaces");
        let metadata: (&str, &[u8]) = (
            "META-INF/neoforge.mods.toml",
            b"[[mods]]\nmodId='ars_nouveau'\nversion='5.13.3'\n",
        );
        let files: &[(&str, &[u8])] = &[
            metadata,
            (
                "assets/ars_nouveau/models/item/source_gem.json",
                br#"{"parent":"minecraft:item/generated"}"#,
            ),
            (
                "data/malum/spirit_data/entity/ars_nouveau/wilden.json",
                br#"{}"#,
            ),
            (
                "data/curios/tags/item/curio.json",
                br#"{"values":["ars_nouveau:source_gem"]}"#,
            ),
        ];
        let result = check(&jar(&dir, files), &dir.join("out")).unwrap();
        assert_eq!(result.namespaces, ["ars_nouveau"]);
        assert!(
            dir.join("out/carry/data/curios/tags/item/curio.json")
                .is_file()
        );
        assert!(!dir.join("out/carry/data/malum").is_dir());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tachyon_magic_accepts_only_supported_tagged_imports() {
        let dir = temp("magic");
        let meta = b"[[mods]]\nmodId='easymagic'\nversion='21.1.4'\n";
        let metadata: (&str, &[u8]) = ("META-INF/neoforge.mods.toml", meta.as_slice());
        let out = dir.join("out");
        assert_eq!(
            check(&jar(&dir, &[metadata]), &out).unwrap().verdict,
            Verdict::No
        );
        let tag: (&str, &[u8]) = (
            "data/easymagic/tags/item/enchanting_catalysts.json",
            br#"{"values":["minecraft:lapis_lazuli"]}"#.as_slice(),
        );
        let active = check(&jar(&dir, &[metadata, tag]), &out).unwrap();
        assert_ne!(active.verdict, Verdict::No);
        assert!(active.ports[0].contains("catalyst"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tachyon_industry_translations_do_not_claim_dragons_plus() {
        let dir = temp("industry");
        let files: &[(&str, &[u8])] = &[
            (
                "META-INF/neoforge.mods.toml",
                b"[[mods]]\nmodId='create_enchantment_industry'\nversion='2.4.2'\n",
            ),
            ("assets/create_dragons_plus/lang/en_us.json", b"{}"),
            (
                "data/create_enchantment_industry/tags/item/input.json",
                br#"{"values":["create_dragons_plus:experience_nugget"]}"#,
            ),
        ];
        let result = check(&jar(&dir, files), &dir.join("out")).unwrap();
        assert_eq!(result.namespaces, ["create_enchantment_industry"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tachyon_aquatic_never_claims_the_create_namespace() {
        let dir = temp("aquatic");
        let files: &[(&str,&[u8])] = &[
            ("META-INF/neoforge.mods.toml", b"[[mods]]\nmodId='create_aquatic_ambitions'\nversion='2.0.4'\n"),
            ("data/create/recipe/extra.json", b"{}"),
            ("data/create_aquatic_ambitions/recipe/channeling/item.json", br#"{"type":"create_aquatic_ambitions:channeling","ingredients":[{"item":"create:andesite_alloy"}],"results":[{"id":"minecraft:stone"}]}"#),
        ];
        let result = check(&jar(&dir, files), &dir.join("out")).unwrap();
        assert_eq!(result.namespaces, ["create_aquatic_ambitions"]);
        assert!(result.ports.iter().any(|p| p.starts_with("1 channeling")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_jar_whose_metadata_unpacks_past_the_cap_is_refused_unread() {
        // A small jar whose mods.toml inflates to just past 16 MiB: refused from its declared size,
        // before anything is read (a lying declared size is stopped by crate::entry's reads).
        let dir = temp("bomb");
        let big = vec![b' '; (crate::entry::MAX_TEXT + 1) as usize];
        let path = jar(&dir, &[("META-INF/mods.toml", &big)]);
        assert!(
            fs::metadata(&path).unwrap().len() < 1 << 20,
            "the jar itself is small"
        );
        let refused = check(&path, &dir.join("out")).unwrap_err();
        assert!(refused.contains("unpacks to more than 16 MiB"), "{refused}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn content_only_works_and_code_makes_it_partly() {
        let dir = temp("content");
        let blockstate = br#"{"variants": {"": {"model": "ruby:block/ruby_block"}}}"#;
        let recipe = br#"{"type": "minecraft:crafting_shapeless", "ingredients": ["minecraft:red_dye"], "result": {"id": "ruby:ruby"}}"#;
        let plain = [
            ("META-INF/neoforge.mods.toml", TOML),
            ("assets/ruby/blockstates/ruby_block.json", blockstate),
            ("assets/ruby/models/item/ruby.json", b"{}"),
            ("data/ruby/recipe/ruby.json", recipe),
        ];
        let c = check(&jar(&dir, &plain), &dir.join("out")).unwrap();
        assert_eq!(c.verdict, Verdict::Works, "{c:?}");
        assert_eq!(c.loader, "neoforge");
        assert_eq!(&c.ports[..3], ["1 block", "1 item", "1 recipe"]);
        assert!(dir.join("out/carry/horizon-mod.toml").is_file());
        assert!(dir.join("out/check.json").is_file());

        let tile = crate::classes::tests_support::class_file(
            "ruby/Tile",
            "net/minecraft/world/level/block/entity/BlockEntity",
        );
        let mut coded = plain.to_vec();
        coded.push(("ruby/Tile.class", &tile));
        let c = check(&jar(&dir, &coded), &dir.join("out")).unwrap();
        assert_eq!(c.verdict, Verdict::Partly);
        assert!(
            c.skipped[0].starts_with("1 block entity"),
            "{:?}",
            c.skipped
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Fabric allows `-` in a mod id: its folder mod's id has `_`, its files keep the namespace.
    #[test]
    fn a_hyphenated_fabric_id_carries_with_its_namespace() {
        let dir = temp("hyphen");
        let meta = br#"{"schemaVersion": 1, "id": "a-little-furniture", "version": "1.0", "name": "A Little Furniture"}"#;
        let blockstate = br#"{"variants": {"": {"model": "a-little-furniture:block/chair"}}}"#;
        let files = [
            ("fabric.mod.json", meta.as_slice()),
            (
                "assets/a-little-furniture/blockstates/chair.json",
                blockstate,
            ),
            ("assets/a-little-furniture/models/item/cushion.json", b"{}"),
        ];
        let c = check(&jar(&dir, &files), &dir.join("out")).unwrap();
        assert_eq!(c.verdict, Verdict::Works, "{c:?}");
        assert_eq!(c.mod_id, "a_little_furniture");
        assert_eq!(c.namespaces, ["a_little_furniture", "a-little-furniture"]);
        let carried = dir.join("out/carry");
        assert!(
            carried
                .join("assets/a-little-furniture/blockstates/chair.json")
                .is_file()
        );
        let package = horizon_mod_package::Package::read(&carried).unwrap();
        assert_eq!(package.manifest.id, "a_little_furniture");
        assert_eq!(package.manifest.namespaces, ["a-little-furniture"]);
        let content = horizon_mod_package::Content::read(&carried, &package.manifest).unwrap();
        let blocks: Vec<&str> = content.blocks.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(blocks, ["a-little-furniture:chair"]);
        let items: Vec<&str> = content.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(items, ["a-little-furniture:cushion"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recipes_for_left_out_blocks_are_left_out_too() {
        let dir = temp("left-out");
        let odd = br#"{"variants": {"wobble=1": {"model": "ruby:block/odd"}}}"#;
        let plain = br#"{"variants": {"": {"model": "ruby:block/ruby_block"}}}"#;
        let recipe = |result: &str| {
            format!(
                r#"{{"type": "minecraft:crafting_shapeless", "ingredients": ["minecraft:red_dye"], "result": {{"id": "{result}"}}}}"#
            )
        };
        let (odd_recipe, block_recipe) = (recipe("ruby:odd"), recipe("ruby:ruby_block"));
        let files = [
            ("META-INF/neoforge.mods.toml", TOML),
            ("assets/ruby/blockstates/odd.json", odd.as_slice()),
            ("assets/ruby/blockstates/ruby_block.json", plain.as_slice()),
            ("data/ruby/recipe/odd.json", odd_recipe.as_bytes()),
            ("data/ruby/recipe/ruby_block.json", block_recipe.as_bytes()),
        ];
        let c = check(&jar(&dir, &files), &dir.join("out")).unwrap();
        assert_eq!(c.verdict, Verdict::Partly);
        assert!(c.ports.contains(&"1 recipe".to_string()), "{:?}", c.ports);
        assert!(
            c.skipped
                .contains(&"1 recipe for a left-out block".to_string()),
            "{:?}",
            c.skipped
        );
        assert!(!dir.join("out/carry/data/ruby/recipe/odd.json").exists());
        assert!(dir.join("out/outside/data/ruby/recipe/odd.json").exists());
        assert!(
            dir.join("out/carry/data/ruby/recipe/ruby_block.json")
                .exists()
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn code_only_and_old_layouts_dont_run() {
        let dir = temp("code");
        let tile = crate::classes::tests_support::class_file("ruby/Mixin", "java/lang/Object");
        let c = check(
            &jar(
                &dir,
                &[
                    ("META-INF/neoforge.mods.toml", TOML),
                    ("ruby/A.class", &tile),
                ],
            ),
            &dir.join("out"),
        )
        .unwrap();
        assert_eq!(c.verdict, Verdict::No);
        assert!(c.summary.starts_with("Nothing to port"), "{}", c.summary);
        let c = check(
            &jar(
                &dir,
                &[
                    ("META-INF/mods.toml", TOML),
                    ("data/ruby/recipes/ruby.json", b"{}"),
                ],
            ),
            &dir.join("out"),
        )
        .unwrap();
        assert_eq!(c.verdict, Verdict::No);
        assert!(c.summary.contains("1.20 or older"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
