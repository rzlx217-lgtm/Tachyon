//! Create: Aviate content from the player's own NeoForge archive. The generic
//! carry has already validated the paths and unpacked the resources. Do all
//! reconstruction under the staging directory so the installed pack stays
//! available if any step fails. No Java is loaded by the game.
mod assets;
mod blocks;
mod items;
mod recipes;
mod shapes;

use horizon_mod_package::{Content, Package};
use horizon_port_pack::check::Check;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub(super) const ID: &str = "create_aviate";
const VERSION: &str = "0.1.0-beta";
const SHA512: &str = "c1f1fb9a80f9027797ba45b44e13e85067d782c2c52396ef67e47736a8019ad92dcf2c6b4ac0f3ee420786afd93e558ca5739307fe98c79a6cc17f688c060ce2";
const ASSETS: &str = "assets/create_aviate";
const DATA: &str = "data/create_aviate";
const FLUIDS: [&str; 4] = ["antifreeze", "profreeze", "castor_oil", "octanated_lava"];
const COPYCATS: [&str; 5] = [
    "copycat_half_slice",
    "copycat_vertical_half_slice",
    "copycat_byte_layer",
    "copycat_shifted_half_panel",
    "copycat_floater",
];

fn read(file: &Path) -> Result<Value, String> {
    let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", file.display()))
}

fn write(file: &Path, value: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let parent = file.parent().ok_or_else(|| file.display().to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
}

/// Only top-level declarations. A nested model (for example the 33 cushion
/// finishes of a seat) is a rendering choice, never an independent item.
fn ids(dir: &Path) -> Result<BTreeSet<String>, String> {
    let mut result = BTreeSet::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_file()
            && let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_suffix(".json"))
        {
            result.insert(id.to_owned());
        }
    }
    Ok(result)
}

fn discard(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_dir_all(path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// The standalone pack detector mistakes the add-on for the owner of Sable
/// and Copycats. Give the five additional forms local ids and keep the
/// physics selectors in the add-on. Neither installed dependency is edited.
fn isolate(work: &Path, dir: &Path, lang: &mut Value) -> Result<(), String> {
    let manifest = dir.join("horizon-mod.toml");
    let text = fs::read_to_string(&manifest).map_err(|e| e.to_string())?;
    let mut text = text
        .lines()
        .filter(|line| !line.starts_with("namespaces = "))
        .collect::<Vec<_>>()
        .join("\n");
    text.push_str("\nlicense = \"All Rights Reserved\"\n");
    fs::write(&manifest, text).map_err(|e| e.to_string())?;
    let output = dir.join(ASSETS);
    let extras = dir.join("assets/copycats");
    let labels = read(&extras.join("lang/en_us.json"))?;
    for id in COPYCATS {
        let field = format!("block.copycats.{id}");
        lang[format!("block.create_aviate.{id}")] = labels[&field].clone();
        let item = format!("models/item/{id}.json");
        let mut model = read(&extras.join(&item))?;
        if id == "copycat_floater" {
            model = json!({"parent":"minecraft:block/cube_all", "textures":{"all":"create:block/copycat_base"}});
        }
        write(&output.join(item), &model)?;
        write(
            &output.join(format!("blockstates/{id}.json")),
            &json!({"variants":{"":{"model":format!("create_aviate:item/{id}")}}}),
        )?;
        let loot = format!("loot_table/blocks/{id}.json");
        let mut drop = read(&dir.join("data/copycats").join(&loot))?;
        drop["pools"][0]["entries"][0]["name"] = json!(format!("create_aviate:{id}"));
        // Once declared here these blocks still drop themselves with the
        // dependency disabled. Their stonecutting recipes remain conditional.
        drop.as_object_mut()
            .ok_or_else(|| loot.clone())?
            .remove("neoforge:conditions");
        write(&dir.join(DATA).join(loot), &drop)?;
        let physics = format!("physics_block_properties/{id}.json");
        let mut properties = read(&dir.join("data/copycats").join(&physics))?;
        properties["selector"] = json!(format!("create_aviate:{id}"));
        write(&dir.join(DATA).join(physics), &properties)?;
    }
    let physics = dir.join("data/sable/physics_block_properties");
    for id in ids(&physics)? {
        let name = format!("{id}.json");
        write(
            &dir.join(DATA).join("physics_block_properties").join(&name),
            &read(&physics.join(name))?,
        )?;
    }
    recipes::stage_tags(work, dir)?;
    discard(&extras)?;
    discard(&dir.join("data/copycats"))?;
    discard(&dir.join("data/sable"))
}

fn stage(work: &Path, check: &mut Check) -> Result<(), String> {
    let dir = work.join("carry");
    let lang_path = dir.join(ASSETS).join("lang/en_us.json");
    let mut lang = read(&lang_path)?;
    isolate(work, &dir, &mut lang)?;
    // Drop the template guesses and duplicate items of the original carry.
    // Only derived files in this new staging area are regenerated.
    discard(&dir.join(DATA).join("horizon"))?;
    discard(&dir.join(ASSETS).join("items"))?;
    let block_ids = blocks::declare(&dir, &mut lang)?;
    let item_ids = items::declare(&dir, &block_ids, &mut lang)?;
    write(&lang_path, &lang)?;
    assets::stage(&dir, &item_ids)?;
    recipes::stage(work, &dir)?;
    let manifest = Package::read(&dir).map_err(|e| e.to_string())?.manifest;
    let content = Content::read(&dir, &manifest)?;
    let blocks = content.blocks.len();
    let items = content.items.len() + content.blocks.iter().filter(|b| b.item).count();
    if blocks != block_ids.len() || items != item_ids.len() || content.fluids.len() != FLUIDS.len()
    {
        return Err(format!(
            "{ID}: {blocks} blocks, {items} items, {} fluids",
            content.fluids.len()
        ));
    }
    check.namespaces = vec![ID.to_owned()];
    check.ports = vec![
        format!("{blocks} blocks"),
        format!("{items} items"),
        format!("{} fluids", content.fluids.len()),
    ];
    check.skipped.retain(|line| {
        !line.contains("no vanilla block to copy") && !line.contains("types Horizon doesn't have")
    });
    check.summary = format!(
        "{} {} · {}",
        check.name,
        check.version,
        check.ports.join(", ")
    );
    write(
        &dir.join("tachyon-check.json"),
        &serde_json::to_value(check).map_err(|e| e.to_string())?,
    )
}

fn publish(work: &Path, target: &Path) -> Result<(), String> {
    let source = work.join("carry");
    // Keep the backup outside the generic scratch area. If rollback itself
    // fails the next import must not remove the previous installation.
    let backup = work.with_file_name(".tachyon-aviate-backup");
    let replacing = target.try_exists().map_err(|e| e.to_string())?;
    if replacing {
        if backup.try_exists().map_err(|e| e.to_string())?
            || !target.join("horizon-mod.toml").is_file()
        {
            return Err(format!(
                "{ID}: {} or {}",
                backup.display(),
                target.display()
            ));
        }
        fs::rename(target, &backup).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    if let Err(e) = fs::rename(&source, target) {
        if replacing {
            fs::rename(&backup, target).map_err(|r| format!("{e}; {}: {r}", backup.display()))?;
        }
        return Err(format!("{}: {e}", target.display()));
    }
    if replacing && let Err(e) = discard(&backup) {
        log::warn!("{ID}: {e}");
    }
    Ok(())
}

pub(super) fn install(
    work: &Path,
    jar: &Path,
    target: &Path,
    check: &mut Check,
) -> Result<(), String> {
    if check.version != VERSION || super::fetch::hash_of(jar).as_deref() != Some(SHA512) {
        return Err(format!("{ID} {VERSION}: {} (SHA-512)", jar.display()));
    }
    stage(work, check)?;
    publish(work, target)
}

#[cfg(all(test, not(target_os = "android")))]
mod tests;
