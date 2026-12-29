//! Load the shipped package through Tachyon's actual package reader. Check
//! cross-file references that the loader would otherwise skip at run time.
use horizon_mod_package::{Content, packages};
use mod_quantum_voyages::BUILT;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tachyon/content")
}

fn addon() -> PathBuf {
    root().join("_create_addons").join(BUILT.id)
}

fn read(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(
        &fs::read(path.as_ref()).unwrap_or_else(|_| panic!("missing {}", path.as_ref().display())),
    )
    .unwrap()
}

fn content() -> Content {
    let package = packages::read_bundled_native(&addon()).unwrap();
    assert_eq!(package.manifest.id, BUILT.id);
    assert_eq!(package.manifest.version, BUILT.version);
    assert_eq!(package.manifest.side, BUILT.side);
    assert!(package.manifest.dependencies.contains_key("create"));
    Content::read_declaring(&addon(), &package.manifest, &[]).unwrap()
}

fn sprite(path: &Path, reference: &str) {
    let name = reference.strip_prefix("create_quantum:").unwrap();
    let bytes = fs::read(path.join(format!("textures/{name}.png")))
        .unwrap_or_else(|_| panic!("no {name} texture"));
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&bytes[16..24], &[0, 0, 0, 16, 0, 0, 0, 16]);
}

fn model(assets: &Path, reference: &str) {
    let name = reference.strip_prefix("create_quantum:").unwrap();
    let data = read(assets.join(format!("models/{name}.json")));
    for texture in data["textures"].as_object().unwrap().values() {
        sprite(assets, texture.as_str().unwrap());
    }
}

#[test]
fn all_block_states_and_inventory_entries_have_models_textures_and_names() {
    let pack = content();
    let assets = addon().join("assets/create_quantum");
    let en = read(assets.join("lang/en_us.json"));
    let id = read(assets.join("lang/id_id.json"));
    for (key, value) in en.as_object().unwrap() {
        let translation = id[key].as_str().unwrap_or_else(|| panic!("missing {key}"));
        assert_eq!(
            value.as_str().unwrap().matches("%s").count(),
            translation.matches("%s").count(),
            "{key}"
        );
    }
    let mut entries = BTreeSet::new();
    for block in &pack.blocks {
        let path = block.id.strip_prefix("create_quantum:").unwrap();
        assert!(en[format!("block.create_quantum.{path}")].is_string());
        let states = read(assets.join(format!("blockstates/{path}.json")));
        let variants = states["variants"].as_object().unwrap();
        if matches!(path, "quantum_drive" | "quantum_motor") {
            for axis in ["x", "y", "z"] {
                for level in ["empty", "one", "two", "three", "full"] {
                    assert!(variants.contains_key(&format!("axis={axis},charge={level}")));
                }
            }
        }
        for variant in variants.values() {
            model(&assets, variant["model"].as_str().unwrap());
        }
        if block.item {
            entries.insert(block.id.clone());
            let loot =
                read(addon().join(format!("data/create_quantum/loot_table/blocks/{path}.json")));
            assert_eq!(loot["pools"][0]["entries"][0]["name"], block.id);
        }
    }
    for item in &pack.items {
        let path = item.id.strip_prefix("create_quantum:").unwrap();
        assert!(en[format!("item.create_quantum.{path}")].is_string());
        entries.insert(item.id.clone());
    }
    let tab = &pack.creative_tabs[0];
    assert!(en[&tab.title].is_string());
    assert!(entries.contains(&tab.icon));
    assert_eq!(entries, tab.items.iter().cloned().collect::<BTreeSet<_>>());
    for entry in entries {
        let path = entry.strip_prefix("create_quantum:").unwrap();
        let data = read(assets.join(format!("items/{path}.json")));
        model(&assets, data["model"]["model"].as_str().unwrap());
    }
}

#[test]
fn survival_progression_has_no_missing_or_circular_ingredients() {
    let dir = addon().join("data/create_quantum/recipe");
    let create = root().join("_create_decl/data/create/horizon");
    let recipes = fs::read_dir(dir)
        .unwrap()
        .map(|f| read(f.unwrap().path()))
        .collect::<Vec<_>>();
    let mut available = BTreeSet::new();
    let craft = |available: &mut BTreeSet<String>| {
        loop {
            let start = available.len();
            for recipe in &recipes {
                let known = |input: &Value| {
                    let value = input.as_str().unwrap();
                    if let Some(name) = value.strip_prefix("create:") {
                        assert!(
                            ["block", "item"]
                                .iter()
                                .any(|kind| create.join(format!("{kind}/{name}.json")).is_file()),
                            "{value}"
                        );
                        true
                    } else {
                        value.starts_with("minecraft:") || available.contains(value)
                    }
                };
                let ready = if let Some(keys) = recipe["key"].as_object() {
                    keys.values().all(known)
                } else {
                    known(&recipe["ingredient"])
                };
                if ready {
                    available.insert(recipe["result"]["id"].as_str().unwrap().to_owned());
                }
            }
            if available.len() == start {
                break;
            }
        }
    };
    craft(&mut available);
    for item in ["quantum_drive", "quantum_cell", "lunar_chart"] {
        assert!(available.contains(&format!("create_quantum:{item}")));
    }
    assert!(!available.contains("create_quantum:belt_chart"));
    available.insert("create_quantum:lunar_prism".into());
    craft(&mut available);
    assert!(available.contains("create_quantum:belt_chart"));
    assert!(!available.contains("create_quantum:quantum_motor"));
    available.insert("create_quantum:stellar_ore".into());
    craft(&mut available);
    assert!(available.contains("create_quantum:quantum_motor"));
    assert!(!available.contains("create_quantum:charged_cell"));
}
