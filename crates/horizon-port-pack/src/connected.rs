//! Create: Connected (`create_connected` 1.3.4) from the player's own NeoForge jar: its models,
//! textures, names, recipes, loot and tags, and declarations for the blocks the native add-on
//! (`mod-create`, `connected`) runs. Nothing of the mod is in this repository, and no Java is
//! loaded. What the declarations say (properties, states) is the mod's block states.

use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Seek};
use std::path::Path;

pub const ID: &str = "create_connected";
/// The version the jar declares, and the one the native add-on registers under.
pub const JAR_VERSION: &str = "1.3.4-mc1.21.1";
const VERSION: &str = "1.3.4";

const AXES: &[&str] = &["x", "y", "z"];
const FACINGS: &[&str] = &["north", "south", "east", "west", "up", "down"];
const BOOL: &[&str] = &["false", "true"];

/// A state property: its name, values and default. `BOOL` values declare a boolean.
type Property = (&'static str, &'static [&'static str], &'static str);

const AXIS: Property = ("axis", AXES, "y");
const FACING: Property = ("facing", FACINGS, "north");

const fn flag(name: &'static str, default: &'static str) -> Property {
    (name, BOOL, default)
}

struct Block {
    id: &'static str,
    properties: &'static [Property],
    /// Whether its block entity draws the whole block (`ENTITYBLOCK_ANIMATED`), or only what
    /// turns beside a static model.
    animated: bool,
}

const fn block(id: &'static str, properties: &'static [Property]) -> Block {
    Block {
        id,
        properties,
        animated: false,
    }
}

const fn animated(id: &'static str, properties: &'static [Property]) -> Block {
    Block {
        id,
        properties,
        animated: true,
    }
}

const ONE_WAY: &[Property] = &[FACING, flag("uncoupled", "false")];
const POWERED: &[Property] = &[AXIS, flag("powered", "false")];
const CRANK: &[Property] = &[
    AXIS,
    ("facing", FACINGS, "up"),
    flag("waterlogged", "false"),
];

const BLOCKS: &[Block] = &[
    block("parallel_gearbox", &[AXIS]),
    block("six_way_gearbox", &[AXIS]),
    block(
        "brass_gearbox",
        &[
            AXIS,
            flag("face_1_flipped", "true"),
            flag("face_2_flipped", "true"),
            flag("face_3_flipped", "false"),
            flag("face_4_flipped", "false"),
        ],
    ),
    block("inverted_clutch", POWERED),
    block("inverted_gearshift", POWERED),
    block("freewheel_clutch", ONE_WAY),
    block("centrifugal_clutch", ONE_WAY),
    block(
        "overstress_clutch",
        &[
            AXIS,
            flag("powered", "false"),
            ("state", &["coupled", "uncoupling", "uncoupled"], "coupled"),
        ],
    ),
    animated("shear_pin", &[AXIS]),
    block("brake", POWERED),
    block(
        "encased_chain_cogwheel",
        &[
            AXIS,
            flag("axis_along_first", "false"),
            ("part", &["start", "middle", "end", "none"], "none"),
        ],
    ),
    block("cross_connector", &[AXIS]),
    block("andesite_encased_cross_connector", &[AXIS]),
    block("brass_encased_cross_connector", &[AXIS]),
    animated("crank_wheel", CRANK),
    animated("large_crank_wheel", CRANK),
    // The fan catalysts act through their tags; these four have a processing type in Create.
    block("empty_fan_catalyst", &[]),
    block("fan_blasting_catalyst", &[]),
    block("fan_smoking_catalyst", &[]),
    block("fan_splashing_catalyst", &[]),
    block("fan_haunting_catalyst", &[]),
    // Their processing types belong to other mods: here they are only blocks.
    block("fan_seething_catalyst", &[]),
    block("fan_sanding_catalyst", &[]),
];

/// Items that place a gearbox on its side, and the block each places.
const VERTICAL: &[(&str, &str)] = &[
    ("vertical_parallel_gearbox", "parallel_gearbox"),
    ("vertical_six_way_gearbox", "six_way_gearbox"),
    ("vertical_brass_gearbox", "brass_gearbox"),
];

/// Block entries with no item of their own.
const NO_ITEM: &[&str] = &[
    "andesite_encased_cross_connector",
    "brass_encased_cross_connector",
];

fn declared() -> BTreeSet<String> {
    BLOCKS
        .iter()
        .map(|b| b.id)
        .chain(VERTICAL.iter().map(|(item, _)| *item))
        .map(|id| format!("{ID}:{id}"))
        .collect()
}

fn write(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = file.parent().ok_or_else(|| file.display().to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
}

fn write_json(file: &Path, value: &Value) -> Result<(), String> {
    write(file, &serde_json::to_vec(value).map_err(|e| e.to_string())?)
}

fn declaration(block: &Block) -> Value {
    let mut value = json!({
        "template": "minecraft:glass",
        "item": !NO_ITEM.contains(&block.id),
        "properties": {
            "hardness": 1.5,
            "explosion_resistance": 6.0,
            "requires_tool": true,
            "sounds": "minecraft:andesite",
            "map_color": 34,
            "render_shape": if block.animated { "ENTITYBLOCK_ANIMATED" } else { "MODEL" },
        },
    });
    for &(name, values, default) in block.properties {
        value["state_properties"][name] = if values == BOOL {
            json!({"type": "boolean"})
        } else {
            json!({"type": "enum", "values": values})
        };
        value["default_state"][name] = json!(default);
    }
    value
}

/// A gearbox drops the item that places it the way it stands.
fn gearbox_loot(block: &str, vertical: &str) -> Value {
    let on_side = |axis: &str| {
        json!({"type": "minecraft:block_state_property", "block": format!("{ID}:{block}"),
               "properties": {"axis": axis}})
    };
    json!({
        "type": "minecraft:block",
        "pools": [{
            "rolls": 1,
            "entries": [{"type": "minecraft:alternatives", "children": [
                {"type": "minecraft:item", "name": format!("{ID}:{vertical}"),
                 "condition": {"type": "minecraft:any_of", "terms": [on_side("x"), on_side("z")]}},
                {"type": "minecraft:item", "name": format!("{ID}:{block}")},
            ]}],
            "condition": {"type": "minecraft:survives_explosion"},
        }],
        "random_sequence": format!("{ID}:blocks/{block}"),
    })
}

/// Every id or tag of the add-on that `value` names is one it declares.
fn only_declared(value: &Value, ids: &BTreeSet<String>) -> bool {
    match value {
        Value::String(s) => !s.starts_with("create_connected:") || ids.contains(s),
        Value::Array(list) => list.iter().all(|v| only_declared(v, ids)),
        Value::Object(map) => map.values().all(|v| only_declared(v, ids)),
        _ => true,
    }
}

/// The recipe as the pack reads it, or `None` for one that needs something not ported. The mod's
/// own condition (`feature_enabled`) is on by default; other conditions stay for the loader.
fn recipe(mut recipe: Value, ids: &BTreeSet<String>) -> Option<Value> {
    let conditions = recipe.as_object_mut()?.remove("neoforge:conditions");
    let kind = recipe["type"].as_str()?;
    if !(kind.starts_with("minecraft:") || kind.starts_with("create:"))
        || !only_declared(&recipe, ids)
    {
        return None;
    }
    let kept: Vec<Value> = conditions
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| c["type"] != "create_connected:feature_enabled")
        .cloned()
        .collect();
    crate::carry::renamed_ids(&mut recipe);
    if !crate::carry::upgrade_recipe(&mut recipe) {
        return None;
    }
    if !kept.is_empty() {
        recipe["neoforge:conditions"] = json!(kept);
    }
    Some(recipe)
}

/// A tag with only the add-on's declared entries, added to what is there; `None` with none left.
fn tag(tag: &Value, ids: &BTreeSet<String>) -> Option<Value> {
    let values: Vec<&Value> = tag["values"]
        .as_array()?
        .iter()
        .filter(|v| {
            v.as_str()
                .or_else(|| v["id"].as_str())
                .is_some_and(|id| ids.contains(id))
        })
        .collect();
    (!values.is_empty()).then(|| json!({"replace": false, "values": values}))
}

/// Writes the add-on's folder at `out` from the jar, and answers the blocks and items it holds.
pub fn stage(jar: &Path, out: &Path) -> Result<(usize, usize), String> {
    let file = fs::File::open(jar).map_err(|e| format!("{}: {e}", jar.display()))?;
    let mut zip = crate::zip_intake::open(file).map_err(|e| format!("{}: {e}", jar.display()))?;
    stage_zip(&mut zip, out)
}

fn stage_zip<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    out: &Path,
) -> Result<(usize, usize), String> {
    let ids = declared();
    let names: Vec<String> = zip
        .file_names()
        .map(|name| name.map(|name| name.into_owned()))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    // The same allowance the generic carry reads a jar under.
    let mut budget = crate::entry::Budget::archive();
    let mut read = |name: &str| -> Result<Vec<u8>, String> {
        let entry = zip.by_name(name).map_err(|e| format!("{name}: {e}"))?;
        let size = entry.size();
        budget
            .read(entry, size, 1 << 24)
            .map_err(|e| format!("{name}: {e}"))
    };
    let parse = |name: &str, bytes: &[u8]| -> Result<Value, String> {
        serde_json::from_slice(bytes).map_err(|e| format!("{name}: {e}"))
    };

    let assets = format!("assets/{ID}/");
    let recipes = format!("data/{ID}/recipe/");
    for name in &names {
        if name.ends_with('/') || horizon_mod_package::content::check_path(name).is_err() {
            continue;
        }
        if let Some(rest) = name.strip_prefix(&assets) {
            // Blockstates of blocks not declared would name properties nobody has.
            let wanted = match rest.strip_prefix("blockstates/") {
                Some(file) => BLOCKS.iter().any(|b| file == format!("{}.json", b.id)),
                None => {
                    rest.starts_with("models/")
                        || rest.starts_with("textures/")
                        || rest == "lang/en_us.json"
                }
            };
            if wanted {
                write(&out.join(name), &read(name)?)?;
            }
        } else if name.starts_with(&recipes) && name.ends_with(".json") {
            if let Some(value) = recipe(parse(name, &read(name)?)?, &ids) {
                write_json(&out.join(name), &value)?;
            }
        } else if name.ends_with(".json")
            && [ID, "minecraft", "c"]
                .iter()
                .any(|ns| name.starts_with(&format!("data/{ns}/tags/")))
            && let Some(value) = tag(&parse(name, &read(name)?)?, &ids)
        {
            write_json(&out.join(name), &value)?;
        }
    }

    for entry in BLOCKS {
        let id = entry.id;
        write_json(
            &out.join(format!("data/{ID}/horizon/block/{id}.json")),
            &declaration(entry),
        )?;
        let loot = format!("data/{ID}/loot_table/blocks/{id}.json");
        if let Some((vertical, _)) = VERTICAL.iter().find(|(_, block)| *block == id) {
            write_json(&out.join(&loot), &gearbox_loot(id, vertical))?;
        } else {
            let mut table = parse(&loot, &read(&loot)?)?;
            crate::carry::upgrade_loot(&mut table);
            write_json(&out.join(&loot), &table)?;
        }
    }
    for (item, block) in VERTICAL {
        write_json(
            &out.join(format!("data/{ID}/horizon/item/{item}.json")),
            &json!({"template": "minecraft:iron_ingot", "max_stack_size": 64,
                    "block": format!("{ID}:{block}")}),
        )?;
    }
    let items = BLOCKS
        .iter()
        .map(|b| b.id)
        .filter(|id| !NO_ITEM.contains(id))
        .chain(VERTICAL.iter().map(|(item, _)| *item));
    let mut count = 0;
    for id in items {
        count += 1;
        write_json(
            &out.join(format!("assets/{ID}/items/{id}.json")),
            &json!({"model": {"type": "minecraft:model", "model": format!("{ID}:item/{id}")}}),
        )?;
    }
    write(
        &out.join("horizon-mod.toml"),
        format!(
            "id = \"{ID}\"\nname = \"Create: Connected\"\nversion = \"{VERSION}\"\n\
             api = \"0.2\"\nside = \"both\"\ncapabilities = [\"registries\"]\n\
             license = \"AGPL-3.0\"\n"
        )
        .as_bytes(),
    )?;
    Ok((BLOCKS.len(), count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn jar(extra: &[(String, String)]) -> zip::ZipArchive<Cursor<Vec<u8>>> {
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let mut add = |name: &str, body: &str| {
            out.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            out.write_all(body.as_bytes()).unwrap();
        };
        for block in BLOCKS {
            if VERTICAL.iter().all(|(_, b)| *b != block.id) {
                add(
                    &format!("data/{ID}/loot_table/blocks/{}.json", block.id),
                    r#"{"type":"minecraft:block","pools":[{"rolls":1,"entries":[]}]}"#,
                );
            }
        }
        for (name, body) in extra {
            add(name, body);
        }
        zip::ZipArchive::new(out.finish().unwrap()).unwrap()
    }

    #[test]
    fn the_add_on_holds_what_it_declares_and_nothing_that_needs_more() {
        let dir = std::env::temp_dir().join(format!("connected-port-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let recipe = |result: &str| {
            format!(
                r#"{{"neoforge:conditions":[{{"type":"create_connected:feature_enabled","tag":"{result}"}}],
                "type":"minecraft:crafting_shapeless","ingredients":[{{"item":"create:shaft"}}],
                "result":{{"id":"{result}","count":1}}}}"#
            )
        };
        let mut zip = jar(&[
            (
                format!("data/{ID}/recipe/brake.json"),
                recipe("create_connected:brake"),
            ),
            (
                format!("data/{ID}/recipe/silo.json"),
                recipe("create_connected:item_silo"),
            ),
            (
                "data/minecraft/tags/block/mineable/pickaxe.json".into(),
                r#"{"values":["create_connected:brake","create_connected:item_silo"]}"#.into(),
            ),
        ]);
        stage_zip(&mut zip, &dir).unwrap();

        let read = |path: &str| -> Value {
            serde_json::from_slice(&fs::read(dir.join(path)).unwrap()).unwrap()
        };
        let brake = read("data/create_connected/recipe/brake.json");
        assert!(brake.get("neoforge:conditions").is_none());
        assert!(!dir.join("data/create_connected/recipe/silo.json").exists());
        assert_eq!(
            read("data/minecraft/tags/block/mineable/pickaxe.json")["values"],
            json!(["create_connected:brake"])
        );

        let manifest = horizon_mod_package::Package::read(&dir).unwrap().manifest;
        assert_eq!(
            (manifest.id.as_str(), manifest.version.as_str()),
            (ID, VERSION)
        );
        let content = horizon_mod_package::Content::read(&dir, &manifest).unwrap();
        assert_eq!(content.blocks.len(), BLOCKS.len());
        assert_eq!(content.items.len(), VERTICAL.len());
        let _ = fs::remove_dir_all(&dir);
    }
}
