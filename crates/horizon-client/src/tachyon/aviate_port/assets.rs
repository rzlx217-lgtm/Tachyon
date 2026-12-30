//! Use complete meshes shipped in the player's archive for Java-rendered
//! models. These are static previews, with no implication of animated motion.
use super::*;

const ENGINES: [(&str, &str); 8] = [
    ("inline_engine", "block/engines/inline_1_complete"),
    ("a_bank_engine", "block/engines/abank_1_complete"),
    ("v_bank_engine", "block/engines/vbank_1_complete"),
    ("boxer_engine", "block/engines/boxer_1_complete"),
    ("radial_engine", "block/engines/radial_r1_c7_complete"),
    ("rotary_engine", "block/engines/rotary_r1_c7_complete"),
    ("large_radial_engine", "block/engines/large_r1_c9_complete"),
    ("turboprop_engine", "block/turboprop_engine/complete"),
];
fn cap(root: &Path, model: &mut Value) -> Result<(), String> {
    let mut source = read(&root.join("headwear/aviator_cap.json"))?;
    let cubes = source["cubes"].as_array_mut().ok_or("aviator_cap cubes")?;
    for cube in cubes.iter_mut() {
        for face in cube["faces"]
            .as_object_mut()
            .ok_or("aviator_cap faces")?
            .values_mut()
        {
            face["texture"] = json!("#cap");
            for uv in face["uv"].as_array_mut().ok_or("aviator_cap uv")? {
                *uv = json!(uv.as_f64().ok_or("aviator_cap coordinate")? / 4.);
            }
        }
    }
    model["parent"] = json!("minecraft:block/block");
    model["textures"] =
        json!({"cap":"create_aviate:headwear/aviator_cap_default","particle":"#cap"});
    model["elements"] = json!(cubes);
    Ok(())
}
fn inventory(root: &Path, id: &str) -> Result<(), String> {
    let path = root.join(format!("models/item/{id}.json"));
    let mut model = read(&path)?;
    if model["parent"] == "builtin/entity" {
        if id == "aviator_cap" {
            cap(root, &mut model)?;
        } else {
            let target = match id {
                "reinforced_wing" => "block/reinforced_wing/complete".to_string(),
                "symmetric_wing" => "block/reinforced_wing/symmetric_complete".to_string(),
                "hose_connector" => "block/hose_connector/base".to_string(),
                "ballooneers_hat" => "block/cable/ballooneers_hat".to_string(),
                _ if id.ends_with("propeller_blade") => format!("item/{id}_icon"),
                _ => ENGINES
                    .iter()
                    .find(|(engine, _)| *engine == id)
                    .ok_or_else(|| id.to_owned())?
                    .1
                    .to_owned(),
            };
            if !root.join(format!("models/{target}.json")).is_file() {
                return Err(target);
            }
            model["parent"] = json!(format!("create_aviate:{target}"));
        }
        write(&path, &model)?;
    }
    write(
        &root.join(format!("items/{id}.json")),
        &json!({"model":{"type":"minecraft:model","model":format!("create_aviate:item/{id}")}}),
    )
}

const SIDES: [(&str, i32, i32); 6] = [
    ("north", 0, 0),
    ("east", 0, 90),
    ("south", 0, 180),
    ("west", 0, 270),
    ("up", 270, 0),
    ("down", 90, 0),
];
fn orient(parts: &mut Vec<Value>, models: &[&str], sides: usize, filter: Value) {
    for &(side, x, y) in &SIDES[..sides] {
        let mut when = filter.clone();
        when["facing"] = json!(side);
        for model in models {
            parts.push(
                json!({"when":when,"apply":{"model":format!("create_aviate:{model}"),"x":x,"y":y}}),
            );
        }
    }
}
fn multipart(dir: &Path, id: &str, parts: &[Value]) -> Result<(), String> {
    write(&dir.join(format!("{id}.json")), &json!({"multipart":parts}))
}
fn world(root: &Path) -> Result<(), String> {
    let dir = root.join("blockstates");
    for (id, model) in ENGINES.into_iter().chain([
        ("airframe_structure", "block/airframe_structure/rib"),
        ("hose_connector", "block/hose_connector/base"),
        ("hose_hook", "block/cable/hook"),
        ("wire_hook", "block/cable/hook"),
        ("tiny_cable_spool", "block/cable/tiny_spool"),
        ("cable_bearing", "block/cable/bearing"),
        ("simulated_cable_bearing", "block/cable/simulated_bearing"),
        ("strut_mount", "block/cable/double_hook"),
    ]) {
        let mut parts = vec![];
        orient(
            &mut parts,
            &[model],
            if id == "turboprop_engine" { 4 } else { 6 },
            json!({}),
        );
        multipart(&dir, id, &parts)?;
    }
    for (id, models) in [
        (
            "flight_data_recorder",
            &[
                "block/flight_data_recorder/body",
                "block/flight_data_recorder/core",
                "block/flight_data_recorder/front_spool",
                "block/flight_data_recorder/rear_spool",
                "block/flight_data_recorder/ring_y",
                "block/flight_data_recorder/ring_z",
            ][..],
        ),
        (
            "redstone_motor",
            &[
                "block/cable/redstone_motor",
                "block/cable/redstone_motor_rotor",
            ][..],
        ),
    ] {
        let mut parts = vec![];
        orient(
            &mut parts,
            models,
            if id == "redstone_motor" { 6 } else { 4 },
            json!({}),
        );
        multipart(&dir, id, &parts)?;
    }
    let mut beacon = vec![];
    for (powered, state) in [("true", "on"), ("false", "off")] {
        let body = format!("block/beacon_light/beacon_light_{state}");
        orient(
            &mut beacon,
            &[&body, &format!("{body}_glass")],
            6,
            json!({"powered":powered}),
        );
    }
    multipart(&dir, "beacon_light", &beacon)?;
    write(
        &dir.join("cable_spool.json"),
        &json!({"variants":{
        "axis=x":{"model":"create_aviate:block/cable/spool","y":90},
        "axis=y":{"model":"create_aviate:block/cable/spool","x":90},
        "axis=z":{"model":"create_aviate:block/cable/spool"}}}),
    )?;
    let mut hub = vec![];
    let mut wheel = vec![];
    for finish in ids(&root.join("models/item/large_propeller_hub"))? {
        orient(
            &mut hub,
            &[&format!("item/large_propeller_hub/{finish}")],
            6,
            json!({"finish":finish}),
        );
        orient(
            &mut wheel,
            &[&format!("item/biplane_wheel/s2/{finish}")],
            4,
            json!({"finish":finish,"style":"2"}),
        );
    }
    for style in ["1", "3"] {
        orient(
            &mut wheel,
            &[&format!("item/biplane_wheel/s{style}")],
            4,
            json!({"style":style}),
        );
    }
    multipart(&dir, "large_propeller_hub", &hub)?;
    multipart(&dir, "biplane_wheel", &wheel)?;
    for id in ["landing_gear", "stiff_landing_gear"] {
        let mut gear = vec![];
        for style in ["1", "2", "3"] {
            orient(
                &mut gear,
                &[&format!("item/{id}/s{style}")],
                4,
                json!({"style":style}),
            );
        }
        multipart(&dir, id, &gear)?;
    }
    for id in [
        "tailwheel",
        "steerable_tailwheel",
        "big_tailwheel",
        "tailskid",
    ] {
        let mut parts = vec![];
        orient(&mut parts, &[&format!("item/{id}")], 4, json!({}));
        multipart(&dir, id, &parts)?;
    }
    for id in ["reinforced_wing", "symmetric_wing"] {
        let path = dir.join(format!("{id}.json"));
        let mut model = read(&path)?;
        for part in model["multipart"]
            .as_array_mut()
            .ok_or_else(|| id.to_string())?
        {
            if let Some(when) = part["when"].as_object_mut() {
                when.remove("warped");
            }
        }
        write(&path, &model)?;
        write(
            &dir.join(format!("copycat_{id}.json")),
            &json!({"variants":{"":{"model":format!("create_aviate:block/copycat_{id}")}}}),
        )?;
    }
    Ok(())
}

pub(super) fn stage(dir: &Path, items: &BTreeSet<String>) -> Result<(), String> {
    let root = dir.join(ASSETS);
    for id in items {
        inventory(&root, id)?;
    }
    world(&root)
}
