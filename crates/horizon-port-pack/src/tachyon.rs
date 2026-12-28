//! Read-only probe for the All of Create instance used by Tachyon. This measures
//! data compatibility, not the number of mods implemented in the client.
use crate::{entry, jar, zip_intake};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use tachyon_mod_support::{aquatic, backpacked, curios, easy_magic, gecko, idas, industry, slicer};

const PRIORITIES: [&str; 16] = [
    "curios",
    "easymagic",
    "geckolib",
    "backpacked",
    "idas",
    "create_aquatic_ambitions",
    "create_dragons_plus",
    "create_enchantment_industry",
    "create_submarine",
    "farmersdelight",
    "sliceanddice",
    "create_new_age",
    "createdieselgenerators",
    "petrochem",
    "quark",
    "supplementaries",
];

#[derive(Default, Serialize)]
struct Report {
    jars: usize,
    priority_versions: BTreeMap<String, String>,
    missing: Vec<&'static str>,
    player_slots: BTreeMap<String, u16>,
    backpack: Option<Backpack>,
    animations: usize,
    clips: usize,
    animated_bones: usize,
    structure_starts: usize,
    weighted_entries: usize,
    gated_structures: BTreeMap<String, usize>,
    channeling: usize,
    gated_channeling: usize,
    machines: BTreeMap<String, usize>,
    gated_machines: usize,
    slicer: BTreeMap<String, usize>,
    skipped_cuts: usize,
    external_cuts: usize,
    easy_magic: Option<Magic>,
}

#[derive(Serialize)]
struct Magic {
    enabled: bool,
    max_power: u32,
    catalysts: BTreeSet<String>,
    catalyst_cost: u32,
    xp_points: u32,
    xp_levels: u32,
}

#[derive(Serialize)]
struct Backpack {
    unlocked: usize,
    capacity: usize,
    banned: usize,
}

fn machine(name: &str) -> bool {
    [
        "create_new_age/recipe/energising/",
        "createdieselgenerators/recipe/distillation/",
        "petrochem/recipe/distilling/",
        "petrochem/recipe/diesel_engine_fuel/",
        "petrochem/recipe/gasoline_engine_fuel/",
        "petrochem/recipe/turbine_fuel/",
        "create_dragons_plus/recipe/ending/",
        "create_dragons_plus/recipe/freezing/",
        "create_enchantment_industry/recipe/grinding/",
    ]
    .iter()
    .any(|prefix| {
        name.strip_prefix("data/")
            .is_some_and(|n| n.starts_with(prefix))
    })
}

fn scan(root: &Path) -> Result<Report, String> {
    let dir = root.join("mods");
    let mut paths = Vec::new();
    for file in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let file = file.map_err(|e| e.to_string())?;
        let path = file.path();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jar"))
            && file.file_type().map_err(|e| e.to_string())?.is_file()
        {
            paths.push(path);
        }
    }
    if paths.is_empty() {
        return Err("no jars in instance/mods".into());
    }
    // First pass: optional recipes must not depend on archive enumeration order.
    paths.sort();
    let mut report = Report {
        jars: paths.len(),
        ..Report::default()
    };
    let mut present = BTreeSet::new();
    let mut owners = Vec::new();
    for path in &paths {
        let info = jar::read(path)?;
        if PRIORITIES.contains(&info.mod_id.as_str()) {
            if report
                .priority_versions
                .insert(info.mod_id.clone(), info.version)
                .is_some()
            {
                return Err(format!("multiple jars for {}", info.mod_id));
            }
        }
        owners.push(info.mod_id.clone());
        present.insert(info.mod_id);
    }
    report.missing = PRIORITIES
        .into_iter()
        .filter(|id| !present.contains(*id))
        .collect();
    let loaded = |id: &str| present.contains(id);
    let mut loader = curios::Loader::default();
    // Curios grants these five player slots by default. A pack assignment can
    // still replace them while its resources are loaded below.
    loader.assign_default_player_slots();
    let mut budget = entry::Budget::new(64 << 20);
    let mut tags = easy_magic::Catalysts::default();
    for (path, owner) in paths.into_iter().zip(owners) {
        let mut zip = zip_intake::open(fs::File::open(&path).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let names: BTreeSet<String> = zip
            .file_names()
            .map(|name| name.map(|n| n.into_owned()))
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        let mut read = |name: &str| -> Result<Vec<u8>, String> {
            let file = zip.by_name(name).map_err(|e| format!("{name}: {e}"))?;
            let size = file.size();
            budget
                .read(file, size, 4 << 20)
                .map_err(|e| format!("{name}: {e}"))
        };
        for name in names.iter().filter(|n| n.ends_with(".json")) {
            let context = |e: String| format!("{}: {name}: {e}", path.display());
            if loaded("easymagic") && easy_magic::Catalysts::accepts(name) {
                tags.load(name, &read(name)?).map_err(context)?;
            } else if loaded("curios") && curios::Loader::accepts(name) {
                loader.load(name, &read(name)?).map_err(context)?;
            } else if loaded("geckolib")
                && name.starts_with("assets/")
                && name.contains("/animations/")
                && name.ends_with(".animation.json")
            {
                let clips = gecko::parse_animations(&read(name)?).map_err(context)?;
                report.animations += 1;
                report.clips += clips.len();
                for clip in clips.values() {
                    report.animated_bones += clip.bone_names().count();
                }
            } else if name.starts_with("data/idas/worldgen/structure/") {
                let bytes = read(name)?;
                match idas::resolve_start(&bytes, loaded, &mut read, |n| names.contains(n))
                    .map_err(context)?
                {
                    idas::Start::Resolved { templates, .. } => {
                        report.structure_starts += 1;
                        report.weighted_entries += templates.len();
                    }
                    idas::Start::MissingMod(id) => {
                        *report.gated_structures.entry(id).or_default() += 1
                    }
                }
            } else if name.starts_with("data/create_aquatic_ambitions/recipe/channeling/") {
                if aquatic::ChannelingRecipe::parse(&read(name)?, loaded)
                    .map_err(context)?
                    .is_some()
                {
                    report.channeling += 1;
                } else {
                    report.gated_channeling += 1;
                }
            } else if machine(name) {
                if let Some(recipe) =
                    industry::Recipe::parse(&read(name)?, loaded).map_err(context)?
                {
                    *report
                        .machines
                        .entry(format!("{:?}", recipe.mode()))
                        .or_default() += 1;
                } else {
                    report.gated_machines += 1;
                }
            } else if loaded("sliceanddice")
                && name
                    .strip_prefix("data/farmersdelight/recipe/cutting/")
                    .is_some_and(|file| !file.contains('/'))
            {
                // CreateFood also writes recipes under farmersdelight. Its conditional
                // replacements need pack priority resolution before they can be counted.
                if owner != "farmersdelight" {
                    report.external_cuts += 1;
                    continue;
                }
                if let Some(recipe) = slicer::Cut::parse(&read(name)?).map_err(context)? {
                    *report
                        .slicer
                        .entry(recipe.tool_tag().to_owned())
                        .or_default() += 1;
                } else {
                    report.skipped_cuts += 1;
                }
            }
        }
    }
    for slot in loader.player_slots() {
        report.player_slots.insert(slot.id, slot.size);
    }
    if loaded("easymagic") {
        let cfg = root.join("config/easymagic-server.toml");
        let rules = if cfg.is_file() {
            let file = fs::File::open(&cfg).map_err(|e| e.to_string())?;
            let size = file.metadata().map_err(|e| e.to_string())?.len();
            let text = entry::read_text(file, size, 1 << 20).map_err(|e| e.to_string())?;
            easy_magic::Rules::from_toml(&text).map_err(|e| format!("{}: {e}", cfg.display()))?
        } else {
            easy_magic::Rules::default()
        };
        let (catalyst_cost, cost) = rules.reroll_cost();
        let (xp_points, xp_levels) = match cost {
            easy_magic::Experience::Points(n) => (n, 0),
            easy_magic::Experience::Levels(n) => (0, n),
        };
        report.easy_magic = Some(Magic {
            enabled: rules.enabled(),
            max_power: rules.max_power(),
            catalysts: rules.catalysts(&tags).clone(),
            catalyst_cost,
            xp_points,
            xp_levels,
        });
    }
    let cfg = root.join("config/backpacked.backpack.toml");
    if loaded("backpacked") && cfg.is_file() {
        let file = fs::File::open(&cfg).map_err(|e| e.to_string())?;
        let size = file.metadata().map_err(|e| e.to_string())?.len();
        let text = entry::read_text(file, size, 1 << 20).map_err(|e| e.to_string())?;
        let rules =
            backpacked::Rules::from_toml(&text).map_err(|e| format!("{}: {e}", cfg.display()))?;
        let banned = rules.banned_count();
        let bag = backpacked::Backpack::new(rules);
        report.backpack = Some(Backpack {
            unlocked: bag.capacity(),
            capacity: bag.max_capacity(),
            banned,
        });
    }
    Ok(report)
}

/// Local JSON report. No extraction, writes, mod execution or network requests.
pub fn report(root: &Path) -> Result<String, String> {
    serde_json::to_string_pretty(&scan(root)?).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn tachyon_report_resolves_optional_mods_across_jars_and_ignores_disabled_archives() {
        let root = std::env::temp_dir().join(format!(
            "tachyon-probe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir = root.join("mods");
        fs::create_dir_all(&dir).unwrap();
        let jar = |name: &str, id: &str, with_recipe: bool| {
            let mut out = zip::ZipWriter::new(fs::File::create(dir.join(name)).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            out.start_file("META-INF/neoforge.mods.toml", options)
                .unwrap();
            write!(out, "[[mods]]\nmodId = \"{id}\"\nversion = \"1.0\"\n").unwrap();
            if id == "createfood" {
                out.start_file("data/farmersdelight/recipe/cutting/beef.json", options)
                    .unwrap();
                out.write_all(br#"{"neoforge:conditions":[]}"#).unwrap();
            }
            if with_recipe {
                out.start_file(
                    "data/create_aquatic_ambitions/recipe/channeling/test.json",
                    options,
                )
                .unwrap();
                out.write_all(br#"{"type":"create_aquatic_ambitions:channeling","neoforge:conditions":[{"type":"neoforge:mod_loaded","modid":"other"}],"ingredients":[{"item":"minecraft:stone"}],"results":[{"id":"minecraft:sand"}]}"#).unwrap();
            }
            out.finish().unwrap();
        };
        jar("a.jar", "create_aquatic_ambitions", true);
        jar("z.jar.disabled", "other", false);
        let absent = scan(&root).unwrap();
        assert_eq!(
            (absent.jars, absent.gated_channeling, absent.channeling),
            (1, 1, 0)
        );
        jar("z.jar", "other", false);
        let active = scan(&root).unwrap();
        assert_eq!(
            (active.jars, active.gated_channeling, active.channeling),
            (2, 0, 1)
        );
        assert_eq!(active.missing.len(), PRIORITIES.len() - 1);
        jar("addon.jar", "createfood", false);
        jar("slicer.jar", "sliceanddice", false);
        let extra = scan(&root).unwrap();
        assert_eq!(extra.external_cuts, 1);
        assert!(extra.slicer.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn tachyon_report_includes_default_curios_player_slots_from_definitions() {
        let root = std::env::temp_dir().join(format!(
            "tachyon-curios-probe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir = root.join("mods");
        fs::create_dir_all(&dir).unwrap();
        let mut out = zip::ZipWriter::new(fs::File::create(dir.join("curios.jar")).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        out.start_file("META-INF/neoforge.mods.toml", options)
            .unwrap();
        out.write_all(b"[[mods]]\nmodId = \"curios\"\nversion = \"9.6.1\"\n")
            .unwrap();
        for slot in curios::PLAYER_SLOT_IDS {
            out.start_file(format!("data/curios/curios/slots/{slot}.json"), options)
                .unwrap();
            out.write_all(br#"{"size":1}"#).unwrap();
        }
        out.finish().unwrap();

        let report = scan(&root).unwrap();
        let expected = curios::PLAYER_SLOT_IDS
            .into_iter()
            .map(|slot| (slot.to_owned(), 1))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(report.player_slots, expected);
        fs::remove_dir_all(root).unwrap();
    }
}
