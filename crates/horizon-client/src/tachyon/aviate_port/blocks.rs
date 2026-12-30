use super::*;
use std::collections::BTreeMap;

const HORIZONTAL: &str = "north east south west";
const DIRECTIONS: &str = "north east south west up down";
const BOOL: &str = "false true";

// Model selectors omit properties used only by block logic or a dynamic renderer.
fn states(id: &str, model: &Value, finishes: &str, block: &mut Value) {
    let mut fields: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    if let Some(variants) = model["variants"].as_object() {
        for selector in variants.keys() {
            for (k, v) in selector.split(',').filter_map(|s| s.split_once('=')) {
                let list = fields.entry(k).or_default();
                if !list.contains(&v) {
                    list.push(v);
                }
            }
        }
    }
    for (k, values) in fields {
        let default = match k {
            "axis" if values.contains(&"y") => "y",
            "facing" if values.contains(&"north") => "north",
            "finish" => "natural",
            "cushion" => "leather",
            "stack" => "single",
            _ => values[0],
        };
        property(block, k, &values.join(" "), default);
    }
    let mut add = |key: &str, values: &str, default: &str| property(block, key, values, default);
    match id {
        "pilot_seat" => add("lift", "0 1 2 3 4 5 6", "2"),
        "tanker" | "tanker_shell" => {
            add("axis", "x z", "x");
            add("high_cap", BOOL, "true");
            add("low_cap", BOOL, "true");
            if id == "tanker" {
                add("fill", "0 1 2 3 4", "0");
            } else {
                add(
                    "spot",
                    "up down left right up_left up_right down_left down_right",
                    "up",
                );
            }
        }
        "tanker_saddle" => add("axis", "x z", "x"),
        "reinforced_wing"
        | "symmetric_wing"
        | "copycat_reinforced_wing"
        | "copycat_symmetric_wing" => {
            add("axis", "x y z", "y");
            add("facing", HORIZONTAL, "north");
            add("thickness", "1 2 3 4 5 6 7", "1");
            add("end", "0 1 2", "0");
            for key in ["has_light", "powered", "warped"] {
                add(key, BOOL, "false");
            }
        }
        "airframe_structure" => add("facing", DIRECTIONS, "north"),
        "airframe_structure_part" => {
            add("facing", HORIZONTAL, "north");
            add("offset", "1 2 3 4 5 6 7 8 9 10 11 12 13 14 15", "1");
        }
        "turboprop_engine" => {
            add("facing", HORIZONTAL, "north");
            add("axis", "x y z", "z");
            add("rear", BOOL, "false");
            add("waterlogged", BOOL, "false");
        }
        engine if engine.ends_with("_engine") => {
            add("facing", DIRECTIONS, "north");
            add("segment", "0 1 2", "0");
        }
        "large_propeller_hub" => {
            add("facing", DIRECTIONS, "north");
            add("finish", finishes, "natural");
        }
        "redstone_motor"
        | "tiny_cable_spool"
        | "wire_hook"
        | "cable_bearing"
        | "simulated_cable_bearing"
        | "strut_mount"
        | "big_tailwheel_module"
        | "steerable_tailwheel_module"
        | "tailwheel_module"
        | "tailskid_module" => {
            add("facing", DIRECTIONS, "up");
            add("axis", "x y z", "y");
        }
        "cable_spool" => {
            add("axis", "x y z", "z");
            add("position", "negative center positive", "center");
        }
        "beacon_light" => {
            add("facing", DIRECTIONS, "up");
            add("lamps", "1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16", "16");
            add("powered", BOOL, "false");
        }
        "landing_gear" | "stiff_landing_gear" => {
            add("facing", HORIZONTAL, "north");
            add("style", "1 2 3", "1");
            add("handed", BOOL, "false");
            if id == "landing_gear" {
                add("down", BOOL, "true");
            }
        }
        "biplane_wheel" => {
            add("facing", HORIZONTAL, "south");
            add("style", "1 2 3", "1");
            add("finish", finishes, "natural");
        }
        "landing_gear_wheel" => {
            add("facing", HORIZONTAL, "north");
            add("braked", BOOL, "false");
        }
        "tailwheel" | "big_tailwheel" | "steerable_tailwheel" | "tailskid" => {
            add("facing", HORIZONTAL, "north");
            add("face", "floor wall ceiling", "ceiling");
        }
        "flight_data_recorder" => add("facing", HORIZONTAL, "north"),
        "aircraft_autocannon" | "aircraft_heavy_mg" | "aircraft_machine_gun" => {
            add("facing", DIRECTIONS, "north");
            add("powered", BOOL, "false");
        }
        "radiator" => add("facing", HORIZONTAL, "south"),
        "hose_connector" | "hose_hook" => add("facing", DIRECTIONS, "down"),
        "flat_control_panel" => {
            add("facing", HORIZONTAL, "north");
            for side in DIRECTIONS.split_whitespace() {
                add(side, BOOL, if side == "down" { "true" } else { "false" });
            }
        }
        _ => {}
    }
}

fn property(block: &mut Value, key: &str, values: &str, default: &str) {
    block["state_properties"][key] = if values == BOOL {
        json!({"type":"boolean"})
    } else {
        json!({"type":"enum","values":values.split_whitespace().collect::<Vec<_>>()})
    };
    block["default_state"][key] = json!(default);
}

fn fluid(root: &Path, id: &str) -> Result<(), String> {
    let (sprite, tint) = match id {
        "antifreeze" => ("minecraft:block/water_still".to_owned(), 0xd858e678u32),
        "profreeze" => ("minecraft:block/water_still".to_owned(), 0xe044e9e7u32),
        _ => (format!("create_aviate:fluid/{id}_still"), u32::MAX),
    };
    let oil = id == "castor_oil";
    write(
        &root.join(format!("fluid/{id}.json")),
        &json!({"sprite":sprite,"tint":tint,"world":{"tick_delay":5,"drop_off":if oil{2}else{1},"slope_find_distance":if oil{2}else{4},"source_conversion":false,"bucket":true}}),
    )
}

pub(super) fn declare(dir: &Path, lang: &mut Value) -> Result<BTreeSet<String>, String> {
    let root = dir.join(DATA).join("horizon");
    let models = dir.join(ASSETS).join("blockstates");
    let item_models = dir.join(ASSETS).join("models/item");
    let mut ids = ids(&models)?;
    // These old meshes have no corresponding entry in CreateAirframes.
    ids.remove("static_gear_mount");
    ids.remove("static_gear_rod_support");
    let drum = read(&models.join("fuel_drum.json"))?;
    let finishes = drum["variants"]
        .as_object()
        .ok_or("fuel_drum variants")?
        .keys()
        .filter_map(|s| s.strip_prefix("finish="))
        .collect::<Vec<_>>()
        .join(" ");
    for id in &ids {
        if FLUIDS.contains(&id.as_str()) {
            fluid(&root, id)?;
            continue;
        }
        let item = item_models.join(format!("{id}.json")).is_file();
        let solid = id.contains("aluminum") || id.ends_with("paper_envelope");
        let mut block = json!({"template":"minecraft:polished_andesite","item":item,"properties":{"sounds":"minecraft:iron_block","occludes":solid}});
        states(
            id,
            &read(&models.join(format!("{id}.json")))?,
            &finishes,
            &mut block,
        );
        shapes::apply(id, &mut block);
        if id == "castor_plant" || id == "redstone_motor" {
            let alias = if id == "castor_plant" {
                "create_aviate:castor_beans"
            } else {
                "create_aviate:redstone_starter"
            };
            block["block_item"] = json!(alias);
            block["pick_item"] = json!(alias);
        }
        if id == "castor_plant" {
            block["properties"] = json!({"sounds":"minecraft:wheat","hardness":0,"occludes":false,"random_ticks":{"property":"age","values":["0","1","2"]}});
        }
        if item && let Some(size) = items::stack_size(id) {
            block["components"] = json!({"minecraft:max_stack_size":size});
        }
        let key = format!("block.create_aviate.{id}");
        if lang[&key].is_null() {
            for finish in finishes.split_whitespace() {
                if let Some(base) = id.strip_prefix(&format!("{finish}_"))
                    && let Some(label) = lang[format!("block.create_aviate.{base}")].as_str()
                {
                    lang[&key] = json!(format!("{} {label}", items::title(finish)));
                    break;
                }
            }
            if lang[&key].is_null() {
                lang[&key] = json!(items::title(id));
            }
        }
        write(&root.join(format!("block/{id}.json")), &block)?;
    }
    Ok(ids)
}
