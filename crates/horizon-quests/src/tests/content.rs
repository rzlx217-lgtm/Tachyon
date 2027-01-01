//! The package's own files beside the code: the manifest, the Quest Book's
//! declaration, model and texture, and the GUI textures the book draws.

use crate::hq_book::{
    CHEVRON_CELL, CHEVRON_SPRITE, DIGIT_CELL, DIGIT_CELLS, DIGIT_SPRITE, MARK_CELL, MARK_CELLS,
    MARK_SPRITE, NODE_SPRITE,
};
use crate::hq_meta::{BOOK_ITEM, BOOK_TEMPLATE, DESCRIPTION, ID, NAME, VERSION, book_components};
use std::path::{Path, PathBuf};

fn content() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tachyon/content/horizon_quests")
}

#[test]
fn the_manifest_names_the_mod_and_its_version() {
    let text = std::fs::read_to_string(content().join("horizon-mod.toml")).unwrap();
    let manifest: toml::Table = text.parse().unwrap();
    assert_eq!(manifest["id"].as_str(), Some(ID));
    assert_eq!(manifest["name"].as_str(), Some(NAME));
    assert_eq!(manifest["version"].as_str(), Some(VERSION));
    assert_eq!(manifest["description"].as_str(), Some(DESCRIPTION));
    assert_eq!(manifest["api"].as_str(), Some("0.2"));
    // The Quest Book is a registry declaration: every player must have the mod.
    assert_eq!(manifest["side"].as_str(), Some("both"));
    // Bundled statically in Tachyon without a `[native]` table so content packs
    // do not need Rust sources on disk.
    assert!(manifest.get("native").is_none());
}

#[test]
fn the_book_is_declared_as_hq_meta_says() {
    let (namespace, path) = BOOK_ITEM.split_once(':').unwrap();
    let file = content()
        .join("data")
        .join(namespace)
        .join("horizon/item")
        .join(format!("{path}.json"));
    let item: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!(item["template"], serde_json::json!(BOOK_TEMPLATE));
    assert_eq!(item["max_stack_size"], serde_json::json!(1));
    let components: serde_json::Map<String, serde_json::Value> =
        book_components().into_iter().collect();
    assert_eq!(item["components"], serde_json::Value::Object(components));
}

#[test]
fn the_book_has_its_model_and_texture() {
    let (namespace, path) = BOOK_ITEM.split_once(':').unwrap();
    let assets = content().join("assets").join(namespace);
    let read = |p: &Path| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    };

    let item = read(&assets.join("items").join(format!("{path}.json")));
    let model_id = format!("{namespace}:item/{path}");
    assert_eq!(item["model"]["model"], serde_json::json!(model_id));

    let model = read(&assets.join("models/item").join(format!("{path}.json")));
    assert_eq!(model["textures"]["layer0"], serde_json::json!(model_id));

    let png = std::fs::read(assets.join("textures/item").join(format!("{path}.png"))).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    // IHDR: 16 x 16, 8-bit RGBA.
    assert_eq!(&png[16..24], &[0, 0, 0, 16, 0, 0, 0, 16]);
    assert_eq!(&png[24..26], &[8, 6]);
}

#[test]
fn the_node_frames_are_where_the_book_draws_them_from() {
    // `horizon_quests:gui/nodes` is `assets/horizon_quests/textures/gui/nodes.png`.
    let (namespace, path) = NODE_SPRITE.split_once(':').unwrap();
    let png = std::fs::read(
        content()
            .join("assets")
            .join(namespace)
            .join("textures")
            .join(format!("{path}.png")),
    )
    .unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    // IHDR: 4 shapes x 4 states of 64 x 64 pixels, 8-bit RGBA.
    assert_eq!(&png[16..24], &[0, 0, 1, 0, 0, 0, 1, 0]);
    assert_eq!(&png[24..26], &[8, 6]);
}

#[test]
fn the_count_digits_are_where_the_book_draws_them_from() {
    let (namespace, path) = DIGIT_SPRITE.split_once(':').unwrap();
    let png = std::fs::read(
        content()
            .join("assets")
            .join(namespace)
            .join("textures")
            .join(format!("{path}.png")),
    )
    .unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    // IHDR: the digits 0 to 9 and "-" side by side, 8-bit RGBA.
    let (w, h) = (
        (DIGIT_CELL[0] * DIGIT_CELLS as f32) as u32,
        DIGIT_CELL[1] as u32,
    );
    assert_eq!(
        &png[16..24],
        &[w.to_be_bytes(), h.to_be_bytes()].concat()[..]
    );
    assert_eq!(&png[24..26], &[8, 6]);
}

#[test]
fn the_signs_are_where_the_book_draws_them_from() {
    let (namespace, path) = MARK_SPRITE.split_once(':').unwrap();
    let png = std::fs::read(
        content()
            .join("assets")
            .join(namespace)
            .join("textures")
            .join(format!("{path}.png")),
    )
    .unwrap();
    // IHDR: the signs side by side, 8-bit RGBA.
    let (w, h) = ((MARK_CELL * MARK_CELLS as f32) as u32, MARK_CELL as u32);
    assert_eq!(
        &png[16..24],
        &[w.to_be_bytes(), h.to_be_bytes()].concat()[..]
    );
    assert_eq!(&png[24..26], &[8, 6]);
}

#[test]
fn the_registry_icon_is_a_small_square_png() {
    // playhorizon.dev asks for a PNG icon of at most 256 KiB.
    let png = std::fs::read(content().join("icon.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[16..24], &[0, 0, 1, 0, 0, 0, 1, 0]);
    assert!(png.len() <= 256 * 1024);
}

#[test]
fn the_line_sheet_is_where_the_book_draws_it_from() {
    let (namespace, path) = CHEVRON_SPRITE.split_once(':').unwrap();
    let png = std::fs::read(
        content()
            .join("assets")
            .join(namespace)
            .join("textures")
            .join(format!("{path}.png")),
    )
    .unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    // IHDR: 16 directions across, 2 rows of them for each of the 5 line
    // colours, and a row of beads; within the 1024 x 512 the game takes.
    let (w, h) = (16 * CHEVRON_CELL as u32, 11 * CHEVRON_CELL as u32);
    assert!(w <= 1024 && h <= 512);
    assert_eq!(
        &png[16..24],
        [w.to_be_bytes(), h.to_be_bytes()].concat().as_slice()
    );
    assert_eq!(&png[24..26], &[8, 6]);
}

/// The width and height of a GUI texture of the content mod.
fn sheet_size(sprite: &str) -> [f32; 2] {
    let (namespace, path) = sprite.split_once(':').unwrap();
    let file = content().join("assets").join(namespace);
    let png = std::fs::read(file.join(format!("textures/{path}.png"))).unwrap();
    [16, 20].map(|at| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as f32)
}

#[test]
fn the_looks_sheets_end_where_their_last_cells_do() {
    use crate::hq_look::{self as look, Glow, Metal, Part};
    // The last glow ends the sheet's width; the hazes are a row under both kinds.
    let [x, y, w, h] = look::glow_cell(Glow::Done, true);
    assert_eq!(
        [x + w, y + h + look::GLOW_CELL],
        sheet_size(look::GLOW_SPRITE)
    );
    // The drawn cogwheel, the last, is in the last row of both sheets.
    let [x, y, w, h] = look::cog_cell(Metal::Blueprint, 0.0);
    for sheet in look::COG_SPRITES {
        let [width, height] = sheet_size(sheet);
        assert!(x + w <= width);
        assert_eq!([look::COG_COLUMNS as f32 * w, y + h], [width, height]);
    }
    // The last part is in the sheet's last row.
    let [width, height] = sheet_size(look::PART_SPRITE);
    let cell = look::PART_CELL * look::PART_SCALE;
    assert_eq!(width, cell * look::PART_COLUMNS as f32);
    let rows = (Part::Rivet as usize / look::PART_COLUMNS + 1) as f32;
    assert_eq!(height, cell * rows);
}

/// The game leaves a larger GUI picture out of its atlas without a word, and
/// the book would miss a part only there.
#[test]
fn every_picture_of_the_book_fits_the_games_atlas() {
    let folder = content().join("assets/horizon_quests/textures/gui");
    let mut seen = 0;
    for file in std::fs::read_dir(folder).unwrap() {
        let name = file.unwrap().file_name().into_string().unwrap();
        let Some(name) = name.strip_suffix(".png") else {
            continue;
        };
        let [w, h] = sheet_size(&format!("horizon_quests:gui/{name}"));
        assert!(w <= 1024.0 && h <= 512.0, "{name}: {w} by {h}");
        seen += 1;
    }
    assert!(seen >= 8, "{seen}");
}
