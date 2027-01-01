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
    assert!(package.has_icon);
    assert!(package.manifest.dependencies.contains_key("create"));
    Content::read_declaring(&addon(), &package.manifest, &[]).unwrap()
}

fn sprite(path: &Path, reference: &str) {
    let name = reference.strip_prefix("create_quantum:").unwrap();
    let bytes = fs::read(path.join(format!("textures/{name}.png")))
        .unwrap_or_else(|_| panic!("no {name} texture"));
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    assert!(
        matches!(width, 32 | 64 | 128) && width == height,
        "{name}: {width}x{height}"
    );
}

fn model(assets: &Path, reference: &str) {
    let name = reference.strip_prefix("create_quantum:").unwrap();
    let data = read(assets.join(format!("models/{name}.json")));
    let textures = data["textures"].as_object().unwrap();
    for texture in textures.values() {
        sprite(assets, texture.as_str().unwrap());
    }
    if let Some(parts) = data["elements"].as_array() {
        assert!(!parts.is_empty() && parts.len() <= 96, "{name}");
        for part in parts {
            for axis in 0..3 {
                let lo = part["from"][axis].as_f64().unwrap();
                let hi = part["to"][axis].as_f64().unwrap();
                assert!(lo >= 0. && lo < hi && hi <= 16., "{name}: {part}");
            }
            for face in part["faces"].as_object().unwrap().values() {
                let key = face["texture"].as_str().unwrap().strip_prefix('#').unwrap();
                assert!(textures.contains_key(key), "missing {key} in {name}");
                if let Some(uv) = face["uv"].as_array() {
                    assert_eq!(uv.len(), 4);
                    assert!(
                        uv.iter()
                            .all(|n| (0.0..=16.0).contains(&n.as_f64().unwrap()))
                    );
                }
            }
        }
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
        if path == "rocket_tank" {
            for state in ["empty", "partial", "full"] {
                assert!(variants.contains_key(&format!("fuel={state}")));
            }
        }
        if matches!(path, "rocket_fin" | "rocket_fairing") {
            for facing in ["north", "east", "south", "west"] {
                assert!(variants.contains_key(&format!("facing={facing}")));
            }
        }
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
fn translated_tooltips_show_both_fares_and_only_attach_to_the_addon() {
    use mod_api::{__private as api, Identifier, ItemStack, Text, prelude::*, text::TextContent};
    let pack = content();
    let assets = addon().join("assets/create_quantum/lang");
    let lang = [
        read(assets.join("en_us.json")),
        read(assets.join("id_id.json")),
    ];
    let addon = mod_quantum_voyages::entry(|_, _, _| unreachable!());
    mod_api::testing::with_mods(vec![addon].into(), || {
        api::install_parts(api::mods(), &api::part_tests::rule_schema(), |_| true).unwrap();
        let entries = &pack.creative_tabs[0].items;
        api::resolve_items(
            entries
                .iter()
                .map(String::as_str)
                .chain(["minecraft:compass"]),
        )
        .unwrap();
        let host = mod_api::testing::FakeHost::new();
        let hover = |id| {
            let key = host.item_key(&Identifier::parse(id).unwrap()).unwrap();
            let mut lines = Vec::new();
            mod_api::dispatch_tooltip(&host, &ItemStack::of(key), &mut lines);
            lines
        };
        assert!(hover("minecraft:compass").is_empty());
        for id in entries {
            let lines = hover(id);
            for (line, _) in &lines {
                let TextContent::Translatable { key, arguments, .. } = &line.content else {
                    panic!("untranslated tooltip for {id}");
                };
                for table in &lang {
                    assert_eq!(
                        table[key].as_str().unwrap().matches("%s").count(),
                        arguments.len()
                    );
                }
            }
            match id.as_str() {
                "create_quantum:lunar_chart" | "create_quantum:belt_chart" => {
                    let cost = if id.ends_with("lunar_chart") {
                        "2000"
                    } else {
                        "4000"
                    };
                    assert_eq!(
                        lines[0].0,
                        Text::translate("create_quantum.tip.fare", vec![Text::literal(cost)])
                    );
                    assert_eq!(lines.len(), 4);
                    let rocket = if id.ends_with("lunar_chart") {
                        "4000"
                    } else {
                        "8000"
                    };
                    assert_eq!(
                        lines[1].0,
                        Text::translate("create_quantum.tip.launch", vec![Text::literal(rocket)])
                    );
                }
                "create_quantum:quantum_drive" | "create_quantum:quantum_motor" => {
                    assert_eq!(lines.len(), 2)
                }
                "create_quantum:rocket_tank" | "create_quantum:launch_pad" => {
                    assert!(lines.iter().any(|(line, _)| {
                        *line == Text::translate("create_quantum.tip.refuel", vec![])
                    }));
                }
                _ => {}
            }
        }
    });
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
    for item in [
        "quantum_drive",
        "quantum_cell",
        "lunar_chart",
        "rocket_cockpit",
        "rocket_engine",
        "rocket_fin",
        "hull_panel",
        "heat_shield",
        "thrust_frame",
        "pressure_chamber",
        "crew_seat",
        "accelerator_coil",
        "engine_bell",
        "booster_clamp",
        "interstage",
        "payload_rack",
        "cabin_glass",
        "boarding_hatch",
        "flight_computer",
        "rocket_fairing",
        "rocket_tank",
        "cargo_module",
        "launch_pad",
    ] {
        assert!(available.contains(&format!("create_quantum:{item}")));
    }
    assert!(!available.contains("create_quantum:heavy_thruster"));
    // The accelerator consumes a shard and stored drive energy outside crafting.
    available.insert("create_quantum:accelerated_crystal".into());
    craft(&mut available);
    assert!(available.contains("create_quantum:heavy_thruster"));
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
