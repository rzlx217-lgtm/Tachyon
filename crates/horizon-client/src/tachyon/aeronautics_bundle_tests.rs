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
        // Repeat the fix as a cache upgrade. No duplicate partials or shifted pivots.
        fix(ns, &dir).unwrap();
    }
    let swivel_tag = read_json(&root.join("simulated/data/simulated/tags/block/swivel_bearings.json")).unwrap();
    assert_eq!(swivel_tag["values"], json!(["simulated:swivel_bearing"]));
    for (ns, block, count, parent) in [
        ("simulated", "swivel_bearing", 24, ""),
        ("simulated", "merging_glue", 6, "block/merging_glue/block"),
        (
            "simulated",
            "paired_docking_connector",
            1,
            "block/docking_connector/block",
        ),
        (
            "simulated",
            "swivel_bearing_link_block",
            6,
            "block/swivel_bearing/bearing_plate",
        ),
        ("aeronautics", "levitite_blend", 1, "block/levitite_blend"),
        ("simulated", "steering_wheel", 16, ""),
        ("aeronautics", "wooden_propeller", 12, ""),
        ("aeronautics", "andesite_propeller", 12, ""),
        ("aeronautics", "smart_propeller", 8, ""),
    ] {
        let json = |path: &str| {
            read_json(&files.path(&format!("{ns}:{path}.json")))
                .unwrap_or_else(|| panic!("missing {ns}:{path}"))
        };
        let state = json(&format!("blockstates/{block}"));
        let variants = state["variants"].as_object().unwrap();
        assert_eq!(variants.len(), count, "{block}");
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
            if let Some(item) = &item {
                assert_eq!(model, format!("{ns}:{parent}"));
                assert_eq!(geometry.len(), item.len());
            }
            if block == "swivel_bearing" {
                assert_eq!(model.ends_with("/block_assembled"), variant.contains("assembled=true"));
                let base = json(&format!("models/{}", model.split_once(':').unwrap().1));
                assert!(base["elements"].as_array().unwrap().iter().any(|el| {
                    el["name"] == "tachyon:block/swivel_bearing/ironcog"
                }), "missing cog on {variant}");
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
