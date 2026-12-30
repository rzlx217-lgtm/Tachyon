//! Post-import declarations, state properties, and cross-mod recipe fixups
//! for Create Aeronautics (`simulated`, `aeronautics`, `offroad`) in Tachyon.
//!
//! `horizon-port-pack` skips blocks whose Forge/NeoForge state properties do not
//! match a vanilla template 1:1 (such as `adjustable_burner`, `physics_assembler`,
//! `steering_wheel`, `propeller_bearing`, `wheel_mount`, and portable engines) as
//! well as recipes with NeoForge conditions or 1.20/1.21 format quirks. This
//! module writes clean `horizon-mod-package` block/item declarations and upgrades
//! crafting recipes automatically after JAR import and during startup refresh.

#[path = "aeronautics_items.rs"]
mod aeronautics_items;
#[path = "aeronautics_sounds.rs"]
mod aeronautics_sounds;

use horizon_client::tachyon_native_mods::{attachment_boxes, shapes};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

pub const VERSION: &str = "29";
const RESOURCE_STAMP: &str = ".tachyon-aero-resources";
const STAMP: &str = ".tachyon-aero-fix";

const DYES: &[&str] = &[
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

const FACING_4: &[&str] = &["north", "south", "west", "east"];
const FACING_6: &[&str] = &["down", "up", "north", "south", "west", "east"];
const AXIS_3: &[&str] = &["x", "y", "z"];
const AXIS_XZ: &[&str] = &["x", "z"];
const FACES_3: &[&str] = &["floor", "wall", "ceiling"];
const NAMEPLATE_POS: &[&str] = &["single", "left", "middle", "right"];
// The multipart file names only the sections with a cap. The uncapped
// middle still has a distinct state and a narrower selection shape.
const AUGER_SECTION: &[&str] = &["single", "front", "end", "middle"];

enum PropDef {
    Bool(&'static str, &'static str),
    Enum(&'static str, &'static [&'static str], &'static str),
}

struct BlockSpec<'a> {
    name: &'a str,
    hardness: f64,
    sounds: &'a str,
    occludes: bool,
    props: Vec<PropDef>,
}

impl<'a> BlockSpec<'a> {
    fn new(
        name: &'a str,
        hardness: f64,
        sounds: &'a str,
        occludes: bool,
        props: Vec<PropDef>,
    ) -> Self {
        Self {
            name,
            hardness,
            sounds,
            occludes,
            props,
        }
    }
}

/// Returns `true` if `mod_id` is one of the Create Aeronautics bundle mods.
pub fn is_aeronautics_mod(mod_id: &str) -> bool {
    matches!(mod_id, "simulated" | "aeronautics" | "offroad")
}

fn read_json(path: &Path) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    fs::write(path, format!("{text}\n")).map_err(|e| format!("{}: {e}", path.display()))
}

// Enumerate only shape-relevant state, in the same order as the selector.
// A missing state key is an importer bug, never a reason to emit a full cube.
fn shape_table(id: &str, spec: &BlockSpec<'_>, keys: &[&str], collision: bool) -> Value {
    let mut states = vec![(Vec::<&str>::new(), Vec::<String>::new())];
    for key in keys {
        let values = spec
            .props
            .iter()
            .find_map(|prop| match prop {
                PropDef::Enum(name, values, _) if name == key => Some(*values),
                PropDef::Bool(name, _) if name == key => Some(&["false", "true"][..]),
                _ => None,
            })
            .expect("shape selector must be declared");
        let mut next = Vec::new();
        for (selector, fields) in states {
            for value in values {
                let mut variant = (selector.clone(), fields.clone());
                variant.0.push(value);
                variant.1.push(format!("{key}={value}"));
                next.push(variant);
            }
        }
        states = next;
    }
    let mut variants = Map::new();
    for (selector, fields) in states {
        let bounds = shapes::block_boxes(id, &fields.join(","), collision)
            .expect("shape selector must have bounds");
        if keys.is_empty() {
            return json!({"default":bounds});
        }
        variants.insert(selector.join(","), json!(bounds));
    }
    json!({"properties":keys, "values":variants})
}

fn build_block_decl(mod_id: &str, spec: &BlockSpec<'_>) -> Value {
    let mut state_properties = Map::new();
    let mut default_state = Map::new();
    for p in &spec.props {
        match p {
            PropDef::Bool(k, def) => {
                state_properties.insert((*k).to_owned(), json!({"type": "boolean"}));
                default_state.insert((*k).to_owned(), json!(*def));
            }
            PropDef::Enum(k, vals, def) => {
                state_properties.insert((*k).to_owned(), json!({"type": "enum", "values": vals}));
                default_state.insert((*k).to_owned(), json!(*def));
            }
        }
    }

    let mut obj = Map::new();
    // Base template has zero built-in state properties so explicit state_properties never collide.
    obj.insert("template".to_owned(), json!("minecraft:polished_andesite"));
    obj.insert(
        "properties".to_owned(),
        json!({
            "hardness": spec.hardness,
            "sounds": spec.sounds,
            "occludes": spec.occludes,
        }),
    );
    if !state_properties.is_empty() {
        obj.insert(
            "state_properties".to_owned(),
            Value::Object(state_properties),
        );
        obj.insert("default_state".to_owned(), Value::Object(default_state));
    }
    if mod_id == "aeronautics" && matches!(spec.name, "levitite" | "pearlescent_levitite") {
        let color = if spec.name == "levitite" {
            9_424_022
        } else {
            15_521_489
        };
        obj.insert(
            "components".into(),
            json!({"aeronautics:levitating":{
                "drag_fraction":0.93,
                "particle":{"type":"aeronautics:levitite_sparkle","color":color}
            }}),
        );
    }
    if spec.name == "adjustable_burner" {
        // As in HotAirBurnerBlock, a player can touch the hot upper surface.
        obj.insert(
            "collision_context_shapes".into(),
            json!({"player":{"default":[
                [0.,0.,0.,1.,0.5,1.],[0.1875,0.5,0.1875,0.8125,15.99/16.,0.8125]
            ]}}),
        );
    }
    if spec.name == "paired_docking_connector" {
        // Piston heads are created and removed by their base, never given to players.
        obj.insert("item".into(), json!(false));
    }
    if matches!(
        spec.name,
        "spring" | "torsion_spring" | "rope_winch" | "rope_connector" | "redstone_inductor"
    ) {
        let (properties, variants): (&[&str], &[&str]) = match spec.name {
            "spring" => (&["facing", "size"], &["small", "medium", "large"]),
            "torsion_spring" | "redstone_inductor" => (&["facing"], &[""]),
            _ => (&["facing", "axis_along_first"], &["false", "true"]),
        };
        let mut values = Map::new();
        let faces = if spec.name == "redstone_inductor" {
            FACING_4
        } else {
            FACING_6
        };
        for &face in faces {
            for &variant in variants {
                let key = if variant.is_empty() {
                    face.to_owned()
                } else {
                    format!("{face},{variant}")
                };
                let boxes = attachment_boxes(spec.name, face, variant, variant == "true")
                    .expect("known Simulated attachment state");
                values.insert(key, json!(boxes));
            }
        }
        obj.insert(
            "shapes".into(),
            json!({"properties": properties, "values": values}),
        );
    }
    if spec.name.ends_with("_symmetric_sail") {
        obj.insert(
            "shapes".into(),
            json!({"property": "axis", "values": {
                "x": [[0.375,0,0,0.625,1,1]],
                "y": [[0,0.375,0,1,0.625,1]],
                "z": [[0,0,0.375,1,1,0.625]]
            }}),
        );
    }
    if let Some(keys) = shapes::shape_properties(spec.name) {
        let id = format!("{mod_id}:{}", spec.name);
        let outline = shape_table(&id, spec, keys, false);
        let collision = shape_table(&id, spec, keys, true);
        if collision != outline {
            obj.insert("collision_shapes".into(), collision);
        }
        obj.insert("shapes".into(), outline);
    }
    Value::Object(obj)
}

fn aeronautics_specs() -> Vec<BlockSpec<'static>> {
    let mut out = vec![
        BlockSpec::new(
            "adjustable_burner",
            3.0,
            "minecraft:netherite_block",
            false,
            vec![
                PropDef::Bool("powered", "false"),
                PropDef::Enum("variant", &["fire", "soulful"], "fire"),
            ],
        ),
        BlockSpec::new(
            "andesite_propeller",
            2.0,
            "minecraft:stone",
            false,
            vec![
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Bool("reversed", "false"),
            ],
        ),
        BlockSpec::new(
            "wooden_propeller",
            1.5,
            "minecraft:oak_planks",
            false,
            vec![
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Bool("reversed", "false"),
            ],
        ),
        BlockSpec::new(
            "smart_propeller",
            2.5,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("axis", AXIS_XZ, "z"),
                PropDef::Bool("side", "false"),
                PropDef::Bool("ceiling", "false"),
                PropDef::Bool("reversed", "false"),
            ],
        ),
        BlockSpec::new(
            "propeller_bearing",
            2.5,
            "minecraft:copper_block",
            false,
            vec![PropDef::Enum("facing", FACING_6, "north")],
        ),
        BlockSpec::new(
            "gyroscopic_propeller_bearing",
            3.0,
            "minecraft:gold_block",
            false,
            vec![PropDef::Enum("facing", FACING_6, "north")],
        ),
        BlockSpec::new(
            "steam_vent",
            2.5,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_4, "north"),
                PropDef::Bool("powered", "false"),
                PropDef::Enum("variant", &["gold", "iron"], "iron"),
                PropDef::Bool("waterlogged", "false"),
            ],
        ),
        BlockSpec::new(
            "mounted_potato_cannon",
            2.0,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Bool("axis_along_first", "false"),
                PropDef::Bool("blocked", "false"),
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new("levitite", 2.0, "minecraft:amethyst_block", false, vec![]),
        BlockSpec::new(
            "pearlescent_levitite",
            2.0,
            "minecraft:amethyst_block",
            false,
            vec![],
        ),
    ];

    for dye in DYES {
        let env: &'static str = Box::leak(format!("{dye}_envelope").into_boxed_str());
        let shaft: &'static str =
            Box::leak(format!("{dye}_envelope_encased_shaft").into_boxed_str());
        out.push(BlockSpec::new(
            env,
            0.8,
            "minecraft:white_wool",
            false,
            vec![],
        ));
        out.push(BlockSpec::new(
            shaft,
            1.5,
            "minecraft:oak_planks",
            true,
            vec![PropDef::Enum("axis", AXIS_3, "y")],
        ));
    }
    out
}

fn simulated_specs() -> Vec<BlockSpec<'static>> {
    let mut out = vec![
        BlockSpec::new(
            "physics_assembler",
            3.0,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("face", FACES_3, "floor"),
                PropDef::Enum("facing", FACING_4, "north"),
            ],
        ),
        BlockSpec::new(
            "steering_wheel",
            2.0,
            "minecraft:oak_planks",
            false,
            vec![
                PropDef::Enum("facing", FACING_4, "north"),
                PropDef::Bool("on_floor", "true"),
                PropDef::Bool("waterlogged", "false"),
            ],
        ),
        BlockSpec::new(
            "throttle_lever",
            1.5,
            "minecraft:oak_planks",
            false,
            vec![
                PropDef::Enum("face", FACES_3, "floor"),
                PropDef::Enum("facing", FACING_4, "north"),
                PropDef::Bool("inverted", "false"),
            ],
        ),
        BlockSpec::new(
            "altitude_sensor",
            2.0,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("dial", &["linear", "radial"], "linear"),
                PropDef::Enum("face", FACES_3, "floor"),
                PropDef::Enum("facing", FACING_4, "north"),
            ],
        ),
        BlockSpec::new(
            "velocity_sensor",
            2.0,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Bool("axis_along_first", "false"),
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Enum("powered", &["0", "1", "2"], "0"),
            ],
        ),
        BlockSpec::new(
            "swivel_bearing",
            2.5,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Bool("assembled", "false"),
                PropDef::Enum("facing", FACING_6, "up"),
                // Simulated has no native block entity here. The base owns the setting
                // across world saves, chunk updates and both directions of transfer.
                PropDef::Enum(
                    "locking",
                    &[
                        "always_locked",
                        "locked_default",
                        "unlocked_default",
                        "always_unlocked",
                    ],
                    "locked_default",
                ),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new(
            "swivel_bearing_link_block",
            2.0,
            "minecraft:stone",
            false,
            vec![PropDef::Enum("facing", FACING_6, "up")],
        ),
        BlockSpec::new(
            "docking_connector",
            2.5,
            "minecraft:iron_block",
            false,
            vec![
                PropDef::Bool("extended", "false"),
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new(
            "paired_docking_connector",
            2.5,
            "minecraft:iron_block",
            false,
            vec![PropDef::Enum("facing", FACING_6, "south")],
        ),
        BlockSpec::new(
            "analog_transmission",
            2.0,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("axis", AXIS_3, "z"),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new(
            "gimbal_sensor",
            2.0,
            "minecraft:copper_block",
            false,
            vec![PropDef::Enum("axis", AXIS_XZ, "z")],
        ),
        BlockSpec::new(
            "directional_linked_receiver",
            1.5,
            "minecraft:oak_planks",
            false,
            vec![
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new(
            "modulating_linked_receiver",
            1.5,
            "minecraft:oak_planks",
            false,
            vec![
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new(
            "redstone_magnet",
            2.5,
            "minecraft:iron_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new(
            "torsion_spring",
            2.0,
            "minecraft:iron_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new(
            "spring",
            2.0,
            "minecraft:iron_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Enum("size", &["small", "medium", "large"], "medium"),
            ],
        ),
        BlockSpec::new(
            "laser_pointer",
            2.0,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_6, "north"),
                PropDef::Bool("inverted", "false"),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new(
            "laser_sensor",
            2.0,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_4, "north"),
                PropDef::Bool("powered", "false"),
                PropDef::Enum("target", FACES_3, "wall"),
            ],
        ),
        BlockSpec::new(
            "optical_sensor",
            2.0,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_4, "north"),
                PropDef::Bool("powered", "false"),
                PropDef::Enum("target", FACES_3, "wall"),
            ],
        ),
        BlockSpec::new(
            "redstone_inductor",
            1.5,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_4, "north"),
                PropDef::Bool("inverted", "false"),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new(
            "linked_typewriter",
            2.0,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_4, "north"),
                PropDef::Bool("powered", "false"),
            ],
        ),
        BlockSpec::new(
            "merging_glue",
            1.0,
            "minecraft:slime_block",
            false,
            vec![PropDef::Enum("facing", FACING_6, "north")],
        ),
        BlockSpec::new(
            "navigation_table",
            2.0,
            "minecraft:oak_planks",
            false,
            vec![PropDef::Enum("facing", FACING_6, "north")],
        ),
        BlockSpec::new(
            "rope_connector",
            1.5,
            "minecraft:oak_planks",
            false,
            vec![
                PropDef::Bool("axis_along_first", "false"),
                PropDef::Enum("facing", FACING_6, "north"),
            ],
        ),
        BlockSpec::new(
            "rope_winch",
            2.0,
            "minecraft:oak_planks",
            false,
            vec![
                PropDef::Bool("axis_along_first", "false"),
                PropDef::Enum("facing", FACING_6, "north"),
            ],
        ),
        BlockSpec::new(
            "copper_handle",
            1.5,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Bool("axis_along_first", "false"),
                PropDef::Enum("facing", FACING_6, "north"),
            ],
        ),
        BlockSpec::new(
            "iron_handle",
            2.0,
            "minecraft:iron_block",
            false,
            vec![
                PropDef::Bool("axis_along_first", "false"),
                PropDef::Enum("facing", FACING_6, "north"),
            ],
        ),
    ];

    for dye in DYES {
        let engine: &'static str = Box::leak(format!("{dye}_portable_engine").into_boxed_str());
        let sail: &'static str = Box::leak(format!("{dye}_symmetric_sail").into_boxed_str());
        let handle: &'static str = Box::leak(format!("{dye}_handle").into_boxed_str());
        let plate: &'static str = Box::leak(format!("{dye}_nameplate").into_boxed_str());
        out.push(BlockSpec::new(
            engine,
            3.0,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_4, "north"),
                PropDef::Bool("lit", "false"),
            ],
        ));
        out.push(BlockSpec::new(
            sail,
            0.8,
            "minecraft:white_wool",
            false,
            vec![PropDef::Enum("axis", AXIS_3, "y")],
        ));
        out.push(BlockSpec::new(
            handle,
            1.5,
            "minecraft:oak_planks",
            false,
            vec![
                PropDef::Bool("axis_along_first", "false"),
                PropDef::Enum("facing", FACING_6, "north"),
            ],
        ));
        out.push(BlockSpec::new(
            plate,
            1.5,
            "minecraft:copper_block",
            false,
            vec![
                PropDef::Enum("facing", FACING_4, "north"),
                PropDef::Enum("position", NAMEPLATE_POS, "single"),
            ],
        ));
    }

    out.push(BlockSpec::new(
        "auger_cog",
        2.0,
        "minecraft:polished_andesite",
        false,
        vec![
            PropDef::Enum("axis", AXIS_3, "y"),
            PropDef::Bool("encased", "false"),
            PropDef::Enum("section", AUGER_SECTION, "single"),
        ],
    ));
    out.push(BlockSpec::new(
        "auger_shaft",
        2.0,
        "minecraft:polished_andesite",
        false,
        vec![
            PropDef::Enum("axis", AXIS_3, "y"),
            PropDef::Bool("encased", "false"),
            PropDef::Enum("section", AUGER_SECTION, "single"),
            PropDef::Bool("down", "false"),
            PropDef::Bool("east", "false"),
            PropDef::Bool("north", "false"),
            PropDef::Bool("south", "false"),
            PropDef::Bool("up", "false"),
            PropDef::Bool("west", "false"),
        ],
    ));
    out.push(BlockSpec::new(
        "directional_gearshift",
        2.5,
        "minecraft:polished_andesite",
        false,
        vec![
            PropDef::Bool("axis_along_first", "false"),
            PropDef::Enum("facing", FACING_6, "north"),
            PropDef::Bool("left_powered", "false"),
            PropDef::Bool("right_powered", "false"),
        ],
    ));
    out.push(BlockSpec::new(
        "redstone_accumulator",
        1.5,
        "minecraft:stone",
        false,
        vec![
            PropDef::Enum("facing", FACING_4, "north"),
            PropDef::Bool("inverted", "false"),
            PropDef::Bool("powered", "false"),
            PropDef::Bool("powering", "false"),
            PropDef::Bool("side_powered", "false"),
        ],
    ));
    out
}

fn offroad_specs() -> Vec<BlockSpec<'static>> {
    vec![
        BlockSpec::new(
            "wheel_mount",
            3.0,
            "minecraft:iron_block",
            false,
            vec![PropDef::Enum("facing", FACING_4, "north")],
        ),
        BlockSpec::new(
            "borehead_bearing",
            3.0,
            "minecraft:iron_block",
            false,
            vec![
                PropDef::Bool("axis_along_first", "false"),
                PropDef::Enum("facing", FACING_6, "north"),
            ],
        ),
        BlockSpec::new(
            "rockcutting_wheel",
            3.5,
            "minecraft:iron_block",
            false,
            vec![
                PropDef::Bool("axis_along_first", "false"),
                PropDef::Enum("facing", FACING_6, "north"),
            ],
        ),
    ]
}

fn extra_items(mod_id: &str) -> &'static [&'static str] {
    match mod_id {
        "offroad" => &["small_tire", "tire", "large_tire", "monstrous_tire"],
        "simulated" => &[
            "contraption_diagram",
            "creative_physics_staff",
            "engine_assembly",
            "gyroscopic_mechanism",
            "honey_glue",
            "incomplete_engine_assembly",
            "incomplete_gyroscopic_mechanism",
            "plunger_launcher",
            "rope_coupling",
        ],
        _ => &[],
    }
}

/// Removes foreign mod namespaces (`create`, etc.) that `horizon-port-pack`
/// carried over and declared in `horizon-mod.toml`, which would otherwise clash
/// with the standalone `create` mod and cause Horizon to skip loading the mod.
fn strip_foreign_namespaces(mod_id: &str, dir: &Path) -> Result<(), String> {
    for root in ["data", "assets"] {
        let base = dir.join(root);
        let Ok(entries) = fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(ns) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if ns != mod_id && !matches!(ns.as_str(), "minecraft" | "c" | "horizon") {
                fs::remove_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
    }

    let manifest_path = dir.join("horizon-mod.toml");
    let Ok(toml_text) = fs::read_to_string(&manifest_path) else {
        return Ok(());
    };
    let mut changed = false;
    let mut out_lines = Vec::new();
    for line in toml_text.lines() {
        let trimmed = line.trim();
        if let Some(rhs) = trimmed
            .strip_prefix("namespaces")
            .and_then(|s| s.trim_start().strip_prefix('='))
        {
            let kept: Vec<String> = rhs
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .filter_map(|part| {
                    let s = part.trim().trim_matches('"').trim_matches('\'');
                    (!s.is_empty()
                        && !matches!(s, "create" | "aeronautics" | "simulated" | "offroad"))
                    .then(|| format!("\"{s}\""))
                })
                .collect();
            changed = true;
            if !kept.is_empty() {
                out_lines.push(format!("namespaces = [{}]", kept.join(", ")));
            }
            continue;
        }
        out_lines.push(line.to_owned());
    }
    if changed {
        let mut updated = out_lines.join("\n");
        if toml_text.ends_with('\n') && !updated.ends_with('\n') {
            updated.push('\n');
        }
        fs::write(&manifest_path, updated)
            .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    }
    Ok(())
}

/// Removes stray nested subdirectories that `horizon-port-pack` extracted into
/// `data/<mod_id>/horizon/{item,block}/` (e.g. `creative_physics_staff/`, `tire/`).
fn remove_nested_horizon_dirs(dir: &Path, mod_id: &str) {
    for kind in ["item", "block"] {
        let base = dir.join(format!("data/{mod_id}/horizon/{kind}"));
        let Ok(entries) = fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let _ = fs::remove_dir_all(path);
            }
        }
    }
}

/// Ensures every key block, state property, and pure item declaration in
/// `dir` (`horizon-mods/<mod_id>`) is valid for `horizon-mod-package`.
pub fn fix(mod_id: &str, dir: &Path) -> Result<(), String> {
    let specs = match mod_id {
        "aeronautics" => aeronautics_specs(),
        "simulated" => simulated_specs(),
        "offroad" => offroad_specs(),
        _ => return Ok(()),
    };

    strip_foreign_namespaces(mod_id, dir)?;
    remove_nested_horizon_dirs(dir, mod_id);

    let block_dir = dir.join(format!("data/{mod_id}/horizon/block"));
    let item_dir = dir.join(format!("data/{mod_id}/horizon/item"));
    let mut placement: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for spec in &specs {
        // A native block part can subscribe to an empty tag before the
        // optional pack is installed. Keep each block in exactly one group.
        if !spec.name.ends_with("_symmetric_sail") && spec.name != "paired_docking_connector" {
            let dual = spec
                .props
                .iter()
                .any(|p| matches!(p, PropDef::Bool("axis_along_first", _)));
            let group = spec.props.iter().find_map(|p| match p {
                PropDef::Enum("facing", v, _) if *v == FACING_6 => {
                    Some(if dual { "directional_axis" } else { "facing" })
                }
                PropDef::Enum("facing", v, _) if *v == FACING_4 => Some("horizontal"),
                PropDef::Enum("axis", v, _) if *v == AXIS_3 => Some("axis"),
                PropDef::Enum("axis", v, _) if *v == AXIS_XZ => Some("horizontal_axis"),
                _ => None,
            });
            if let Some(group) = group {
                placement
                    .entry(group)
                    .or_default()
                    .push(format!("{mod_id}:{}", spec.name));
            }
        }
        if mod_id == "simulated" && spec.name.ends_with("_symmetric_sail") {
            // Keep the placement hook independent of which gameplay tags the user's
            // pack exports. Generic axis placement would follow the hit face and
            // lose the canvas plane selected by the bearing or the player's view.
            placement
                .entry("sail")
                .or_default()
                .push(format!("{mod_id}:{}", spec.name));
            // Keep legacy coloured items readable. Mining any colour yields white canvas.
            let path = dir.join(format!(
                "data/simulated/loot_table/blocks/{}.json",
                spec.name
            ));
            if read_json(&path).is_none_or(|loot| {
                loot["pools"][0]["entries"][0]["name"] != "simulated:white_symmetric_sail"
            }) {
                write_json(
                    &path,
                    &json!({
                        "type":"minecraft:block",
                        "pools":[{"rolls":1,"conditions":[{"condition":"minecraft:survives_explosion"}],
                            "entries":[{"type":"minecraft:item","name":"simulated:white_symmetric_sail"}]}],
                        "random_sequence":format!("simulated:blocks/{}",spec.name)
                    }),
                )?;
            }
        }
        let block_file = block_dir.join(format!("{}.json", spec.name));
        write_json(&block_file, &build_block_decl(mod_id, spec))?;
        // Remove any stale item file whose block declaration now supplies `item: true`.
        let colliding_item = item_dir.join(format!("{}.json", spec.name));
        if colliding_item.is_file() {
            let _ = fs::remove_file(&colliding_item);
        }
    }

    // The native placement hooks subscribe to all five groups in every pack.
    // Some namespaces have no blocks with a particular orientation.
    for group in [
        "facing",
        "horizontal",
        "axis",
        "horizontal_axis",
        "directional_axis",
    ] {
        placement.entry(group).or_default();
    }
    for (group, values) in placement {
        let path = dir.join(format!(
            "data/{mod_id}/tags/block/tachyon_placement/{group}.json"
        ));
        write_json(&path, &json!({"replace": false, "values": values}))?;
    }

    if mod_id == "simulated" {
        // Vanilla crafting resolves nested tags before Create's processing
        // fallbacks. Both the optical sensor and laser lenses need this entry,
        // including when refreshing an installation without the original jar.
        let amethyst = dir.join("data/c/tags/item/gems/amethyst.json");
        if !amethyst.is_file() {
            write_json(&amethyst, &json!({"values": ["minecraft:amethyst_shard"]}))?;
        }
        write_json(
            &dir.join("data/simulated/tags/block/docking_connectors.json"),
            &json!({"replace": false, "values": ["simulated:docking_connector", "simulated:paired_docking_connector"]}),
        )?;
        write_json(
            &dir.join("data/simulated/tags/block/swivel_bearings.json"),
            &json!({"replace": false, "values": ["simulated:swivel_bearing"]}),
        )?;
    }

    if mod_id == "aeronautics" {
        aeronautics_items::declare(dir)?;
    }
    for item in extra_items(mod_id) {
        let item_file = item_dir.join(format!("{item}.json"));
        if mod_id == "simulated" && *item == "plunger_launcher" {
            // Replace the generic stackable item left by earlier imports as well.
            write_json(
                &item_file,
                &json!({
                    "template": "minecraft:stick", "max_stack_size": 1,
                    "components": {"minecraft:max_damage": 100, "minecraft:damage": 0}
                }),
            )?;
        } else if !item_file.is_file() {
            write_json(&item_file, &json!({"template": "minecraft:stick"}))?;
        }
    }

    fix_models(mod_id, dir)?;

    let _ = fs::create_dir_all(dir);
    fs::write(dir.join(STAMP), VERSION).map_err(|e| format!("{}: {e}", dir.join(STAMP).display()))
}

fn model_path(dir: &Path, mod_id: &str, rel: &str) -> std::path::PathBuf {
    dir.join(format!("assets/{mod_id}/models/{rel}.json"))
}

fn rewrite_face_textures(obj: &mut Map<String, Value>, prefix: &str) {
    if let Some(key) = obj
        .get("texture")
        .and_then(Value::as_str)
        .and_then(|tex| tex.strip_prefix('#'))
        .map(str::to_owned)
    {
        obj.insert("texture".into(), json!(format!("#{prefix}{key}")));
    }
}

struct ObjRestoreSpec {
    rel_json: &'static str,
    model_loc: &'static str,
    parent: &'static str,
    textures: &'static [(&'static str, &'static str)],
    display_json: &'static str,
}

fn obj_specs_for(mod_id: &str) -> &'static [ObjRestoreSpec] {
    match mod_id {
        "offroad" => &[
            ObjRestoreSpec {
                rel_json: "block/rockcutting_wheel/wheel",
                model_loc: "offroad:models/block/rockcutting_wheel/rockcutting_wheel.obj",
                parent: "block/block",
                textures: &[("wheel", "offroad:block/rockcutting_wheel")],
                display_json: "{}",
            },
            ObjRestoreSpec {
                rel_json: "block/rockcutting_wheel/item",
                model_loc: "offroad:models/block/rockcutting_wheel/item.obj",
                parent: "block/block",
                textures: &[
                    ("wheel", "offroad:block/rockcutting_wheel"),
                    ("base", "offroad:block/rockcutting_base"),
                ],
                display_json: r#"{"thirdperson_righthand":{"rotation":[75,45,0],"translation":[3.5,2.5,0],"scale":[0.35,0.35,0.35]},"thirdperson_lefthand":{"rotation":[75,45,0],"translation":[0,-1.5,0],"scale":[0.35,0.35,0.35]},"firstperson_righthand":{"rotation":[0,45,0],"translation":[4,0,0],"scale":[0.3,0.3,0.3]},"firstperson_lefthand":{"rotation":[0,45,0],"translation":[0,0,4],"scale":[0.3,0.3,0.3]},"ground":{"translation":[2,3,2],"scale":[0.25,0.25,0.25]},"gui":{"rotation":[30,-135,0],"translation":[-5.25,-2,0],"scale":[0.45,0.45,0.45]},"head":{"translation":[6,-3.75,4.25],"scale":[0.75,0.75,0.75]},"fixed":{"translation":[4,-2,4],"scale":[0.5,0.5,0.5]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "item/small_tire/small_tire",
                model_loc: "offroad:models/item/small_tire/block.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("tire_0", "offroad:block/tire/tire_0"),
                    ("particle", "offroad:block/custom_break_particles/wheel"),
                ],
                display_json: r#"{"gui":{"rotation":[30,135,90],"translation":[0,0,0],"scale":[0.4,0.4,0.4]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.45,0.45,0.45]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "item/small_tire/item",
                model_loc: "offroad:models/item/small_tire/item.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("tire_0", "offroad:block/tire/tire_0"),
                    ("particle", "offroad:block/custom_break_particles/wheel"),
                ],
                display_json: r#"{"thirdperson_righthand":{"rotation":[75,45,0],"translation":[0,2.5,0],"scale":[0.375,0.375,0.375]},"thirdperson_lefthand":{"rotation":[75,45,0],"translation":[0,2.5,0],"scale":[0.375,0.375,0.375]},"firstperson_righthand":{"rotation":[0,45,0],"scale":[0.4,0.4,0.4]},"firstperson_lefthand":{"rotation":[0,225,0],"scale":[0.4,0.4,0.4]},"ground":{"translation":[0,3,0],"scale":[0.25,0.25,0.25]},"gui":{"rotation":[30,225,0],"translation":[0,0,0],"scale":[0.5,0.5,0.5]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.6,0.6,0.6]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "item/tire/tire",
                model_loc: "offroad:models/item/tire/block.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("tire_0", "offroad:block/tire/tire_0"),
                    ("particle", "offroad:block/custom_break_particles/wheel"),
                ],
                display_json: r#"{"gui":{"rotation":[30,135,90],"translation":[0,0,0],"scale":[0.4,0.4,0.4]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.45,0.45,0.45]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "item/tire/item",
                model_loc: "offroad:models/item/tire/item.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("tire_0", "offroad:block/tire/tire_0"),
                    ("particle", "offroad:block/custom_break_particles/wheel"),
                ],
                display_json: r#"{"thirdperson_righthand":{"rotation":[75,45,0],"translation":[0,2.5,0],"scale":[0.375,0.375,0.375]},"thirdperson_lefthand":{"rotation":[75,45,0],"translation":[0,2.5,0],"scale":[0.375,0.375,0.375]},"firstperson_righthand":{"rotation":[0,45,0],"scale":[0.4,0.4,0.4]},"firstperson_lefthand":{"rotation":[0,225,0],"scale":[0.4,0.4,0.4]},"ground":{"translation":[0,3,0],"scale":[0.25,0.25,0.25]},"gui":{"rotation":[30,225,0],"translation":[0,0,0],"scale":[0.45,0.45,0.45]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.6,0.6,0.6]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "item/large_tire/large_tire",
                model_loc: "offroad:models/item/large_tire/block.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("tire_0", "offroad:block/tire/tire_0"),
                    ("particle", "offroad:block/custom_break_particles/wheel"),
                ],
                display_json: r#"{"gui":{"rotation":[30,135,90],"translation":[0,0,0],"scale":[0.4,0.4,0.4]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.45,0.45,0.45]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "item/large_tire/item",
                model_loc: "offroad:models/item/large_tire/item.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("tire_0", "offroad:block/tire/tire_0"),
                    ("particle", "offroad:block/custom_break_particles/wheel"),
                ],
                display_json: r#"{"thirdperson_righthand":{"rotation":[75,45,0],"translation":[0,2.5,0],"scale":[0.35,0.35,0.35]},"thirdperson_lefthand":{"rotation":[75,45,0],"translation":[0,2.5,0],"scale":[0.325,0.325,0.325]},"firstperson_righthand":{"rotation":[0,45,0],"scale":[0.4,0.4,0.4]},"firstperson_lefthand":{"rotation":[0,225,0],"scale":[0.4,0.4,0.4]},"ground":{"translation":[0,3,0],"scale":[0.25,0.25,0.25]},"gui":{"rotation":[30,225,0],"translation":[0,0,0],"scale":[0.4,0.4,0.4]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.6,0.6,0.6]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "item/monstrous_tire/monstrous_tire",
                model_loc: "offroad:models/item/monstrous_tire/block.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("tire_0", "offroad:block/tire/tire_0"),
                    ("tire_1", "offroad:block/tire/tire_1"),
                    ("particle", "offroad:block/custom_break_particles/wheel"),
                ],
                display_json: r#"{"gui":{"rotation":[30,135,90],"translation":[0,0,0],"scale":[0.4,0.4,0.4]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.45,0.45,0.45]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "item/monstrous_tire/item",
                model_loc: "offroad:models/item/monstrous_tire/item.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("tire_0", "offroad:block/tire/tire_0"),
                    ("tire_1", "offroad:block/tire/tire_1"),
                    ("particle", "offroad:block/custom_break_particles/wheel"),
                ],
                display_json: r#"{"thirdperson_righthand":{"rotation":[75,45,0],"translation":[0,2.5,0],"scale":[0.2,0.2,0.2]},"thirdperson_lefthand":{"rotation":[75,45,0],"translation":[0,2.5,0],"scale":[0.2,0.2,0.2]},"firstperson_righthand":{"rotation":[0,45,0],"scale":[0.4,0.4,0.4]},"firstperson_lefthand":{"rotation":[0,225,0],"scale":[0.4,0.4,0.4]},"ground":{"translation":[0,3,0],"scale":[0.25,0.25,0.25]},"gui":{"rotation":[30,225,0],"translation":[0,0,0],"scale":[0.3,0.3,0.3]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.6,0.6,0.6]}}"#,
            },
        ],
        "simulated" => &[
            ObjRestoreSpec {
                rel_json: "block/mecanum_wheel/block",
                model_loc: "simulated:models/block/mecanum_wheel/block.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("mecanum_wheel", "simulated:block/mecanum_wheel"),
                    ("particle", "create:block/dark_metal_block"),
                ],
                display_json: "{}",
            },
            ObjRestoreSpec {
                rel_json: "block/mecanum_wheel/block_flipped",
                model_loc: "simulated:models/block/mecanum_wheel/block_flipped.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("mecanum_wheel", "simulated:block/mecanum_wheel"),
                    ("particle", "create:block/dark_metal_block"),
                ],
                display_json: "{}",
            },
            ObjRestoreSpec {
                rel_json: "block/mecanum_wheel/item",
                model_loc: "simulated:models/block/mecanum_wheel/item.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("mecanum_wheel", "simulated:block/mecanum_wheel"),
                    ("particle", "create:block/dark_metal_block"),
                ],
                display_json: r#"{"gui":{"rotation":[30,225,0],"translation":[0,0,0],"scale":[0.4,0.4,0.4]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.45,0.45,0.45]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "block/plunger_wheel/block",
                model_loc: "simulated:models/block/plunger_wheel/block.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("plunger_wheel", "simulated:block/plunger_wheel"),
                    ("particle", "simulated:block/plunger_wheel"),
                ],
                display_json: r#"{"gui":{"rotation":[30,135,90],"translation":[0,0,0],"scale":[0.4,0.4,0.4]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.45,0.45,0.45]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "block/plunger_wheel/item",
                model_loc: "simulated:models/block/plunger_wheel/item.obj",
                parent: "block/block",
                textures: &[
                    ("axis", "create:block/axis"),
                    ("axis_top", "create:block/axis_top"),
                    ("plunger_wheel", "simulated:block/plunger_wheel"),
                    ("particle", "simulated:block/plunger_wheel"),
                ],
                display_json: r#"{"gui":{"rotation":[30,225,0],"translation":[0,0,0],"scale":[0.4,0.4,0.4]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.45,0.45,0.45]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "block/steering_wheel/wheel",
                model_loc: "simulated:models/block/steering_wheel/wheel.obj",
                parent: "block/block",
                textures: &[
                    ("steering_wheel", "simulated:block/steering_wheel"),
                    ("planks", "block/oak_planks"),
                    ("particle", "create:block/andesite_casing"),
                ],
                display_json: r#"{"gui":{"rotation":[30,135,90],"translation":[0,0,0],"scale":[0.4,0.4,0.4]},"fixed":{"rotation":[90,0,0],"translation":[0,0,0],"scale":[0.45,0.45,0.45]}}"#,
            },
            ObjRestoreSpec {
                rel_json: "block/steering_wheel/item",
                model_loc: "simulated:models/block/steering_wheel/item.obj",
                parent: "block/block",
                textures: &[
                    ("steering_wheel", "simulated:block/steering_wheel"),
                    ("spruce_planks", "block/spruce_planks"),
                    ("particle", "create:block/andesite_casing"),
                ],
                display_json: r#"{"thirdperson_righthand":{"rotation":[75,45,0],"translation":[3.5,2.5,0],"scale":[0.375,0.375,0.375]},"thirdperson_lefthand":{"rotation":[75,45,0],"translation":[0,-1.5,0],"scale":[0.375,0.375,0.375]},"firstperson_righthand":{"rotation":[0,45,0],"translation":[4,0,0],"scale":[0.4,0.4,0.4]},"firstperson_lefthand":{"rotation":[0,45,0],"translation":[0,0,4],"scale":[0.4,0.4,0.4]},"ground":{"translation":[2,3,2],"scale":[0.25,0.25,0.25]},"gui":{"rotation":[30,-135,0],"translation":[-8,-1,0],"scale":[0.625,0.625,0.625]},"head":{"translation":[6,-3.75,4.25],"scale":[0.75,0.75,0.75]},"fixed":{"translation":[4,-2,4],"scale":[0.5,0.5,0.5]}}"#,
            },
        ],
        _ => &[],
    }
}

/// Restores native `neoforge:obj` model files (which `horizon-assets` bakes directly with `.obj`/`.mtl`)
/// if a previous port version replaced them or if an offroad tire points at `block/air`.
fn restore_obj_models(mod_id: &str, dir: &Path) -> Result<(), String> {
    for spec in obj_specs_for(mod_id) {
        let json_path = model_path(dir, mod_id, spec.rel_json);
        let obj_rel = spec.model_loc.split(':').nth(1).unwrap_or("");
        let obj_disk = dir.join(format!("assets/{mod_id}/{obj_rel}"));
        if !json_path.is_file() || !obj_disk.is_file() {
            continue;
        }
        let Some(existing) = read_json(&json_path) else {
            continue;
        };
        let needs_restore = existing.get("loader").and_then(Value::as_str) != Some("neoforge:obj")
            || existing.get("parent").and_then(Value::as_str) == Some("block/air")
            || existing.get("elements").is_some();
        if !needs_restore {
            continue;
        }
        let mut tex = Map::new();
        for (k, v) in spec.textures {
            tex.insert((*k).to_owned(), json!(v));
        }
        let mut doc = Map::new();
        doc.insert("parent".into(), json!(spec.parent));
        doc.insert("ambientocclusion".into(), json!(false));
        doc.insert("textures".into(), Value::Object(tex));
        doc.insert("loader".into(), json!("neoforge:obj"));
        doc.insert("flip_v".into(), json!(true));
        doc.insert("model".into(), json!(spec.model_loc));
        if spec.display_json != "{}"
            && let Ok(disp) = serde_json::from_str::<Value>(spec.display_json)
        {
            doc.insert("display".into(), disp);
        }
        write_json(&json_path, &Value::Object(doc))?;
    }
    Ok(())
}

fn is_tachyon_tex_key(k: &str) -> bool {
    let Some(rest) = k.strip_prefix('p') else {
        return false;
    };
    let Some((digits, _)) = rest.split_once('_') else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

fn strip_tachyon_merged(t_obj: &mut Map<String, Value>) {
    if let Some(els) = t_obj.get_mut("elements").and_then(Value::as_array_mut) {
        els.retain(|el| {
            !el.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| n.starts_with("tachyon:"))
        });
    }
    if let Some(tm) = t_obj.get_mut("textures").and_then(Value::as_object_mut) {
        let stale: Vec<String> = tm
            .keys()
            .filter(|k| is_tachyon_tex_key(k))
            .cloned()
            .collect();
        for k in stale {
            tm.remove(&k);
        }
    }
}

fn shift_vec3(v: &mut Value, offset: [f64; 3]) {
    if let Some(arr) = v.as_array_mut()
        && arr.len() == 3
    {
        for (idx, off) in offset.iter().enumerate() {
            if let Some(n) = arr[idx].as_f64() {
                arr[idx] = json!((n + off).clamp(-16.0, 32.0));
            }
        }
    }
}

fn merge_partials(
    dir: &Path,
    mod_id: &str,
    target_rel: &str,
    partials: &[(&str, [f64; 3])],
) -> Result<(), String> {
    let target_path = model_path(dir, mod_id, target_rel);
    if !target_path.is_file() {
        return Ok(());
    }
    let Some(mut target) = read_json(&target_path) else {
        return Ok(());
    };
    let Some(t_obj) = target.as_object_mut() else {
        return Ok(());
    };
    strip_tachyon_merged(t_obj);

    let mut extra_elements: Vec<Value> = Vec::new();
    let mut extra_textures: Vec<(String, Value)> = Vec::new();

    for (idx, (partial_rel, offset)) in partials.iter().enumerate() {
        let partial_path = model_path(dir, mod_id, partial_rel);
        if !partial_path.is_file() {
            continue;
        }
        let Some(partial) = read_json(&partial_path) else {
            continue;
        };
        if partial.get("loader").is_some() {
            continue;
        }
        let prefix = format!("p{idx}_");
        if let Some(texs) = partial.get("textures").and_then(Value::as_object) {
            for (k, v) in texs {
                if k == "particle" {
                    continue;
                }
                extra_textures.push((format!("{prefix}{k}"), v.clone()));
            }
        }
        if let Some(els) = partial.get("elements").and_then(Value::as_array) {
            for el in els {
                let mut cloned = el.clone();
                if let Some(el_obj) = cloned.as_object_mut() {
                    el_obj.insert("name".into(), json!(format!("tachyon:{partial_rel}")));
                    if *offset != [0.0; 3] {
                        if let Some(from) = el_obj.get_mut("from") {
                            shift_vec3(from, *offset);
                        }
                        if let Some(to) = el_obj.get_mut("to") {
                            shift_vec3(to, *offset);
                        }
                        if let Some(origin) =
                            el_obj.get_mut("rotation").and_then(|r| r.get_mut("origin"))
                        {
                            shift_vec3(origin, *offset);
                        }
                    }
                    if let Some(faces) = el_obj.get_mut("faces").and_then(Value::as_object_mut) {
                        for face_val in faces.values_mut() {
                            if let Some(f_obj) = face_val.as_object_mut() {
                                rewrite_face_textures(f_obj, &prefix);
                            }
                        }
                    }
                }
                extra_elements.push(cloned);
            }
        }
    }

    if !extra_elements.is_empty() {
        let tex_obj = t_obj
            .entry("textures")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(tm) = tex_obj.as_object_mut() {
            for (k, v) in extra_textures {
                tm.entry(k).or_insert(v);
            }
        }
        let els_val = t_obj
            .entry("elements")
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(arr) = els_val.as_array_mut() {
            arr.extend(extra_elements);
        }
    }
    write_json(&target_path, &target)
}

const CANNON_PARTIAL_PREFIX: &str = "tachyon:block/mounted_potato_cannon/partials/";

fn strip_cannon_partials(model: &mut Value) -> usize {
    let Some(elements) = model.get_mut("elements").and_then(Value::as_array_mut) else {
        return 0;
    };
    let before = elements.len();
    elements.retain(|element| {
        !element
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| name.starts_with(CANNON_PARTIAL_PREFIX))
    });
    before - elements.len()
}

fn write_cannon_base_model(dir: &Path, target_rel: &str) -> Result<(), String> {
    let Some(suffix) = target_rel.strip_prefix("block/mounted_potato_cannon/block_") else {
        return Ok(());
    };
    let target_path = model_path(dir, "aeronautics", target_rel);
    let Some(mut model) = read_json(&target_path) else {
        return Ok(());
    };
    strip_cannon_partials(&mut model);
    let base_rel = format!("block/mounted_potato_cannon/tachyon_base_block_{suffix}");
    write_json(&model_path(dir, "aeronautics", &base_rel), &model)
}

/// Ensures every cuboid element has `from[i] <= to[i]` and stays within `[-16, 32]`.
fn normalize_cuboids_in_doc(doc: &mut Value) -> bool {
    let Some(els) = doc.get_mut("elements").and_then(Value::as_array_mut) else {
        return false;
    };
    let mut changed = false;
    for el in els {
        let Some(el_obj) = el.as_object_mut() else {
            continue;
        };
        let (Some(fr), Some(to)) = (
            el_obj.get("from").and_then(Value::as_array).cloned(),
            el_obj.get("to").and_then(Value::as_array).cloned(),
        ) else {
            continue;
        };
        if fr.len() != 3 || to.len() != 3 {
            continue;
        }
        let mut new_fr = [0.0_f64; 3];
        let mut new_to = [0.0_f64; 3];
        let mut elem_changed = false;
        for i in 0..3 {
            let (Some(a), Some(b)) = (fr[i].as_f64(), to[i].as_f64()) else {
                break;
            };
            let ca = a.clamp(-16.0, 32.0);
            let cb = b.clamp(-16.0, 32.0);
            let (lo, hi) = if ca > cb { (cb, ca) } else { (ca, cb) };
            if lo != a || hi != b {
                elem_changed = true;
            }
            new_fr[i] = lo;
            new_to[i] = hi;
        }
        if elem_changed {
            el_obj.insert("from".into(), json!(new_fr));
            el_obj.insert("to".into(), json!(new_to));
            changed = true;
        }
    }
    changed
}

fn normalize_all_models_in_dir(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            normalize_all_models_in_dir(&path)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("json")
            && let Some(mut doc) = read_json(&path)
            && normalize_cuboids_in_doc(&mut doc)
        {
            write_json(&path, &doc)?;
        }
    }
    Ok(())
}

/// Keep complete models for inventories and fallback. The live renderer draws
/// the detached base and the imported handle around their common pivot.
fn active_assembler(dir: &Path) -> Result<(), String> {
    let Some(mut model) = read_json(&model_path(
        dir,
        "simulated",
        "block/physics_assembler/block",
    )) else {
        return Ok(());
    };
    let Some(elements) = model["elements"].as_array_mut() else {
        return Ok(());
    };
    let mut tilted = false;
    for part in elements {
        if part["name"] == "tachyon:block/physics_assembler/lever" {
            part["rotation"] = json!({"origin": [8, 7, 8], "axis": "x", "angle": 45.});
            tilted = true;
        }
    }
    if tilted {
        write_json(
            &model_path(dir, "simulated", "block/physics_assembler/tachyon_active"),
            &model,
        )?;
        model["elements"]
            .as_array_mut()
            .unwrap()
            .retain(|part| part["name"] != "tachyon:block/physics_assembler/lever");
        write_json(
            &model_path(dir, "simulated", "block/physics_assembler/tachyon_base"),
            &model,
        )?;
    }
    Ok(())
}

fn simulated_items(dir: &Path) -> Result<(), String> {
    // The bundle supplies only the white item. Inherit its display transforms
    // and reuse each dyed block's canvas, side and particle texture bindings.
    for dye in DYES {
        let name = format!("{dye}_symmetric_sail");
        let mut item = json!({"parent": "simulated:block/symmetric_sail/item"});
        if *dye != "white" {
            let Some(block) = read_json(&model_path(dir, "simulated", &format!("block/{name}")))
            else {
                continue;
            };
            item["textures"] = block["textures"].clone();
        }
        write_json(
            &model_path(dir, "simulated", &format!("item/{name}")),
            &item,
        )?;
        write_json(
            &dir.join(format!("assets/simulated/items/{name}.json")),
            &json!({"model": {"type":"minecraft:model", "model": format!("simulated:item/{name}")}}),
        )?;
    }
    // The inside-out faces of the staff's bands become coincident shells
    // after cuboid normalization. Remove the second shell on upgrades too.
    for part in ["item", "ring"] {
        let path = model_path(
            dir,
            "simulated",
            &format!("item/creative_physics_staff/{part}"),
        );
        let Some(mut doc) = read_json(&path) else {
            continue;
        };
        normalize_cuboids_in_doc(&mut doc);
        if let Some(elements) = doc["elements"].as_array_mut() {
            let mut seen = Vec::new();
            elements.retain(|el| {
                let bounds = ["from", "to"].map(|key| [0, 1, 2].map(|i| el[key][i].as_f64()));
                let rotation = &el["rotation"];
                let transform = (bounds, rotation["axis"].clone(), rotation["angle"].as_f64());
                if seen.contains(&transform) {
                    return false;
                }
                seen.push(transform);
                true
            });
            write_json(&path, &doc)?;
        }
    }
    Ok(())
}

/// Preserve the vanilla variant rotations and pack overrides. Only redirect the
/// original model for the matching property, including waterlogged variants.
fn redirect_variants(
    dir: &Path,
    ns: &str,
    name: &str,
    condition: &str,
    from: &str,
    to: &str,
) -> Result<(), String> {
    let path = dir.join(format!("assets/{ns}/blockstates/{name}.json"));
    let Some(mut doc) = read_json(&path) else {
        return Ok(());
    };
    let Some(variants) = doc["variants"].as_object_mut() else {
        return Ok(());
    };
    let mut changed = false;
    for (key, variant) in variants {
        if key.split(',').any(|p| p == condition) && variant["model"] == from {
            variant["model"] = json!(to);
            changed = true;
        }
    }
    if changed {
        write_json(&path, &doc)?;
    }
    Ok(())
}

/// The head faces back at its base. Reuse the opposite base rotation and keep
/// both piston models inside their respective cells, including on a cache refresh.
fn docking_connector(dir: &Path) -> Result<(), String> {
    let path = dir.join("assets/simulated/blockstates/docking_connector.json");
    let Some(mut states) = read_json(&path) else {
        return Ok(());
    };
    let model =
        |part: &str| model_path(dir, "simulated", &format!("block/docking_connector/{part}"));
    let Some(mut base) = read_json(&model("block")) else {
        return Ok(());
    };
    let Some(head) = read_json(&model("main_piston_2")) else {
        return Ok(());
    };
    let Some(obj) = base.as_object_mut() else {
        return Ok(());
    };
    strip_tachyon_merged(obj);
    // The ordinary variants remain complete for previews and missing partials.
    // Keep the standalone base free of both pistons, even on a second refresh.
    write_json(&model("tachyon_base"), &base)?;
    let stem = "block/docking_connector/main_piston_1";
    write_json(&model("tachyon_head"), &head)?;
    merge_partials(
        dir,
        "simulated",
        "block/docking_connector/tachyon_head",
        &[(stem, [0., -4., 0.])],
    )?;
    write_json(&model("tachyon_extended"), &base)?;
    merge_partials(
        dir,
        "simulated",
        "block/docking_connector/tachyon_extended",
        &[(stem, [0., 3., 0.])],
    )?;
    if let Some(mut powered) = read_json(&model("block_powered")) {
        powered["parent"] = json!("simulated:block/docking_connector/tachyon_base");
        write_json(&model("tachyon_base_powered"), &powered)?;
        powered["parent"] = json!("simulated:block/docking_connector/tachyon_extended");
        write_json(&model("tachyon_extended_powered"), &powered)?;
    }
    let mut heads = Map::new();
    for (facing, back) in [
        ("up", "down"),
        ("down", "up"),
        ("north", "south"),
        ("south", "north"),
        ("east", "west"),
        ("west", "east"),
    ] {
        let key = format!("extended=false,facing={facing},powered=false");
        let mut variant = states["variants"][&key].clone();
        if !variant.is_object() {
            continue;
        }
        variant["model"] = json!("simulated:block/docking_connector/tachyon_head");
        heads.insert(format!("facing={back}"), variant);
        for powered in [false, true] {
            let key = format!("extended=true,facing={facing},powered={powered}");
            let suffix = if powered { "_powered" } else { "" };
            let name = format!("tachyon_extended{suffix}");
            if model(&name).is_file() && states["variants"][&key].is_object() {
                states["variants"][&key]["model"] =
                    json!(format!("simulated:block/docking_connector/{name}"));
            }
        }
    }
    if heads.len() == 6 {
        write_json(&path, &states)?;
        write_json(
            &path.with_file_name("paired_docking_connector.json"),
            &json!({"variants": heads}),
        )?;
    }
    Ok(())
}

/// The wheel partial is authored flat, around the centre of a block. Stand it
/// upright on the post hub. Keep its UVs, material library and original OBJ so
/// a later refresh can start from the same source without accumulating shifts.
fn steering_wheel(dir: &Path) -> Result<(), String> {
    use std::fmt::Write;
    let root = dir.join("assets/simulated/models/block/steering_wheel");
    let Some(wheel) = read_json(&root.join("wheel.json")) else {
        return Ok(());
    };
    if wheel["model"] != "simulated:models/block/steering_wheel/wheel.obj"
        || !root.join("wheel.obj").is_file()
    {
        return Ok(());
    }
    let source = fs::read_to_string(root.join("wheel.obj")).map_err(|e| e.to_string())?;
    for (post, suffix, y, condition) in [
        ("block", "floor", 13., "on_floor=true"),
        ("block_up", "ceiling", 3., "on_floor=false"),
    ] {
        if !root.join(format!("{post}.json")).is_file() {
            continue;
        }
        let mut mesh = String::with_capacity(source.len());
        for line in source.lines() {
            let mut tokens = line.split_ascii_whitespace();
            match tokens.next() {
                Some(kind @ ("v" | "vn")) => {
                    let mut number = || {
                        tokens
                            .next()
                            .and_then(|s| s.parse::<f64>().ok())
                            .filter(|n| n.is_finite())
                            .ok_or_else(|| "invalid steering wheel vertex".to_owned())
                    };
                    let (x, v, z) = (number()?, number()?, number()?);
                    let (dy, dz) = if kind == "v" {
                        (y / 16. + 0.5, 1.5 / 16. - 0.5)
                    } else {
                        (0., 0.)
                    };
                    writeln!(mesh, "{kind} {x} {} {}", dy - z, dz + v).unwrap();
                }
                _ => writeln!(mesh, "{line}").unwrap(),
            }
        }
        let part = format!("tachyon_wheel_{suffix}");
        fs::write(root.join(format!("{part}.obj")), mesh).map_err(|e| e.to_string())?;
        let mut mounted = wheel.clone();
        mounted["model"] = json!(format!("simulated:models/block/steering_wheel/{part}.obj"));
        write_json(&root.join(format!("{part}.json")), &mounted)?;
        let prefix = "simulated:block/steering_wheel";
        let model = format!("tachyon_{suffix}");
        write_json(
            &root.join(format!("{model}.json")),
            &json!({
                "loader": "neoforge:composite",
                "textures": {"particle": wheel["textures"]["particle"]},
                "children": {
                    "post": {"parent": format!("{prefix}/{post}")},
                    "wheel": {"parent": format!("{prefix}/{part}")}
                }
            }),
        )?;
        redirect_variants(
            dir,
            "simulated",
            "steering_wheel",
            condition,
            &format!("{prefix}/{post}"),
            &format!("{prefix}/{model}"),
        )?;
    }
    Ok(())
}

/// Synthetic block items do not have their own model in the 1.3.3 bundle.
/// Inherit the exact model used in the world, including its composite parts.
fn block_item(dir: &Path, ns: &str, name: &str, parent: &str) -> Result<(), String> {
    if !model_path(dir, ns, parent).is_file() {
        return Ok(());
    }
    let item = model_path(dir, ns, &format!("item/{name}"));
    if !item.is_file() {
        write_json(&item, &json!({"parent": format!("{ns}:{parent}")}))?;
    }
    let definition = dir.join(format!("assets/{ns}/items/{name}.json"));
    if !definition.is_file() {
        write_json(
            &definition,
            &json!({"model": {"type": "minecraft:model", "model": format!("{ns}:item/{name}")}}),
        )?;
    }
    Ok(())
}

/// Keep the old icon model readable for packs. The actual liquid is meshed by
/// the world-fluid renderer, using the animated still and flow sprites.
fn levitite_blend(dir: &Path) -> Result<(), String> {
    const OLD: &str = "aeronautics:fluid/levitite_blend_still";
    const SPRITE: &str = "aeronautics:block/tachyon_levitite_blend";
    let path = model_path(dir, "aeronautics", "block/levitite_blend");
    let Some(mut model) = read_json(&path) else {
        return Ok(());
    };
    if model.get("elements").is_some()
        || model.get("loader").is_some()
        || (model.get("parent").is_some()
            && !(model["parent"] == "minecraft:block/cube_all"
                && matches!(model["textures"]["all"].as_str(), Some(OLD | SPRITE))))
    {
        return Ok(());
    }
    let textures = dir.join("assets/aeronautics/textures");
    let sprite = if textures.join("fluid/levitite_blend_still.png").is_file() {
        fs::create_dir_all(textures.join("block")).map_err(|e| e.to_string())?;
        aeronautics_items::stage_fluid_sprites(&textures)?;
        SPRITE
    } else {
        OLD
    };
    model["parent"] = json!("minecraft:block/cube_all");
    model["textures"]["particle"] = json!(sprite);
    model["textures"]["all"] = json!(sprite);
    write_json(&path, &model)
}

/// Extend the installed vertical models without changing the eight original poses.
/// A side mount uses the shaft axis and its negative end (ceiling) as a signed face.
fn smart_side_mounts(dir: &Path) -> Result<(), String> {
    let path = dir.join("assets/aeronautics/blockstates/smart_propeller.json");
    let Some(mut doc) = read_json(&path) else {
        return Ok(());
    };
    let Some(variants) = doc["variants"].as_object_mut() else {
        return Ok(());
    };
    for (key, variant) in std::mem::take(variants) {
        if key.contains("side=true") {
            continue;
        }
        let base = key.trim_end_matches(",side=false");
        let y = match (base.contains("axis=x"), base.contains("ceiling=true")) {
            (true, false) => 90,
            (true, true) => 270,
            (false, false) => 180,
            (false, true) => 0,
        };
        variants.insert(
            format!("{base},side=true"),
            json!({"model":variant["model"],"x":90,"y":y}),
        );
        variants.insert(format!("{base},side=false"), variant);
    }
    write_json(&path, &doc)
}

fn fix_models(mod_id: &str, dir: &Path) -> Result<(), String> {
    restore_obj_models(mod_id, dir)?;

    match mod_id {
        "aeronautics" => {
            smart_side_mounts(dir)?;
            levitite_blend(dir)?;
            block_item(dir, mod_id, "levitite_blend", "block/levitite_blend")?;
            let z = [0.0; 3];
            let merges: &[(&str, &[(&str, [f64; 3])])] = &[
                (
                    "block/adjustable_burner/block_fire",
                    &[("block/adjustable_burner/redstone_indicator", z)],
                ),
                (
                    "block/andesite_propeller/block",
                    &[("block/andesite_propeller/propeller", z)],
                ),
                (
                    "block/wooden_propeller/block",
                    &[("block/wooden_propeller/propeller", z)],
                ),
                (
                    "block/smart_propeller/block",
                    &[
                        ("block/smart_propeller/hinge", [0., -1., 0.]),
                        ("block/smart_propeller/propeller", [0., 10., 0.]),
                    ],
                ),
                (
                    "block/propeller_bearing/block",
                    &[("block/propeller_bearing/bearing_plate", z)],
                ),
                (
                    "block/gyroscopic_propeller_bearing/block",
                    &[("block/gyroscopic_propeller_bearing/metal_bearing_plate", z)],
                ),
                (
                    "block/mounted_potato_cannon/block_horizontal",
                    &[
                        ("block/mounted_potato_cannon/partials/barrel", z),
                        ("block/mounted_potato_cannon/partials/bellow", z),
                        ("block/mounted_potato_cannon/partials/cog", z),
                    ],
                ),
                (
                    "block/mounted_potato_cannon/block_horizontal_powered",
                    &[
                        ("block/mounted_potato_cannon/partials/barrel", z),
                        ("block/mounted_potato_cannon/partials/bellow", z),
                        ("block/mounted_potato_cannon/partials/cog", z),
                    ],
                ),
                (
                    "block/mounted_potato_cannon/block_vertical",
                    &[
                        ("block/mounted_potato_cannon/partials/barrel", z),
                        ("block/mounted_potato_cannon/partials/bellow", z),
                        ("block/mounted_potato_cannon/partials/cog", z),
                    ],
                ),
                (
                    "block/mounted_potato_cannon/block_vertical_powered",
                    &[
                        ("block/mounted_potato_cannon/partials/barrel", z),
                        ("block/mounted_potato_cannon/partials/bellow", z),
                        ("block/mounted_potato_cannon/partials/cog", z),
                    ],
                ),
                (
                    "block/steam_vent/block_iron",
                    &[
                        ("block/steam_vent/redstone", z),
                        ("block/steam_vent/steam_base", z),
                    ],
                ),
                (
                    "block/steam_vent/block_gold",
                    &[
                        ("block/steam_vent/redstone", z),
                        ("block/steam_vent/steam_base", z),
                    ],
                ),
            ];
            for (target, parts) in merges {
                merge_partials(dir, "aeronautics", target, parts)?;
                if target.starts_with("block/mounted_potato_cannon/block_") {
                    write_cannon_base_model(dir, target)?;
                }
                // Keep the complete stationary model. Assembled rotors render
                // their spinning part separately, including the reversed blades.
                if let Some((rotor, offset)) = parts.last()
                    && (rotor.ends_with("/propeller") || rotor.ends_with("bearing_plate"))
                    && let Some(base) = target.strip_suffix("/block")
                    && let Some(mut model) = read_json(&model_path(dir, "aeronautics", target))
                    && let Some(elements) = model["elements"].as_array_mut()
                {
                    // All merged parts move. The Smart Propeller hinge tilts
                    // independently from both the block and the spinning rotor.
                    elements.retain(|e| {
                        !e["name"]
                            .as_str()
                            .is_some_and(|n| n.starts_with("tachyon:"))
                    });
                    write_json(
                        &model_path(dir, "aeronautics", &format!("{base}/tachyon_base")),
                        &model,
                    )?;
                    if rotor.ends_with("/propeller") {
                        let flipped = format!("{rotor}_reversed");
                        if !model_path(dir, mod_id, &flipped).is_file() {
                            continue;
                        }
                        let rel = format!("{base}/tachyon_reversed");
                        let mut reversed = parts.to_vec();
                        *reversed.last_mut().unwrap() = (&flipped, *offset);
                        write_json(&model_path(dir, mod_id, &rel), &model)?;
                        merge_partials(dir, mod_id, &rel, &reversed)?;
                        redirect_variants(
                            dir,
                            mod_id,
                            base.trim_start_matches("block/"),
                            "reversed=true",
                            &format!("{mod_id}:{target}"),
                            &format!("{mod_id}:{rel}"),
                        )?;
                    }
                }
            }
        }
        "offroad" => {
            // Strip any stale v2 elements from rockcutting_wheel (its wheel is a native neoforge:obj).
            for rel in [
                "block/rockcutting_wheel/block_horizontal",
                "block/rockcutting_wheel/block_vertical",
            ] {
                merge_partials(dir, "offroad", rel, &[])?;
            }
            let z = [0.0; 3];
            merge_partials(
                dir,
                "offroad",
                "block/wheel_mount/block",
                &[
                    ("block/wheel_mount/mount", z),
                    ("block/wheel_mount/tele_outer", z),
                    ("block/wheel_mount/tele_inner", z),
                    ("block/wheel_mount/diode_left", z),
                    ("block/wheel_mount/diode_right", z),
                ],
            )?;
        }
        "simulated" => {
            // Strip any stale v2 wheel elements from steering_wheel base post blocks.
            for rel in [
                "block/steering_wheel/block",
                "block/steering_wheel/block_up",
            ] {
                merge_partials(dir, "simulated", rel, &[])?;
            }
            let z = [0.0; 3];
            let c8 = [8.0, 8.0, 8.0];
            let merges: &[(&str, &[(&str, [f64; 3])])] = &[
                (
                    "block/physics_assembler/block",
                    &[("block/physics_assembler/lever", z)],
                ),
                (
                    "block/throttle_lever/block",
                    &[
                        ("block/throttle_lever/handle", z),
                        ("block/throttle_lever/button", z),
                        ("block/throttle_lever/diode", z),
                    ],
                ),
                (
                    "block/portable_engine/block",
                    &[
                        ("block/portable_engine/mouth", z),
                        ("block/portable_engine/hatch_bottom", z),
                        ("block/portable_engine/hatch_top", z),
                        ("block/portable_engine/exhaust_pipe_left", z),
                        ("block/portable_engine/exhaust_pipe_right", z),
                        ("block/portable_engine/exhaust_outlet_left", z),
                        ("block/portable_engine/exhaust_outlet_right", z),
                    ],
                ),
                (
                    "block/directional_gearshift/horizontal/middle",
                    &[
                        ("block/directional_gearshift/barrel", z),
                        ("block/directional_gearshift/barrel_shaft", z),
                    ],
                ),
                (
                    "block/directional_gearshift/vertical/middle",
                    &[
                        ("block/directional_gearshift/barrel", z),
                        ("block/directional_gearshift/barrel_shaft", z),
                    ],
                ),
                (
                    "block/redstone_accumulator/block_front",
                    &[("block/redstone_accumulator/diode", z)],
                ),
                (
                    "block/docking_connector/block",
                    &[
                        ("block/docking_connector/main_piston_1", z),
                        ("block/docking_connector/main_piston_2", z),
                    ],
                ),
                (
                    "block/swivel_bearing/block",
                    &[("block/swivel_bearing/ironcog", z)],
                ),
                (
                    "block/swivel_bearing/block_assembled",
                    &[("block/swivel_bearing/ironcog", z)],
                ),
                (
                    "block/altitude_sensor/block",
                    &[
                        ("block/altitude_sensor/indicator", z),
                        ("block/altitude_sensor/linear_case", z),
                        ("block/altitude_sensor/linear_hand", z),
                    ],
                ),
                (
                    "block/gimbal_sensor/block",
                    &[
                        ("block/gimbal_sensor/gimbal", c8),
                        ("block/gimbal_sensor/compass", c8),
                        ("block/gimbal_sensor/needle", c8),
                        ("block/gimbal_sensor/redstone_indicator", z),
                    ],
                ),
                (
                    "block/tilt_sensor/block",
                    &[("block/tilt_sensor/pendulum", z)],
                ),
                (
                    "block/velocity_sensor/block_horizontal",
                    &[
                        ("block/velocity_sensor/fan", z),
                        ("block/velocity_sensor/diode", z),
                    ],
                ),
                (
                    "block/velocity_sensor/block_vertical",
                    &[
                        ("block/velocity_sensor/fan", z),
                        ("block/velocity_sensor/diode", z),
                    ],
                ),
                (
                    "block/rope_winch/block_horizontal",
                    &[
                        ("block/rope_winch/rope_coil", z),
                        ("block/rope_winch/shaft", z),
                    ],
                ),
                (
                    "block/rope_winch/block_vertical",
                    &[
                        ("block/rope_winch/rope_coil", z),
                        ("block/rope_winch/shaft", z),
                    ],
                ),
                (
                    "block/analog_transmission/block",
                    &[("block/analog_transmission/gear", z)],
                ),
                (
                    "block/laser_pointer/block",
                    &[("block/laser_pointer/lens_off", z)],
                ),
                (
                    "block/navigation_table/block",
                    &[
                        ("block/navigation_table/nav_table_pointer", z),
                        ("block/navigation_table/redstone_indicator", z),
                    ],
                ),
                (
                    "block/redstone_inductor/block",
                    &[("block/redstone_inductor/redstone_indicator", z)],
                ),
                (
                    "block/torsion_spring/block",
                    &[("block/torsion_spring/spring", z)],
                ),
            ];
            for (target, parts) in merges {
                merge_partials(dir, "simulated", target, parts)?;
            }
            for (name, parent) in [
                ("merging_glue", "block/merging_glue/block"),
                (
                    "swivel_bearing_link_block",
                    "block/swivel_bearing/bearing_plate",
                ),
            ] {
                block_item(dir, mod_id, name, parent)?;
            }
            docking_connector(dir)?;
            steering_wheel(dir)?;
            active_assembler(dir)?;
            simulated_items(dir)?;
            // Pipeline textures must be atlas sprites. Stage the local mod's
            // translucent mask under block/ so the normal atlas scan picks it up.
            let textures = dir.join("assets/simulated/textures");
            let mask = textures.join("special/honey_glue.png");
            if mask.is_file() {
                let sprite = textures.join("block/tachyon_honey_glue.png");
                fs::create_dir_all(textures.join("block")).map_err(|e| e.to_string())?;
                fs::copy(&mask, &sprite).map_err(|e| format!("{}: {e}", sprite.display()))?;
            }
        }
        _ => {}
    }

    normalize_all_models_in_dir(&dir.join(format!("assets/{mod_id}/models")))?;
    Ok(())
}

fn porter_ingredients(recipe: &mut Value) {
    fn one(v: &Value) -> Value {
        if let Some(list) = v.as_array() {
            return Value::Array(list.iter().map(one).collect());
        }
        if let Some(item) = v["item"].as_str() {
            return json!(item);
        }
        if let Some(tag) = v["tag"].as_str() {
            return json!(format!("#{tag}"));
        }
        v.clone()
    }
    for field in ["ingredient", "base", "addition", "template"] {
        if !recipe[field].is_null() {
            recipe[field] = one(&recipe[field]);
        }
    }
    if let Some(list) = recipe["ingredients"].as_array_mut() {
        for v in list {
            *v = one(v);
        }
    }
    if let Some(key) = recipe["key"].as_object_mut() {
        for v in key.values_mut() {
            *v = one(v);
        }
    }
}

fn has_false_neoforge_condition(recipe: &Value) -> bool {
    recipe
        .get("neoforge:conditions")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter()
                .any(|c| c.get("type").and_then(Value::as_str) == Some("neoforge:false"))
        })
}

fn normalize_recipe(mut json: Value) -> Option<Value> {
    if has_false_neoforge_condition(&json) {
        return None;
    }
    // Native Create serializers read the original processing schema. Running the
    // vanilla ingredient upgrade here would discard fluid quantities and the
    // distinction between fluid tags and item tags in nested assembly steps.
    match json["type"].as_str()? {
        "create:crushing"
        | "create:deploying"
        | "create:mechanical_crafting"
        | "create:mixing"
        | "create:splashing"
        | "create:filling"
        | "create:sequenced_assembly" => return Some(json),
        "simulated:portable_engine_dyeing" => {
            json["type"] = json!("tachyon_aeronautics:portable_engine_dyeing");
            return Some(json);
        }
        _ => {}
    }
    let mc_recipe = json["type"]
        .as_str()
        .is_some_and(|t| !t.contains(':') || t.starts_with("minecraft:"));
    if !mc_recipe {
        return None;
    }
    if horizon_port_pack::carry::result_before_1_20_5(&json) {
        return None;
    }
    horizon_port_pack::carry::renamed_ids(&mut json);
    if let Some(obj) = json.as_object_mut() {
        obj.remove("neoforge:conditions");
    }
    horizon_port_pack::carry::upgrade_recipe(&mut json);
    porter_ingredients(&mut json);
    Some(json)
}

/// Restores & upgrades crafting recipes for `mod_id` from its inner `jar` into `dir`.
pub fn restore_recipes(mod_id: &str, dir: &Path, jar: &Path) -> Result<(), String> {
    if !is_aeronautics_mod(mod_id) {
        return Ok(());
    }
    let file = fs::File::open(jar).map_err(|e| format!("{}: {e}", jar.display()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| e.to_string())?;
    restore_recipes_from_zip(mod_id, dir, &mut zip)
}

fn restore_recipes_from_zip<R: Read + std::io::Seek>(
    mod_id: &str,
    dir: &Path,
    zip: &mut ZipArchive<R>,
) -> Result<(), String> {
    aeronautics_sounds::restore(mod_id, dir, zip)?;
    if mod_id == "aeronautics" {
        aeronautics_items::restore(dir, zip)?;
    }
    let prefix = format!("data/{mod_id}/recipe/");
    let mut names = Vec::new();
    for res in zip.file_names() {
        let name = res.map_err(|e| e.to_string())?;
        if name.starts_with(&prefix) && name.ends_with(".json") {
            names.push(name.into_owned());
        }
    }

    for name in names {
        let out = dir.join(&name);
        let mut raw = Vec::new();
        let Ok(mut entry) = zip.by_name(&name) else {
            continue;
        };
        if entry.read_to_end(&mut raw).is_err() {
            continue;
        }
        let Ok(parsed) = serde_json::from_slice::<Value>(&raw) else {
            continue;
        };
        match normalize_recipe(parsed) {
            Some(upgraded) => {
                if read_json(&out).as_ref() != Some(&upgraded) {
                    write_json(&out, &upgraded)?;
                }
            }
            None if out.is_file() => {
                let _ = fs::remove_file(&out);
            }
            None => {}
        }
    }

    // Also clean any already-exported vanilla-type recipes under dir/data/<mod_id>/recipe.
    let recipe_dir = dir.join(&prefix);
    if recipe_dir.is_dir() {
        clean_existing_recipes(&recipe_dir)?;
    }

    // Minimal NeoForge convention tag fallbacks used by Aeronautics/Simulated recipes.
    let tags: BTreeMap<&str, &str> = [
        ("nuggets/iron", "minecraft:iron_nugget"),
        ("ingots/iron", "minecraft:iron_ingot"),
        ("ingots/copper", "minecraft:copper_ingot"),
        ("rods/wooden", "minecraft:stick"),
        ("leathers", "minecraft:leather"),
        ("slime_balls", "minecraft:slime_ball"),
        ("dusts/redstone", "minecraft:redstone"),
    ]
    .into_iter()
    .collect();
    for (tag, item) in tags {
        let file = dir.join(format!("data/c/tags/item/{tag}.json"));
        if !file.is_file() {
            write_json(&file, &json!({"values": [item]}))?;
        }
    }
    if mod_id == "aeronautics" {
        let tag = dir.join("data/aeronautics/tags/item/shaftless_envelope.json");
        if !tag.is_file() {
            let envelopes: Vec<_> = DYES
                .iter()
                .map(|color| format!("aeronautics:{color}_envelope"))
                .collect();
            write_json(&tag, &json!({"values": envelopes}))?;
        }
    }
    fs::write(dir.join(RESOURCE_STAMP), VERSION).map_err(|e| e.to_string())?;
    Ok(())
}

fn clean_existing_recipes(dir: &Path) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            clean_existing_recipes(&p)?;
        } else if p.extension().is_some_and(|e| e == "json")
            && let Some(val) = read_json(&p)
        {
            let mc_recipe = val["type"]
                .as_str()
                .is_some_and(|t| !t.contains(':') || t.starts_with("minecraft:"));
            if mc_recipe
                && let Some(upgraded) = normalize_recipe(val.clone())
                && upgraded != val
            {
                write_json(&p, &upgraded)?;
            }
        }
    }
    Ok(())
}

/// Refreshes any ported `simulated`, `aeronautics`, or `offroad` folders under
/// `<home>/horizon-mods/` that have not been stamped with [`VERSION`].
pub fn refresh_all(home: &Path, bundle_jar: Option<&Path>) {
    let mods_root = home.join(horizon_client::mod_list::DIR);
    let mut bundle_zip = bundle_jar
        .filter(|p| p.is_file())
        .and_then(|p| fs::File::open(p).ok())
        .and_then(|f| ZipArchive::new(f).ok());

    for inner in super::fetch::AERONAUTICS.inner {
        let Some(mod_id) = inner
            .take
            .first()
            .and_then(|s| s.strip_prefix("assets/"))
            .map(|s| s.trim_end_matches('/'))
        else {
            continue;
        };
        let dir = mods_root.join(mod_id);
        if !dir.join("horizon-mod.toml").is_file() {
            continue;
        }
        if !fs::read_to_string(dir.join(STAMP)).is_ok_and(|v| v.trim() == VERSION) {
            match fix(mod_id, &dir) {
                Ok(()) => log::info!("Tachyon: refreshed {mod_id} block/item declarations"),
                Err(e) => {
                    log::warn!("Tachyon: {mod_id} fixup failed: {e}");
                    continue;
                }
            }
        }
        // An offline startup can refresh declarations without the user's bundle.
        // Retry sound/recipe restoration once the bundle becomes available again.
        if fs::read_to_string(dir.join(RESOURCE_STAMP)).is_ok_and(|v| v.trim() == VERSION) {
            continue;
        }
        if let Some(outer) = bundle_zip.as_mut()
            && let Ok(mut entry) = outer.by_name(inner.jar)
        {
            let mut inner_bytes = Vec::new();
            if entry.read_to_end(&mut inner_bytes).is_ok()
                && let Ok(mut inner_zip) = ZipArchive::new(std::io::Cursor::new(inner_bytes))
                && let Err(e) = restore_recipes_from_zip(mod_id, &dir, &mut inner_zip)
            {
                log::warn!("Tachyon: {mod_id} resource restore failed: {e}");
            }
        }
    }
}

#[cfg(test)]
#[path = "aeronautics_bundle_tests.rs"]
mod bundle_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;

    pub(super) fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tachyon-aero-port-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn dock_refresh_keeps_both_pistons_out_of_the_moving_base_and_in_the_static_fallback() {
        let dir = scratch("dock-model");
        let model = |part: &str| {
            model_path(
                &dir,
                "simulated",
                &format!("block/docking_connector/{part}"),
            )
        };
        let base = json!({"elements":[{"from":[0,0,0],"to":[16,12,16]}]});
        write_json(&model("block"), &base).unwrap();
        write_json(&model("block_powered"), &json!({"parent":"simulated:block/docking_connector/block", "textures":{"light":"simulated:block/lit"}})).unwrap();
        for i in [1, 2] {
            write_json(
                &model(&format!("main_piston_{i}")),
                &json!({"elements":[{"from":[0,i,0],"to":[16,i+1,16]}]}),
            )
            .unwrap();
        }
        write_json(
            &dir.join("assets/simulated/blockstates/docking_connector.json"),
            &json!({"variants":{}}),
        )
        .unwrap();
        for _ in 0..2 {
            merge_partials(
                &dir,
                "simulated",
                "block/docking_connector/block",
                &[
                    ("block/docking_connector/main_piston_1", [0.; 3]),
                    ("block/docking_connector/main_piston_2", [0.; 3]),
                ],
            )
            .unwrap();
            docking_connector(&dir).unwrap();
            assert_eq!(
                read_json(&model("tachyon_base")).unwrap()["elements"],
                base["elements"]
            );
            let powered = read_json(&model("tachyon_base_powered")).unwrap();
            assert_eq!(
                powered["parent"],
                "simulated:block/docking_connector/tachyon_base"
            );
            assert_eq!(powered["textures"]["light"], "simulated:block/lit");
            assert_eq!(
                read_json(&model("block")).unwrap()["elements"]
                    .as_array()
                    .unwrap()
                    .len(),
                3
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cannon_static_base_removes_only_its_merged_moving_parts() {
        let dir = scratch("cannon-base");
        let source = model_path(
            &dir,
            "aeronautics",
            "block/mounted_potato_cannon/block_horizontal",
        );
        let base = model_path(
            &dir,
            "aeronautics",
            "block/mounted_potato_cannon/tachyon_base_block_horizontal",
        );
        write_json(
            &source,
            &json!({
                "elements": [
                    {"name": "frame"},
                    {"name": "tachyon:block/mounted_potato_cannon/partials/barrel"},
                    {"name": "tachyon:block/mounted_potato_cannon/partials/bellow"},
                    {"name": "tachyon:block/mounted_potato_cannon/partials/cog"},
                    {"name": "tachyon:block/mounted_potato_cannon/other"}
                ]
            }),
        )
        .unwrap();
        write_cannon_base_model(&dir, "block/mounted_potato_cannon/block_horizontal").unwrap();
        assert_eq!(
            read_json(&base).unwrap()["elements"],
            json!([
                {"name": "frame"},
                {"name": "tachyon:block/mounted_potato_cannon/other"}
            ])
        );
        assert_eq!(
            read_json(&source).unwrap()["elements"]
                .as_array()
                .unwrap()
                .len(),
            5
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn all_symmetric_sails_drop_white_and_repair_old_exports() {
        let dir = scratch("sail-loot");
        let tables = dir.join("data/simulated/loot_table/blocks");
        write_json(
            &tables.join("red_symmetric_sail.json"),
            &json!({"pools":[]}),
        )
        .unwrap();
        fix("simulated", &dir).unwrap();
        for dye in DYES {
            let table = read_json(&tables.join(format!("{dye}_symmetric_sail.json"))).unwrap();
            assert_eq!(
                table["pools"][0]["entries"][0]["name"],
                "simulated:white_symmetric_sail"
            );
            assert_eq!(
                table["pools"][0]["conditions"][0]["condition"],
                "minecraft:survives_explosion"
            );
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn offline_refresh_supplies_missing_amethyst_without_overwriting_custom_tags() {
        let home = scratch("laser-tags");
        let dir = home.join(horizon_client::mod_list::DIR).join("simulated");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("horizon-mod.toml"), "").unwrap();
        fs::write(dir.join(STAMP), "26").unwrap();
        refresh_all(&home, None);
        let gem = dir.join("data/c/tags/item/gems/amethyst.json");
        assert_eq!(
            read_json(&gem).unwrap()["values"],
            json!(["minecraft:amethyst_shard"])
        );
        let custom = json!({"values": ["example:gem"], "replace": true});
        write_json(&gem, &custom).unwrap();
        fix("simulated", &dir).unwrap();
        assert_eq!(read_json(&gem).unwrap(), custom);
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn offline_refresh_routes_all_symmetric_sails_to_their_own_placement_hook() {
        let home = scratch("sail-mount");
        let dir = home.join(horizon_client::mod_list::DIR).join("simulated");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("horizon-mod.toml"), "").unwrap();
        fs::write(dir.join(STAMP), "23").unwrap();
        refresh_all(&home, None);
        let tags = dir.join("data/simulated/tags/block/tachyon_placement");
        let sail = read_json(&tags.join("sail.json")).unwrap();
        let generic = read_json(&tags.join("axis.json")).unwrap();
        let sails = sail["values"].as_array().unwrap();
        assert_eq!(sails.len(), DYES.len());
        for dye in DYES {
            let id = json!(format!("simulated:{dye}_symmetric_sail"));
            assert!(sails.contains(&id));
            assert!(!generic["values"].as_array().unwrap().contains(&id));
        }
        assert_eq!(fs::read_to_string(dir.join(STAMP)).unwrap(), VERSION);
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn imported_bounds_cover_every_declared_mount_and_keep_collision_independent() {
        let mut count = 0;
        for (ns, specs) in [
            ("simulated", simulated_specs()),
            ("aeronautics", aeronautics_specs()),
        ] {
            for spec in specs {
                let Some(keys) = shapes::shape_properties(spec.name) else {
                    continue;
                };
                let decl = build_block_decl(ns, &spec);
                let shape = &decl["shapes"];
                let mut variants = 1;
                for key in keys {
                    let property = &decl["state_properties"][key];
                    variants *= property["values"].as_array().map_or(2, Vec::len);
                }
                if keys.is_empty() {
                    assert!(shape["default"].is_array());
                } else {
                    assert_eq!(shape["values"].as_object().unwrap().len(), variants);
                }
                count += variants;
                if matches!(
                    spec.name,
                    "physics_assembler" | "steering_wheel" | "swivel_bearing_link_block"
                ) {
                    assert_ne!(shape, &decl["collision_shapes"]);
                    assert_eq!(
                        decl["collision_shapes"]["values"]
                            .as_object()
                            .unwrap()
                            .len(),
                        variants
                    );
                }
            }
        }
        assert!(count >= 400, "{count} mounting variants");
    }

    #[test]
    fn imported_attachment_boxes_cover_every_pose_and_size() {
        let dir = scratch("attachments");
        fix("simulated", &dir).unwrap();
        for (block, count) in [
            ("spring", 18),
            ("torsion_spring", 6),
            ("redstone_inductor", 4),
            ("rope_winch", 12),
            ("rope_connector", 12),
        ] {
            let path = dir.join(format!("data/simulated/horizon/block/{block}.json"));
            let shapes = &read_json(&path).unwrap()["shapes"];
            let values = shapes["values"].as_object().unwrap();
            assert_eq!(values.len(), count);
            if block == "redstone_inductor" {
                assert_eq!(shapes["properties"], json!(["facing"]));
                assert_eq!(values["north"], values["south"]);
                assert_eq!(values["west"], values["east"]);
                assert_eq!(
                    values["north"][1],
                    json!([0.25, 0.125, 0.3125, 0.75, 0.375, 0.6875])
                );
                assert_eq!(
                    values["east"][1],
                    json!([0.3125, 0.125, 0.25, 0.6875, 0.375, 0.75])
                );
            }
            if block == "spring" {
                assert_eq!(shapes["properties"], json!(["facing", "size"]));
                assert_eq!(
                    values["north,small"],
                    json!([[0.3125, 0.3125, 0.75, 0.6875, 0.6875, 1.0]])
                );
            }
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn upgrades_stackable_launcher_to_a_durable_tool() {
        let dir = scratch("launcher");
        let path = dir.join("data/simulated/horizon/item/plunger_launcher.json");
        write_json(&path, &json!({"template": "minecraft:stick"})).unwrap();
        fix("simulated", &dir).unwrap();
        let item = read_json(&path).unwrap();
        assert_eq!(item["max_stack_size"], 1);
        assert_eq!(item["components"]["minecraft:max_damage"], 100);
        assert_eq!(item["components"]["minecraft:damage"], 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn fixes_all_three_mods_and_removes_colliding_items() {
        for (mod_id, sample_block, expect_prop, pure_item) in [
            (
                "aeronautics",
                "adjustable_burner",
                "variant",
                "aviators_goggles",
            ),
            (
                "simulated",
                "physics_assembler",
                "face",
                "creative_physics_staff",
            ),
            ("offroad", "wheel_mount", "facing", "large_tire"),
        ] {
            let dir = scratch(mod_id);
            write_json(
                &dir.join(format!("data/{mod_id}/horizon/item/{sample_block}.json")),
                &json!({"template": "minecraft:stick"}),
            )
            .unwrap();

            fix(mod_id, &dir).unwrap();

            let decl =
                read_json(&dir.join(format!("data/{mod_id}/horizon/block/{sample_block}.json")))
                    .expect("block decl exists");
            assert_eq!(decl["template"], "minecraft:polished_andesite");
            assert!(!decl["state_properties"][expect_prop].is_null());
            assert!(
                !dir.join(format!("data/{mod_id}/horizon/item/{sample_block}.json"))
                    .exists(),
                "colliding block item must be removed"
            );
            assert!(
                dir.join(format!("data/{mod_id}/horizon/item/{pure_item}.json"))
                    .is_file(),
                "pure item {pure_item} must exist"
            );
            assert_eq!(fs::read_to_string(dir.join(STAMP)).unwrap(), VERSION);
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn upgrades_recipes_and_strips_neoforge_conditions() {
        let dir = scratch("recipes");
        let jar = dir.join("inner.jar");
        {
            let mut zip = zip::ZipWriter::new(fs::File::create(&jar).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("data/aeronautics/recipe/adjustable_burner.json", opts)
                .unwrap();
            zip.write_all(
                br#"{
                    "type": "minecraft:crafting_shaped",
                    "neoforge:conditions": [{"type": "neoforge:true"}],
                    "key": {"C": {"item": "minecraft:chain"}, "P": {"tag": "c:plates/iron"}},
                    "pattern": ["C", "P"],
                    "result": {"id": "aeronautics:adjustable_burner", "count": 1}
                }"#,
            )
            .unwrap();
            zip.start_file("data/aeronautics/recipe/disabled.json", opts)
                .unwrap();
            zip.write_all(
                br#"{
                    "type": "minecraft:crafting_shapeless",
                    "neoforge:conditions": [{"type": "neoforge:false"}],
                    "ingredients": [{"item": "minecraft:stick"}],
                    "result": {"id": "aeronautics:wooden_propeller", "count": 1}
                }"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }

        fix("aeronautics", &dir).unwrap();
        restore_recipes("aeronautics", &dir, &jar).unwrap();

        let burner =
            read_json(&dir.join("data/aeronautics/recipe/adjustable_burner.json")).unwrap();
        assert!(burner.get("neoforge:conditions").is_none());
        assert_eq!(burner["key"]["C"], "minecraft:iron_chain");
        assert_eq!(burner["key"]["P"], "#c:plates/iron");
        assert!(!dir.join("data/aeronautics/recipe/disabled.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn processing_preserves_typed_liquids_and_filters_unsupported_serializers() {
        let mix = json!({"type":"create:mixing", "heat_requirement":"heated",
            "ingredients":[{"type":"neoforge:tag","amount":500,"tag":"c:water"}],
            "results":[{"id":"aeronautics:levitite_blend","amount":500}]});
        assert_eq!(normalize_recipe(mix.clone()), Some(mix));
        assert!(normalize_recipe(json!({"type":"create:unknown"})).is_none());
        assert!(
            normalize_recipe(json!({"type":"create:mixing",
            "neoforge:conditions":[{"type":"neoforge:false"}]}))
            .is_none()
        );
        let dye = normalize_recipe(json!({"type":"simulated:portable_engine_dyeing"})).unwrap();
        assert_eq!(dye["type"], "tachyon_aeronautics:portable_engine_dyeing");
    }

    #[test]
    fn offline_refresh_adds_uncapped_middle_sections_to_both_auger_blocks() {
        let home = scratch("auger-bounds");
        let dir = home.join(horizon_client::mod_list::DIR).join("simulated");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("horizon-mod.toml"), "").unwrap();
        fs::write(dir.join(STAMP), "24").unwrap();
        refresh_all(&home, None);
        for name in ["auger_shaft", "auger_cog"] {
            let path = dir.join(format!("data/simulated/horizon/block/{name}.json"));
            let decl = read_json(&path).unwrap();
            let sections = &decl["state_properties"]["section"]["values"];
            assert_eq!(sections, &json!(["single", "front", "end", "middle"]));
            assert_eq!(decl["default_state"]["section"], "single");
            let shape = &decl["shapes"];
            assert_eq!(shape["properties"], json!(["axis", "section", "encased"]));
            let variants = shape["values"].as_object().unwrap();
            assert_eq!(variants.len(), 24);
            assert_eq!(
                variants["x,middle,false"],
                json!([[0., 0.0625, 0.0625, 1., 0.9375, 0.9375]])
            );
            assert_eq!(variants["y,middle,true"], json!([[0., 0., 0., 1., 1., 1.]]));
            assert_eq!(
                variants["z,front,false"][1],
                json!([0., 0., 0.875, 1., 1., 1.])
            );
            assert_eq!(
                variants["z,end,false"][1],
                json!([0., 0., 0., 1., 1., 0.125])
            );
        }
        assert_eq!(fs::read_to_string(dir.join(STAMP)).unwrap(), VERSION);
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn simulated_includes_auger_directional_and_accumulator() {
        let specs = simulated_specs();
        for name in [
            "auger_cog",
            "auger_shaft",
            "directional_gearshift",
            "redstone_accumulator",
        ] {
            assert!(specs.iter().any(|s| s.name == name), "missing {name}");
        }
    }

    #[test]
    fn refresh_keeps_one_lever_per_pose_and_stages_the_local_glue_mask() {
        let dir = scratch("assembler");
        let model = |name: &str| {
            model_path(
                &dir,
                "simulated",
                &format!("block/physics_assembler/{name}"),
            )
        };
        let base = json!({"name":"joint", "from":[4,6,5], "to":[12,10,10]});
        let lever = json!({"name":"handle", "from":[7,8,7], "to":[9,15,9]});
        let knob = json!({"name":"knob", "from":[6,15,6], "to":[10,18,10]});
        write_json(&model("block"), &json!({"elements":[base]})).unwrap();
        write_json(&model("lever"), &json!({"elements":[lever, knob]})).unwrap();
        let textures = dir.join("assets/simulated/textures");
        fs::create_dir_all(textures.join("special")).unwrap();
        fs::write(textures.join("special/honey_glue.png"), b"local mask").unwrap();
        for _ in 0..2 {
            fix("simulated", &dir).unwrap();
            let idle = read_json(&model("block")).unwrap();
            let active = read_json(&model("tachyon_active")).unwrap();
            let idle = idle["elements"].as_array().unwrap();
            let active = active["elements"].as_array().unwrap();
            assert_eq!((idle.len(), active.len()), (3, 3));
            assert_eq!(
                read_json(&model("tachyon_base")).unwrap()["elements"],
                json!([idle[0]])
            );
            assert_eq!(idle[0], active[0]);
            for i in 1..=2 {
                assert!(idle[i].get("rotation").is_none());
                assert_eq!(active[i]["rotation"]["angle"], 45.);
                assert_eq!(active[i]["rotation"]["origin"], json!([8, 7, 8]));
            }
            assert_eq!(
                fs::read(textures.join("block/tachyon_honey_glue.png")).unwrap(),
                b"local mask"
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn moving_smart_rotor_separates_hinge_and_blades_on_refresh() {
        let dir = scratch("smart-rotor");
        let path = |part: &str| {
            model_path(
                &dir,
                "aeronautics",
                &format!("block/smart_propeller/{part}"),
            )
        };
        for (i, part) in ["block", "hinge", "propeller", "propeller_reversed"]
            .iter()
            .enumerate()
        {
            write_json(
                &path(part),
                &json!({"elements":[{"from":[0,i,0], "to":[16,i+1,16]}]}),
            )
            .unwrap();
        }
        for _ in 0..2 {
            fix("aeronautics", &dir).unwrap();
            let base = read_json(&path("tachyon_base")).unwrap();
            assert_eq!(base["elements"].as_array().unwrap().len(), 1);
            for (part, y) in [("block", 12.), ("tachyon_reversed", 13.)] {
                let full = read_json(&path(part)).unwrap();
                let elements = full["elements"].as_array().unwrap();
                assert_eq!(elements.len(), 3);
                assert_eq!(elements[1]["from"][1].as_f64(), Some(0.));
                assert_eq!(elements[2]["from"][1].as_f64(), Some(y));
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dyed_sail_inherits_the_display_and_staff_bands_do_not_overlap() {
        let dir = scratch("sail-staff");
        let path = |name| model_path(&dir, "simulated", name);
        let textures = json!({"0":"create:block/sail/canvas_blue", "1":"simulated:block/symmetric_sail/side_blue"});
        write_json(
            &path("block/blue_symmetric_sail"),
            &json!({"textures": textures}),
        )
        .unwrap();
        let ring = path("item/creative_physics_staff/ring");
        write_json(
            &ring,
            &json!({"elements":[{"from":[6,7,6],"to":[10,9,10]}, {"from":[10,7,6],"to":[6,9,10]}]}),
        )
        .unwrap();
        fix("simulated", &dir).unwrap();
        let item = read_json(&path("item/blue_symmetric_sail")).unwrap();
        assert_eq!(item["parent"], "simulated:block/symmetric_sail/item");
        assert_eq!(item["textures"], textures);
        assert_eq!(
            read_json(&ring).unwrap()["elements"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn fix_models_merges_partials_restores_obj_and_normalizes_cuboids() {
        let dir = scratch("models");
        write_json(
            &model_path(&dir, "offroad", "block/wheel_mount/block"),
            &json!({"textures": {"0": "offroad:base"}, "elements": [{"from": [0,0,0], "to": [16,4,16], "faces": {"up": {"texture": "#0"}}}]}),
        )
        .unwrap();
        write_json(
            &model_path(&dir, "offroad", "block/wheel_mount/mount"),
            &json!({"textures": {"0": "offroad:mount"}, "elements": [{"from": [12,4,4], "to": [4,12,12], "faces": {"north": {"texture": "#0"}}}]}),
        )
        .unwrap();
        let tire_obj = dir.join("assets/offroad/models/item/tire/block.obj");
        fs::create_dir_all(tire_obj.parent().unwrap()).unwrap();
        fs::write(&tire_obj, "v 0 0 0\n").unwrap();
        // Simulate a broken v2 overwritten tire JSON
        write_json(
            &model_path(&dir, "offroad", "item/tire/tire"),
            &json!({"parent": "minecraft:block/block", "elements": [{"name": "tachyon:obj_part", "from": [0,0,0], "to": [16,16,16]}]}),
        )
        .unwrap();

        fix("offroad", &dir).unwrap();

        let mount = read_json(&model_path(&dir, "offroad", "block/wheel_mount/block")).unwrap();
        let els = mount["elements"].as_array().unwrap();
        assert_eq!(els.len(), 2);
        assert_eq!(mount["textures"]["p0_0"], "offroad:mount");
        // Inverted [12,4,4]..[4,12,12] normalized to [4,4,4]..[12,12,12]
        assert_eq!(els[1]["from"], json!([4.0, 4.0, 4.0]));
        assert_eq!(els[1]["to"], json!([12.0, 12.0, 12.0]));

        // Second fix() call must remain idempotent
        fix("offroad", &dir).unwrap();
        let mount_again =
            read_json(&model_path(&dir, "offroad", "block/wheel_mount/block")).unwrap();
        assert_eq!(mount_again["elements"].as_array().unwrap().len(), 2);

        let tire = read_json(&model_path(&dir, "offroad", "item/tire/tire")).unwrap();
        assert_eq!(tire["loader"], "neoforge:obj");
        assert_eq!(tire["flip_v"], true);
        assert!(tire.get("elements").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn strips_foreign_create_namespace_and_nested_item_dirs() {
        let dir = scratch("ns-cleanup");
        fs::write(
            dir.join("horizon-mod.toml"),
            "id = \"simulated\"\nname = \"Create Simulated\"\nversion = \"1.3.2\"\napi = \"0.2\"\nside = \"both\"\ncapabilities = [\"registries\"]\nnamespaces = [\"create\"]\n",
        )
        .unwrap();
        write_json(
            &dir.join("data/create/tags/block/brittle.json"),
            &json!({"values": []}),
        )
        .unwrap();
        write_json(
            &dir.join("data/simulated/horizon/item/creative_physics_staff/core.json"),
            &json!({}),
        )
        .unwrap();

        fix("simulated", &dir).unwrap();

        assert!(!dir.join("data/create").exists());
        assert!(
            !dir.join("data/simulated/horizon/item/creative_physics_staff")
                .is_dir()
        );
        assert!(
            dir.join("data/simulated/horizon/item/creative_physics_staff.json")
                .is_file()
        );
        assert!(
            dir.join("data/simulated/horizon/item/honey_glue.json")
                .is_file()
        );
        assert!(
            dir.join("data/simulated/horizon/block/physics_assembler.json")
                .is_file()
        );

        let toml_text = fs::read_to_string(dir.join("horizon-mod.toml")).unwrap();
        assert!(!toml_text.contains("namespaces"));
        assert!(!toml_text.contains("\"create\""));
        let manifest = horizon_mod_package::manifest::Manifest::parse(&toml_text).unwrap();
        let owned: Vec<&str> = manifest.owned_namespaces().collect();
        assert_eq!(owned, vec!["simulated"]);
        let _ = fs::remove_dir_all(&dir);
    }
}
