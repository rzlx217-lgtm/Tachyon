//! Optional real-bundle test. Point TACHYON_AERO_BUNDLE at the unmodified 1.3.3
//! bundle and TACHYON_TEST_RESOURCES at a prepared resources directory.
use super::*;
use horizon_assets::{
    bake::{BlockModelTransform, ModelQuad, bake_block_model},
    model::CuboidModel,
    resolve::{AssetReader, ModelLibrary},
};
use std::{path::PathBuf, sync::Arc};

struct Files {
    mods: PathBuf,
    resources: PathBuf,
}

impl Files {
    fn path(&self, location: &str) -> PathBuf {
        let (ns, path) = location.split_once(':').unwrap();
        let root = if ns == "minecraft" {
            self.resources.clone()
        } else {
            self.mods.join(ns)
        };
        root.join("assets").join(ns).join(path)
    }

    fn collect(&self, models: &mut BTreeMap<String, CuboidModel>, name: &str) {
        if models.contains_key(name) {
            return;
        }
        let (ns, path) = name.split_once(':').unwrap();
        let file = self.path(&format!("{ns}:models/{path}.json"));
        let source = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{} {e}", file.display()));
        let model = CuboidModel::from_json(&source).unwrap_or_else(|e| panic!("{name} {e:?}"));
        let refs = model.referenced_models();
        models.insert(name.to_owned(), model);
        for parent in refs {
            self.collect(models, &parent);
        }
    }

    fn bake(self: &Arc<Self>, name: &str, turns: [u8; 3]) -> Vec<ModelQuad> {
        let mut models = BTreeMap::new();
        self.collect(&mut models, name);
        let library = ModelLibrary::new(models).unwrap().with_assets(self.clone());
        let resolved = library.resolve(name).unwrap();
        let faces = bake_block_model(&resolved, BlockModelTransform::new(turns, false)).unwrap();
        assert!(!faces.is_empty(), "empty {name}");
        for face in &faces {
            assert!(
                face.positions
                    .iter()
                    .flatten()
                    .chain(face.uv.iter().flatten())
                    .all(|n| n.is_finite())
            );
            let sprite = &face.material.sprite;
            assert!(
                !sprite.contains("missing") && !sprite.starts_with('#'),
                "{name} {sprite}"
            );
            let (ns, texture) = sprite.split_once(':').unwrap();
            if ns != "create" {
                let file = self.path(&format!("{ns}:textures/{texture}.png"));
                assert!(file.is_file(), "{name} needs {}", file.display());
            }
        }
        faces
    }
}

impl AssetReader for Files {
    fn read_text(&self, location: &str) -> Option<String> {
        fs::read_to_string(self.path(location)).ok()
    }
}

/// The extra setting lives on the base. The original visual selectors must still
/// resolve to the exact same variant for every possible setting.
fn check_swivel_states(root: &std::path::Path, state: &Value) {
    use horizon_assets::blockstate::{
        BlockStateDefinition,
        bind::{Properties, PropertySchema, PropertyValues, SelectedModels},
    };

    let decl = read_json(&root.join("simulated/data/simulated/horizon/block/swivel_bearing.json"))
        .unwrap();
    assert_eq!(decl["default_state"]["locking"], "locked_default");
    let properties = &decl["state_properties"];
    let modes = [
        "always_locked",
        "locked_default",
        "unlocked_default",
        "always_unlocked",
    ];
    assert_eq!(properties["locking"]["values"], json!(modes));
    let mut schema = PropertySchema::new();
    let mut states = vec![Properties::new()];
    for (name, prop) in properties.as_object().unwrap() {
        let values = match prop["type"].as_str().unwrap() {
            "boolean" => vec!["false".to_owned(), "true".to_owned()],
            "enum" => serde_json::from_value(prop["values"].clone()).unwrap(),
            kind => panic!("unexpected swivel property {name} of type {kind}"),
        };
        let mut next = Vec::new();
        for current in &states {
            for value in &values {
                let mut variant = current.clone();
                variant.insert(name.clone(), value.clone());
                next.push(variant);
            }
        }
        states = next;
        schema.insert(
            name.clone(),
            PropertyValues::Named(values.into_iter().collect()),
        );
    }
    assert_eq!(states.len(), 96);
    let def = BlockStateDefinition::from_json(&state.to_string()).unwrap();
    let variants = def.variants.as_ref().unwrap();
    let bound = def.bind(&schema, &states).unwrap();
    for (mut props, selected) in states.into_iter().zip(bound) {
        let Some(SelectedModels::Variant(index)) = selected else {
            panic!("unbound swivel state {props:?}");
        };
        props.remove("locking");
        let selector: Properties = variants[index]
            .0
            .split(',')
            .map(|pair| {
                let (k, v) = pair.split_once('=').unwrap();
                (k.to_owned(), v.to_owned())
            })
            .collect();
        assert_eq!(selector, props);
    }
}

#[test]
#[ignore = "requires local Aeronautics 1.3.3 bundle and prepared vanilla resources"]
fn imported_aeronautics_133_geometry() {
    let jar = std::env::var_os("TACHYON_AERO_BUNDLE").unwrap();
    let resources = PathBuf::from(std::env::var_os("TACHYON_TEST_RESOURCES").unwrap());
    let root = std::env::temp_dir().join(format!(
        "tachyon-aero-133-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let files = Arc::new(Files {
        mods: root.clone(),
        resources,
    });
    let mut bundle = ZipArchive::new(fs::File::open(jar).unwrap()).unwrap();
    for inner in super::super::fetch::AERONAUTICS.inner {
        let ns = inner.take[0]
            .trim_end_matches('/')
            .strip_prefix("assets/")
            .unwrap();
        let path = root.join(format!("{ns}.jar"));
        let mut zip = bundle.by_name(inner.jar).unwrap();
        std::io::copy(&mut zip, &mut fs::File::create(&path).unwrap()).unwrap();
        let work = root.join(format!("work-{ns}"));
        let check = horizon_port_pack::check::check(&path, &work).unwrap();
        assert_eq!(check.mod_id, ns);
        let dir = root.join(ns);
        fs::rename(work.join("carry"), &dir).unwrap();
        fix(ns, &dir).unwrap();
        restore_recipes(ns, &dir, &path).unwrap();
        let mut reference = ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
        let mut counts = (0, 0, 0);
        for i in 0..reference.len() {
            let mut entry = reference.by_index(i).unwrap();
            let name = entry.name().unwrap().into_owned();
            if !name.starts_with(&format!("data/{ns}/recipe/")) || !name.ends_with(".json") {
                continue;
            }
            let source: Value = serde_json::from_reader(&mut entry).unwrap();
            let saved = read_json(&dir.join(&name)).unwrap_or_else(|| panic!("missing {name}"));
            match source["type"].as_str().unwrap().split(':').next().unwrap() {
                "create" => {
                    assert_eq!(saved, source, "processing data changed for {name}");
                    counts.1 += 1;
                }
                "simulated" => {
                    assert_eq!(saved["type"], "tachyon_aeronautics:portable_engine_dyeing");
                    counts.2 += 1;
                }
                _ => counts.0 += 1,
            }
        }
        assert_eq!(
            counts,
            match ns {
                "aeronautics" => (25, 20, 0),
                "simulated" => (65, 6, 1),
                "offroad" => (7, 0, 0),
                _ => unreachable!(),
            }
        );
        // Repeat the fix as a cache upgrade. No duplicate partials or shifted pivots.
        fix(ns, &dir).unwrap();
    }
    let swivel_tag =
        read_json(&root.join("simulated/data/simulated/tags/block/swivel_bearings.json")).unwrap();
    assert_eq!(swivel_tag["values"], json!(["simulated:swivel_bearing"]));
    let simulated = root.join("simulated/data/simulated");
    let lens = read_json(&simulated.join("tags/item/laser_point_lens.json")).unwrap();
    assert_eq!(lens["values"], json!(["#c:gems/amethyst"]));
    let gem = read_json(&root.join("simulated/data/c/tags/item/gems/amethyst.json")).unwrap();
    assert_eq!(gem["values"], json!(["minecraft:amethyst_shard"]));
    for (block, tag) in [
        ("optical_sensor", "#c:gems/amethyst"),
        ("laser_pointer", "#simulated:laser_point_lens"),
        ("laser_sensor", "#simulated:laser_point_lens"),
    ] {
        let recipe = read_json(&simulated.join(format!("recipe/{block}.json"))).unwrap();
        assert_eq!(recipe["key"]["A"], tag);
    }
    let tags = read_json(&simulated.join("tags/block/docking_connectors.json")).unwrap();
    assert_eq!(
        tags["values"],
        json!([
            "simulated:docking_connector",
            "simulated:paired_docking_connector"
        ])
    );
    let head = read_json(&simulated.join("horizon/block/paired_docking_connector.json")).unwrap();
    assert_eq!(head["item"], false);
    for (ns, block, count, parent) in [
        ("simulated", "swivel_bearing", 24, ""),
        ("simulated", "merging_glue", 6, "block/merging_glue/block"),
        ("simulated", "docking_connector", 24, ""),
        ("simulated", "paired_docking_connector", 6, ""),
        (
            "simulated",
            "swivel_bearing_link_block",
            6,
            "block/swivel_bearing/bearing_plate",
        ),
        ("aeronautics", "levitite_blend", 1, "block/levitite_blend"),
        ("simulated", "spring", 18, ""),
        ("simulated", "rope_winch", 12, ""),
        ("simulated", "rope_connector", 12, ""),
        ("offroad", "borehead_bearing", 12, ""),
        ("offroad", "rockcutting_wheel", 12, ""),
        ("aeronautics", "mounted_potato_cannon", 48, ""),
        ("simulated", "steering_wheel", 16, ""),
        ("simulated", "optical_sensor", 24, ""),
        ("simulated", "laser_sensor", 24, ""),
        ("simulated", "physics_assembler", 12, ""),
        ("aeronautics", "wooden_propeller", 12, ""),
        ("aeronautics", "andesite_propeller", 12, ""),
        ("aeronautics", "smart_propeller", 16, ""),
    ] {
        let json = |path: &str| {
            read_json(&files.path(&format!("{ns}:{path}.json")))
                .unwrap_or_else(|| panic!("missing {ns}:{path}"))
        };
        let state = json(&format!("blockstates/{block}"));
        let variants = state["variants"].as_object().unwrap();
        assert_eq!(variants.len(), count, "{block}");
        if block == "swivel_bearing" {
            check_swivel_states(&root, &state);
        }
        if matches!(block, "rope_winch" | "rope_connector") {
            let dir = root.join("simulated/data/simulated/horizon");
            let decl = read_json(&dir.join(format!("block/{block}.json"))).unwrap();
            let props = &decl["state_properties"];
            assert_eq!(props["axis_along_first"]["type"], "boolean");
            let faces = props["facing"]["values"].as_array().unwrap();
            assert_eq!(faces.len(), 6);
            for facing in faces {
                let facing = facing.as_str().unwrap();
                for along in [false, true] {
                    let key = format!("axis_along_first={along},facing={facing}");
                    assert!(variants.contains_key(&key), "missing {block} {key}");
                }
            }
            if block == "rope_winch" {
                assert!(read_json(&dir.join("item/rope_coupling.json")).is_some());
                let item = json("items/rope_coupling");
                assert_eq!(item["model"]["model"], "simulated:item/rope_coupling");
                assert!(
                    files
                        .path("simulated:textures/item/rope_coupling.png")
                        .is_file()
                );
            }
        }
        if block == "mounted_potato_cannon" {
            let decl = read_json(
                &root.join("aeronautics/data/aeronautics/horizon/block/mounted_potato_cannon.json"),
            )
            .unwrap();
            let props = &decl["state_properties"];
            assert_eq!(props["axis_along_first"]["type"], "boolean");
            assert_eq!(props["blocked"]["type"], "boolean");
            assert_eq!(props["powered"]["type"], "boolean");
            let facings = props["facing"]["values"].as_array().unwrap();
            assert_eq!(facings.len(), 6);
            for facing in facings {
                for along in [false, true] {
                    for blocked in [false, true] {
                        for powered in [false, true] {
                            let key = format!(
                                "axis_along_first={along},blocked={blocked},facing={},powered={powered}",
                                facing.as_str().unwrap(),
                            );
                            assert!(variants.contains_key(&key), "missing cannon state {key}");
                        }
                    }
                }
            }
        }
        if block == "spring" {
            let decl = read_json(&root.join("simulated/data/simulated/horizon/block/spring.json"))
                .unwrap();
            assert_eq!(decl["default_state"]["size"], "medium");
            for facing in ["up", "down", "east", "west", "north", "south"] {
                for (size, prefix) in [("small", "small_"), ("medium", ""), ("large", "large_")] {
                    let key = format!("facing={facing},size={size}");
                    assert_eq!(
                        variants[&key]["model"],
                        format!("simulated:block/spring/{prefix}block")
                    );
                }
            }
        }
        let mut item = None;
        if !parent.is_empty() {
            let def = json(&format!("items/{block}"));
            assert_eq!(def["model"]["type"], "minecraft:model");
            let model = def["model"]["model"].as_str().unwrap();
            assert_eq!(model, format!("{ns}:item/{block}"));
            assert_eq!(
                json(&format!("models/item/{block}"))["parent"],
                format!("{ns}:{parent}")
            );
            item = Some(files.bake(model, [0; 3]));
        }
        for (variant, entry) in variants {
            let model = entry["model"].as_str().unwrap();
            let turns = ["x", "y", "z"].map(|a| (entry[a].as_u64().unwrap_or_default() / 90) as u8);
            let geometry = files.bake(model, turns);
            if matches!(block, "optical_sensor" | "laser_sensor") {
                let id = format!("simulated:{block}");
                let boxes = shapes::block_boxes(&id, variant, false).unwrap();
                for point in geometry.iter().flat_map(|face| face.positions) {
                    assert!(
                        boxes.iter().any(|b| (0..3)
                            .all(|i| { (b[i] - 1e-5..=b[i + 3] + 1e-5).contains(&point[i]) })),
                        "{block} {variant} misses {point:?}"
                    );
                }
            }
            if let Some(item) = &item {
                assert_eq!(model, format!("{ns}:{parent}"));
                assert_eq!(geometry.len(), item.len());
            }
            if block == "physics_assembler" {
                let base = files.bake("simulated:block/physics_assembler/tachyon_base", turns);
                let lever = files.bake("simulated:block/physics_assembler/lever", turns);
                assert!(!base.is_empty() && !lever.is_empty());
                assert_eq!(geometry.len(), base.len() + lever.len(), "{variant}");
            }
            if block == "docking_connector" {
                assert_eq!(
                    model.contains("tachyon_extended"),
                    variant.contains("extended=true")
                );
                assert_eq!(
                    model.ends_with("_powered"),
                    variant.contains("powered=true")
                );
            }
            if block == "paired_docking_connector" {
                assert!(model.ends_with("/tachyon_head"));
                let orientation = match variant.as_str() {
                    "facing=down" => [0, 0, 0],
                    "facing=up" => [2, 0, 0],
                    "facing=south" => [1, 0, 0],
                    "facing=west" => [1, 1, 0],
                    "facing=north" => [1, 2, 0],
                    "facing=east" => [1, 3, 0],
                    _ => panic!("unexpected piston head {variant}"),
                };
                assert_eq!(turns, orientation);
            }
            if block == "swivel_bearing" {
                assert_eq!(
                    model.ends_with("/block_assembled"),
                    variant.contains("assembled=true")
                );
                let base = json(&format!("models/{}", model.split_once(':').unwrap().1));
                assert!(
                    base["elements"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|el| { el["name"] == "tachyon:block/swivel_bearing/ironcog" }),
                    "missing cog on {variant}"
                );
            }
            if block == "rope_winch" {
                let base = json(&format!("models/{}", model.split_once(':').unwrap().1));
                let parts = base["elements"].as_array().unwrap();
                for part in ["shaft", "rope_coil"] {
                    let name = format!("tachyon:block/rope_winch/{part}");
                    assert!(
                        parts.iter().any(|el| el["name"] == name),
                        "missing {part} on {variant}"
                    );
                }
            }
            if block == "steering_wheel" {
                let suffix = if variant.contains("on_floor=true") {
                    "floor"
                } else {
                    "ceiling"
                };
                assert!(model.ends_with(&format!("/tachyon_{suffix}")));
                let doc = json(&format!("models/block/steering_wheel/tachyon_{suffix}"));
                assert_eq!(doc["loader"], "neoforge:composite");
                let wheel = json(&format!(
                    "models/block/steering_wheel/tachyon_wheel_{suffix}"
                ));
                assert_eq!(wheel["loader"], "neoforge:obj");
                assert!(
                    geometry.len() > 100,
                    "{variant} only {} wheel faces",
                    geometry.len()
                );
            }
            if block.ends_with("propeller") {
                assert_eq!(
                    model.ends_with("/tachyon_reversed"),
                    variant.contains("reversed=true")
                );
                let base = files.bake(&format!("{ns}:block/{block}/tachyon_base"), turns);
                assert!(
                    geometry.len() > base.len(),
                    "{block} {variant} missing blades"
                );
                if block == "smart_propeller" {
                    let blade = if variant.contains("reversed=true") {
                        "propeller_reversed"
                    } else {
                        "propeller"
                    };
                    let hinge = files.bake(&format!("{ns}:block/{block}/hinge"), turns);
                    let blades = files.bake(&format!("{ns}:block/{block}/{blade}"), turns);
                    assert_eq!(
                        base.len() + hinge.len() + blades.len(),
                        geometry.len(),
                        "{variant} split rotor should draw every face once"
                    );
                }
                let other = &variants[&variant.replace("reversed=true", "reversed=false")];
                if variant.contains("reversed=true") {
                    let original = files.bake(other["model"].as_str().unwrap(), turns);
                    assert_ne!(original, geometry, "{block} mirrored blades");
                }
            }
        }
        println!("{ns}:{block} baked {count} variants");
    }
    assert!(
        files
            .path("aeronautics:textures/block/tachyon_levitite_blend.png.mcmeta")
            .is_file()
    );
    fs::remove_dir_all(root).unwrap();
}
