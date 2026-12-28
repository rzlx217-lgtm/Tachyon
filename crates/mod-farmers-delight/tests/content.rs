//! End-to-end import checks. No game or mod assets are stored in the repository.
#[path = "support/oracle.rs"]
mod oracle;
use horizon_assets::{
    bake::{BlockModelTransform, ModelQuad, bake_block_model},
    blockstate::{
        BlockStateDefinition, VariantSet,
        bind::{Properties, PropertySchema, PropertyValues},
    },
    item_bake::{SpriteLookup, SpriteMask, bake_item_model},
    item_model::ClientItem,
    model::CuboidModel,
    resolve::{GENERATED_MODEL, ModelLibrary},
};
use horizon_mod_package::{Content, Package};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    env, fs,
    io::{Cursor, Read},
    path::PathBuf,
};

struct Assets {
    files: BTreeMap<String, Vec<u8>>,
    resources: PathBuf,
}

impl Assets {
    fn get(&self, path: &str) -> Vec<u8> {
        if path.starts_with("assets/minecraft/") {
            fs::read(self.resources.join(path)).unwrap_or_else(|_| panic!("missing {path}"))
        } else {
            self.files
                .get(path)
                .unwrap_or_else(|| panic!("missing {path}"))
                .clone()
        }
    }

    fn text(&self, path: &str) -> String {
        String::from_utf8(self.get(path)).unwrap()
    }

    fn check_quads(&self, name: &str, quads: &[ModelQuad]) {
        assert!(!quads.is_empty(), "empty mesh {name}");
        for q in quads {
            assert!(
                q.positions
                    .iter()
                    .flatten()
                    .chain(q.uv.iter().flatten())
                    .all(|v| v.is_finite()),
                "nonfinite {name}"
            );
            let (ns, path) = q.material.sprite.split_once(':').unwrap();
            let file = format!("assets/{ns}/textures/{path}.png");
            assert!(
                path != "missingno"
                    && (self.files.contains_key(&file)
                        || (ns == "minecraft" && self.resources.join(&file).is_file())),
                "{name}: {file}"
            );
        }
    }
}

impl SpriteLookup for Assets {
    fn mask(&self, sprite: &str) -> Option<SpriteMask> {
        let (ns, path) = sprite.split_once(':')?;
        let file = format!("assets/{ns}/textures/{path}.png");
        let mut decoder = png::Decoder::new(Cursor::new(self.get(&file)));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        let width = info.width as usize;
        let height = if self.files.contains_key(&format!("{file}.mcmeta")) {
            width
        } else {
            info.height as usize
        };
        let stride = info.color_type.samples();
        assert_eq!(info.height as usize % height, 0, "bad animation {sprite}");
        let frames = buf[..info.buffer_size()]
            .chunks_exact(width * height * stride)
            .map(|frame| {
                frame
                    .chunks_exact(stride)
                    .map(|p| matches!(stride, 2 | 4) && p[stride - 1] == 0)
                    .collect()
            })
            .collect();
        Some(SpriteMask {
            width,
            height,
            frames,
        })
    }
}

// Sample the occupied pixels, independent of how the converter splits each union.
fn check_rope_shapes(content: &Content) {
    let block = |id: &str| content.blocks.iter().find(|b| b.id == id).unwrap();
    let rope = block("farmersdelight:rope");
    let fence = block("farmersdelight:rope_fence");
    let gate = block("farmersdelight:rope_fence_gate");
    assert_eq!(
        rope.properties.sounds.as_deref(),
        Some("minecraft:brown_carpet")
    );
    for b in [rope, fence, gate] {
        let strength = if b.id == rope.id { 0.2 } else { 1.0 };
        assert_eq!(b.properties.hardness, Some(strength));
        assert_eq!(b.properties.explosion_resistance, Some(strength));
    }
    let outline = rope.shapes.as_ref().unwrap();
    let collision = fence.collision_shapes.as_ref().unwrap();
    assert_eq!(rope.shapes, fence.shapes);
    assert!(
        rope.collision_shapes
            .as_ref()
            .unwrap()
            .default
            .as_ref()
            .unwrap()
            .is_empty()
    );
    for (table, height) in [(outline, 16.), (collision, 24.)] {
        assert_eq!(table.property_names(), ["north", "east", "south", "west"]);
        for mask in 0..16 {
            let [n, e, s, w] = [1, 2, 4, 8].map(|bit| mask & bit != 0);
            let key = format!("{n},{e},{s},{w}");
            let parts = &table.values[&key];
            assert!(parts.iter().all(|b| b[1] == 0. && b[4] == height / 16.));
            for x in 0..16 {
                for z in 0..16 {
                    let occupied = parts.iter().any(|b| {
                        let [px, pz] = [x, z].map(|v| (v as f64 + 0.5) / 16.);
                        b[0] <= px && px < b[3] && b[2] <= pz && pz < b[5]
                    });
                    let post_x = matches!(x, 7 | 8);
                    let post_z = matches!(z, 7 | 8);
                    let expected = post_x && post_z
                        || post_x && (if z < 7 { n } else { s })
                        || post_z && (if x < 7 { w } else { e });
                    assert_eq!(occupied, expected, "{key} at {x},{z}");
                }
            }
        }
    }
    assert_eq!(
        gate.open_sound.as_deref(),
        Some("farmersdelight:block.rope_fence_gate.open")
    );
    assert_eq!(
        gate.close_sound.as_deref(),
        Some("farmersdelight:block.rope_fence_gate.close")
    );
    let outline = gate.shapes.as_ref().unwrap();
    let collision = gate.collision_shapes.as_ref().unwrap();
    assert_eq!(outline.property_names(), ["facing"]);
    assert_eq!(collision.property_names(), ["facing", "open"]);
    for face in ["north", "south", "east", "west"] {
        let bounds = |h| {
            match face {
                "north" | "south" => [0., 0., 7., 16., h, 9.],
                _ => [7., 0., 0., 9., h, 16.],
            }
            .map(|v| v / 16.)
        };
        assert_eq!(outline.values[face], [bounds(14.)]);
        assert_eq!(collision.values[&format!("{face},false")], [bounds(24.)]);
        assert!(
            collision
                .values
                .get(&format!("{face},true"))
                .or(collision.default.as_ref())
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
#[ignore = "requires FD_JAR, the generated FD_HMOD and the prepared FD_RESOURCES directory"]
fn verify_tachyon_models() {
    let path = PathBuf::from(env::var_os("FD_HMOD").unwrap());
    let resources = PathBuf::from(env::var_os("FD_RESOURCES").unwrap());
    let package = Package::read(&path).unwrap();
    let content = Content::read(&path, &package.manifest).unwrap();
    for companion in ["create", "createaddition"] {
        let other = Content::declared(companion);
        assert_eq!(
            horizon_mod_package::content::clash(
                (&package.manifest.id, &content.namespaces),
                (companion, &other.namespaces),
            ),
            None,
            "tag contributions must coexist with {companion}"
        );
    }
    assert_eq!(content.blocks.len(), 132);
    check_rope_shapes(&content);
    assert_eq!(
        content.blocks.iter().filter(|b| b.item).count() + content.items.len(),
        184
    );
    let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut files = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        assert!(
            files
                .insert(entry.name().unwrap().into_owned(), bytes)
                .is_none()
        );
    }
    // The launcher's direct JAR importer must produce the same package as
    // the offline builder, including every byte of textures and sound.
    let jar = PathBuf::from(env::var_os("FD_JAR").unwrap());
    // Both converters use the same overlay. Also check the source directly,
    // so a shared regression cannot silently replace the original art.
    let mut source = zip::ZipArchive::new(fs::File::open(&jar).unwrap()).unwrap();
    // Create and Create Crafts & Additions read these contributions from the
    // merged world tags. Keep each resource byte-for-byte from the release JAR.
    for name in [
        "data/create/tags/block/brittle.json",
        "data/create/tags/block/fan_transparent.json",
        "data/create/tags/block/passive_boiler_heaters.json",
        "data/create/tags/item/upright_on_belt.json",
        "data/createaddition/tags/item/plants.json",
        "data/createaddition/tags/item/plant_foods.json",
    ] {
        let mut original = Vec::new();
        source
            .by_name(name)
            .unwrap_or_else(|_| panic!("missing JAR integration tag {name}"))
            .read_to_end(&mut original)
            .unwrap();
        let (_, imported) = files
            .iter()
            .find(|(file, _)| mod_farmers_delight::companion_tag(file).as_deref() == Some(name))
            .unwrap_or_else(|| panic!("missing integration tag {name}"));
        assert_eq!(*imported, original, "changed integration tag {name}");
    }
    // The sound map, fence tags, campfire supports and stove damage come from the JAR.
    for name in [
        "assets/farmersdelight/sounds.json",
        "data/minecraft/tags/block/fences.json",
        "data/minecraft/tags/block/fence_gates.json",
        "data/farmersdelight/tags/block/campfire_signal_smoke.json",
        "data/farmersdelight/damage_type/stove_burn.json",
        "data/minecraft/tags/damage_type/burn_from_stepping.json",
        "data/minecraft/tags/damage_type/is_fire.json",
        "data/minecraft/tags/damage_type/no_knockback.json",
        "data/minecraft/tags/damage_type/panic_environmental_causes.json",
    ] {
        let mut original = Vec::new();
        source
            .by_name(name)
            .unwrap()
            .read_to_end(&mut original)
            .unwrap();
        assert_eq!(files[name], original, "changed gameplay resource {name}");
    }
    let mut counts = [0; 3];
    for index in 0..source.len() {
        let mut entry = source.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        let category = if name.starts_with("assets/farmersdelight/models/block/")
            && name.ends_with(".json")
        {
            0
        } else if name.starts_with("assets/farmersdelight/textures/") && name.ends_with(".png") {
            1
        } else if name.starts_with("assets/farmersdelight/sounds/") && name.ends_with(".ogg") {
            2
        } else {
            continue;
        };
        let mut original = Vec::new();
        entry.read_to_end(&mut original).unwrap();
        assert!(files[&name] == original, "changed original asset {name}");
        counts[category] += 1;
    }
    assert_eq!(counts, [182, 428, 14]);
    println!("Unchanged from JAR: 182 block models, 428 PNGs and 14 sounds");

    // Resolve the release's item fuel data map against its own source tag and
    // compare all declared package items. In particular, data-map removals
    // beat the wooden-cabinet tag and inherited barrel components.
    let mut fuel_data_map = Vec::new();
    source
        .by_name("data/neoforge/data_maps/item/furnace_fuels.json")
        .unwrap()
        .read_to_end(&mut fuel_data_map)
        .unwrap();
    let fuel_data_map: Value = serde_json::from_slice(&fuel_data_map).unwrap();
    let mut expected_fuels = BTreeMap::new();
    for (key, value) in fuel_data_map["values"].as_object().unwrap() {
        let items = if let Some(tag) = key.strip_prefix('#') {
            let (namespace, path) = tag.split_once(':').unwrap();
            let mut bytes = Vec::new();
            source
                .by_name(&format!("data/{namespace}/tags/item/{path}.json"))
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            let tag: Value = serde_json::from_slice(&bytes).unwrap();
            tag["values"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        } else {
            vec![key.to_owned()]
        };
        for id in items {
            expected_fuels.insert(id, value["burn_time"].as_u64().unwrap());
        }
    }
    for id in fuel_data_map["remove"].as_array().unwrap() {
        expected_fuels.remove(id.as_str().unwrap());
    }
    let actual_fuels: BTreeMap<_, _> = content
        .blocks
        .iter()
        .filter(|block| block.item)
        .map(|block| (&block.id, &block.components))
        .chain(
            content
                .items
                .iter()
                .map(|item| (&item.id, &item.components)),
        )
        .filter_map(|(id, components)| {
            components
                .get("minecraft:cooking_fuel")
                .map(|fuel| (id.to_string(), fuel["burn_time"].as_u64().unwrap()))
        })
        .collect();
    assert_eq!(actual_fuels, expected_fuels, "JAR furnace fuel data map");
    assert_eq!(actual_fuels.len(), 24);
    for id in [
        "farmersdelight:crimson_cabinet",
        "farmersdelight:warped_cabinet",
    ] {
        assert!(
            !actual_fuels.contains_key(id),
            "the JAR removes {id} from the wooden cabinet fuel tag"
        );
    }
    let bytes = mod_farmers_delight::import::convert(&jar).unwrap().unwrap();
    let mut direct = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(files.len(), direct.len());
    for (name, expected) in &files {
        let mut actual = Vec::new();
        direct
            .by_name(name)
            .unwrap()
            .read_to_end(&mut actual)
            .unwrap();
        if name.ends_with(".json") && actual != *expected {
            let a: Value = serde_json::from_slice(&actual).unwrap();
            let b: Value = serde_json::from_slice(expected).unwrap();
            assert_eq!(a, b, "{name}");
        } else {
            assert!(actual == *expected, "{name}");
        }
    }
    let assets = Assets { files, resources };
    let mut models = BTreeMap::new();
    let mut pending: Vec<_> = assets
        .files
        .keys()
        .filter_map(|p| {
            Some(format!(
                "farmersdelight:{}",
                p.strip_prefix("assets/farmersdelight/models/")?
                    .strip_suffix(".json")?
            ))
        })
        .collect();
    let original = pending.len();
    while let Some(id) = pending.pop() {
        if id == GENERATED_MODEL || models.contains_key(&id) {
            continue;
        }
        let (ns, path) = id.split_once(':').unwrap();
        let file = format!("assets/{ns}/models/{path}.json");
        let model =
            CuboidModel::from_json(&assets.text(&file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        pending.extend(model.referenced_models());
        models.insert(id, model);
    }
    let library = ModelLibrary::with_item_generator(models).unwrap();
    let mut item_count = 0;
    for name in assets
        .files
        .keys()
        .filter(|s| s.starts_with("assets/farmersdelight/items/"))
    {
        let text = assets.text(name);
        ClientItem::from_json(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        let json: Value = serde_json::from_str(&text).unwrap();
        let id = json["model"]["model"].as_str().unwrap();
        library.resolve(id).unwrap_or_else(|e| panic!("{id}: {e}"));
        let item = bake_item_model(&library, &assets, id).unwrap();
        assets.check_quads(id, &item.quads);
        for t in item.transforms.iter().flatten() {
            assert!(
                t.rotation
                    .iter()
                    .chain(&t.translation)
                    .chain(&t.scale)
                    .all(|v| v.is_finite()),
                "{id}"
            );
            assert!(!t.scale.contains(&0.), "collapsed transform {id}");
        }
        item_count += 1;
    }
    assert_eq!(item_count, 184);

    let facts: Value =
        serde_json::from_slice(&fs::read(assets.resources.join("facts.json")).unwrap()).unwrap();
    let mut templates: BTreeMap<String, Vec<Properties>> = BTreeMap::new();
    for state in facts["states"].as_array().unwrap() {
        let props = state[4]
            .get("properties")
            .map(|v| serde_json::from_value(v.clone()).unwrap())
            .unwrap_or_default();
        templates
            .entry(state[0].as_str().unwrap().to_string())
            .or_default()
            .push(props);
    }
    let mut total = 0;
    let mut baked = 0;
    let mut signs = 0;
    let mut oracle = env::var_os("FD_ORACLE").map(oracle::Oracle::load);
    let stove = content
        .blocks
        .iter()
        .find(|b| b.id == "farmersdelight:stove")
        .unwrap();
    assert_eq!(stove.default_state["lit"], "false");
    assert_eq!(stove.default_state["facing"], "north");
    let salad = content
        .blocks
        .iter()
        .find(|b| b.id == "farmersdelight:gleaming_salad_block")
        .unwrap();
    let pixels = |coords: [f64; 6]| coords.map(|v| v / 16.);
    let net = content
        .blocks
        .iter()
        .find(|b| b.id == "farmersdelight:safety_net")
        .unwrap();
    assert_eq!(net.template, "minecraft:waxed_copper_grate");
    assert_eq!(net.default_state["waterlogged"], "false");
    assert_eq!(net.shapes, net.collision_shapes);
    assert_eq!(
        net.shapes.as_ref().unwrap().default.as_deref().unwrap(),
        [pixels([0., 7., 0., 16., 9., 16.])]
    );
    // MushroomColonyBlock.getShape grows in two-pixel steps with no collision.
    for color in ["red", "brown"] {
        let id = format!("farmersdelight:{color}_mushroom_colony");
        let colony = content.blocks.iter().find(|b| b.id == id).unwrap();
        let outline = colony.shapes.as_ref().unwrap();
        for (age, expected) in [
            ("0", [4., 0., 4., 12., 8., 12.]),
            ("1", [3., 0., 3., 13., 10., 13.]),
            ("2", [2., 0., 2., 14., 12., 14.]),
            ("3", [1., 0., 1., 15., 14., 15.]),
        ] {
            assert_eq!(outline.values[age], [pixels(expected)], "{id} age={age}");
        }
        assert!(
            colony
                .collision_shapes
                .as_ref()
                .unwrap()
                .default
                .as_ref()
                .unwrap()
                .is_empty()
        );
    }
    let rice = content
        .blocks
        .iter()
        .find(|b| b.id == "farmersdelight:rice_bale")
        .unwrap();
    assert_eq!(rice.properties.explosion_resistance, Some(0.5));
    assert_eq!(rice.properties.map_color, Some(18));
    assert_eq!(
        rice.components.get("!minecraft:cooking_fuel"),
        Some(&serde_json::json!({}))
    );
    assert_eq!(rice.default_state["facing"], "up");
    let tatami = content
        .blocks
        .iter()
        .find(|b| b.id == "farmersdelight:tatami")
        .unwrap();
    assert_eq!(tatami.template, "minecraft:white_wool");
    assert_eq!(tatami.default_state["facing"], "down");
    assert_eq!(tatami.default_state["paired"], "false");
    let rug = content
        .blocks
        .iter()
        .find(|b| b.id == "farmersdelight:canvas_rug")
        .unwrap();
    assert_eq!(
        rug.properties.sounds.as_deref(),
        Some("minecraft:grass_block")
    );
    assert_eq!(rug.properties.hardness, Some(0.2));
    assert_eq!(rug.properties.explosion_resistance, Some(0.2));
    for (id, reaction) in [
        ("farmersdelight:full_tatami_mat", "PUSH_PULL"),
        ("farmersdelight:half_tatami_mat", "POPPED"),
    ] {
        let mat = content.blocks.iter().find(|b| b.id == id).unwrap();
        assert_eq!(mat.properties.hardness, Some(0.3), "{id}");
        assert_eq!(mat.properties.explosion_resistance, Some(0.3), "{id}");
        assert_eq!(
            mat.properties.push_reaction.unwrap().name(),
            reaction,
            "{id}"
        );
        let expected = [pixels([0., 0., 0., 16., 2., 16.])];
        assert_eq!(
            mat.shapes.as_ref().unwrap().default.as_deref().unwrap(),
            expected,
            "{id}"
        );
        assert_eq!(
            mat.collision_shapes
                .as_ref()
                .unwrap()
                .default
                .as_deref()
                .unwrap(),
            expected,
            "{id}"
        );
    }
    assert_eq!(salad.shapes, salad.collision_shapes);
    assert_eq!(
        salad.shapes.as_ref().unwrap().default.as_deref().unwrap(),
        [
            pixels([3., 0., 3., 13., 2., 13.]),
            pixels([2., 2., 2., 14., 6., 14.])
        ]
    );
    let rolls = content
        .blocks
        .iter()
        .find(|b| b.id == "farmersdelight:rice_roll_medley_block")
        .unwrap();
    assert_eq!(rolls.shapes, rolls.collision_shapes);
    let tray = rolls.shapes.as_ref().unwrap();
    for facing in ["north", "south"] {
        assert!(tray.values[facing].contains(&pixels([1., 1., 2., 15., 3., 14.])));
    }
    for facing in ["east", "west"] {
        assert!(tray.values[facing].contains(&pixels([2., 1., 1., 14., 3., 15.])));
    }
    let emission = salad.state_light.as_ref().expect("serving-based glow");
    assert_eq!(emission.properties, ["servings"]);
    assert_eq!(
        emission.values,
        [
            ("1".into(), 3),
            ("2".into(), 6),
            ("3".into(), 9),
            ("4".into(), 12)
        ]
        .into()
    );
    assert_eq!(emission.default, Some(0));
    for b in &content.blocks {
        let mut states = templates
            .get(&b.template)
            .unwrap_or_else(|| panic!("{}: {}", b.id, b.template))
            .clone();
        for (k, prop) in &b.state_properties {
            let mut next = Vec::new();
            for state in states {
                for val in prop.values() {
                    let mut m = state.clone();
                    assert!(
                        m.insert(k.clone(), val.into()).is_none(),
                        "{}: duplicate {k}",
                        b.id
                    );
                    next.push(m);
                }
            }
            states = next;
        }
        if b.id.ends_with("_basket") {
            assert_eq!(b.template, "minecraft:shulker_box");
            assert_eq!(states.len(), 24);
            assert_eq!(
                states[0].keys().map(String::as_str).collect::<Vec<_>>(),
                ["enabled", "facing", "waterlogged"]
            );
            assert_eq!(b.default_state["facing"], "up");
            assert_eq!(b.default_state["enabled"], "true");
            assert_eq!(b.default_state["waterlogged"], "false");
            assert_eq!(b.shapes, b.collision_shapes);
            assert_eq!(
                b.interaction_shapes
                    .as_ref()
                    .unwrap()
                    .default
                    .as_deref()
                    .unwrap(),
                [[0., 0., 0., 1., 1., 1.]]
            );
            // BasketBlock.makeHollowCubeShape subtracts this box from a full
            // cube. Compare the occupied volume, independent of how it is split.
            for (face, hole) in [
                ("down", [2, 0, 2, 14, 14, 14]),
                ("up", [2, 2, 2, 14, 16, 14]),
                ("north", [2, 2, 0, 14, 14, 14]),
                ("south", [2, 2, 2, 14, 14, 16]),
                ("west", [0, 2, 2, 14, 14, 14]),
                ("east", [2, 2, 2, 16, 14, 14]),
            ] {
                let walls = &b.shapes.as_ref().unwrap().values[face];
                for i in 0..4096 {
                    let point = [i % 16, (i / 16) % 16, i / 256];
                    let inside = (0..3).all(|j| (hole[j]..hole[j + 3]).contains(&point[j]));
                    let solid = walls.iter().any(|wall| {
                        (0..3).all(|j| {
                            (wall[j]..wall[j + 3]).contains(&((f64::from(point[j]) + 0.5) / 16.0))
                        })
                    });
                    assert_eq!(solid, !inside, "{} {face} {point:?}", b.id);
                }
            }
        }
        if b.id == rice.id {
            assert_eq!(states.len(), 6);
            for face in ["down", "up", "north", "south", "west", "east"] {
                assert!(states.iter().any(|s| s.len() == 1 && s["facing"] == face));
            }
        }
        assert!(
            states
                .iter()
                .any(|s| b.default_state.iter().all(|(k, v)| s.get(k) == Some(v))),
            "{}: bad default",
            b.id
        );
        let schema: PropertySchema = states[0]
            .keys()
            .map(|k| {
                (
                    k.clone(),
                    PropertyValues::Named(states.iter().map(|m| m[k].clone()).collect()),
                )
            })
            .collect();
        let name = b.id.strip_prefix("farmersdelight:").unwrap();
        let file = format!("assets/farmersdelight/blockstates/{name}.json");
        let def = BlockStateDefinition::from_json(&assets.text(&file))
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        let bound = def
            .bind(&schema, &states)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        for (selected, state) in bound.iter().zip(&states) {
            assert!(selected.is_some(), "{name}: unbound {state:?}");
        }
        total += states.len();
        if let Some(wood) = &b.wood_type {
            let hanging = if name.contains("hanging") {
                "hanging/"
            } else {
                ""
            };
            let path = wood.strip_prefix("farmersdelight:").unwrap();
            assets.get(&format!(
                "assets/farmersdelight/textures/entity/signs/{hanging}{path}.png"
            ));
            signs += 1;
        }
        for set in def
            .variants
            .iter()
            .flatten()
            .map(|(_, s)| s)
            .chain(def.multipart.iter().flatten().map(|s| &s.variant))
        {
            let variants: Vec<_> = match set {
                VariantSet::Single(v) => vec![v],
                VariantSet::Weighted(v) => v.iter().map(|(v, _)| v).collect(),
            };
            for v in variants {
                let resolved = library
                    .resolve(&v.model)
                    .unwrap_or_else(|e| panic!("{}: {e}", v.model));
                let quads =
                    bake_block_model(&resolved, BlockModelTransform::new(v.rotations, v.uv_lock))
                        .unwrap();
                assets.check_quads(&v.model, &quads);
                if b.wood_type.is_none()
                    && let Some(check) = &mut oracle
                {
                    check.compare(&v.model, v.rotations, &quads);
                }
                baked += 1;
            }
        }
    }
    if let Some(check) = oracle {
        check.finish();
    }
    assert_eq!(signs, 68);
    println!(
        "{original} model files, {item_count} items, {total} block states, {baked} block variants, {signs} sign blocks"
    );
}
