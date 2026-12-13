//! Reads recipe JSON in the vanilla 26.x format (and the older 1.20-era fields, which many
//! mods still ship). Unknown recipe types from other mods are read generically so that any
//! new recipe still shows up in the viewer.

use crate::jei::model::*;
use mod_api::serde_json::Value;

#[derive(Debug, PartialEq)]
pub enum ParseError {
    NotJson(String),
    NoType,
    /// The file is a recipe we deliberately skip (e.g. disabled by a load condition).
    Skipped(&'static str),
    Malformed(String),
}

pub fn parse_recipe(id: &Id, text: &str, source: Source) -> Result<Recipe, ParseError> {
    let v: Value =
        mod_api::serde_json::from_str(text).map_err(|e| ParseError::NotJson(e.to_string()))?;
    parse_value(id, &v, source)
}

pub fn parse_value(id: &Id, v: &Value, source: Source) -> Result<Recipe, ParseError> {
    let obj = v
        .as_object()
        .ok_or_else(|| ParseError::Malformed("not an object".into()))?;
    if conditions_false(v) {
        return Err(ParseError::Skipped("load condition false"));
    }
    let kind = Id::parse(
        obj.get("type")
            .and_then(Value::as_str)
            .ok_or(ParseError::NoType)?,
    );

    let mut r = Recipe {
        id: id.clone(),
        kind: kind.clone(),
        category: Category::Crafting,
        shape: Shape::Inputs(vec![]),
        outputs: vec![],
        cook_ticks: None,
        experience: None,
        special: false,
        source,
    };

    match kind.0.as_str() {
        "minecraft:crafting_shaped" => {
            let pattern: Vec<String> = obj
                .get("pattern")
                .and_then(Value::as_array)
                .ok_or_else(|| ParseError::Malformed("shaped recipe without pattern".into()))?
                .iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect();
            let key = obj.get("key").and_then(Value::as_object);
            let height = pattern.len();
            let width = pattern.iter().map(|r| r.chars().count()).max().unwrap_or(0);
            if width == 0 || width > 3 || height > 3 {
                return Err(ParseError::Malformed(format!("pattern {width}x{height}")));
            }
            let mut cells = Vec::with_capacity(width * height);
            for row in &pattern {
                let chars: Vec<char> = row.chars().collect();
                for x in 0..width {
                    let c = chars.get(x).copied().unwrap_or(' ');
                    if c == ' ' {
                        cells.push(None);
                    } else {
                        let ing = key
                            .and_then(|k| k.get(&c.to_string()))
                            .map(ingredient)
                            .ok_or_else(|| ParseError::Malformed(format!("key '{c}' missing")))?;
                        cells.push(Some(ing));
                    }
                }
            }
            r.shape = Shape::Shaped {
                width: width as u8,
                height: height as u8,
                cells,
            };
            r.outputs = result(obj.get("result"), obj.get("count"))
                .into_iter()
                .collect();
        }
        "minecraft:crafting_shapeless" => {
            let ings = obj
                .get("ingredients")
                .and_then(Value::as_array)
                .ok_or_else(|| ParseError::Malformed("shapeless without ingredients".into()))?
                .iter()
                .map(ingredient)
                .collect();
            r.shape = Shape::Shapeless(ings);
            r.outputs = result(obj.get("result"), obj.get("count"))
                .into_iter()
                .collect();
        }
        "minecraft:crafting_transmute" => {
            let input = obj.get("input").map(ingredient).unwrap_or_default();
            let material = obj.get("material").map(ingredient).unwrap_or_default();
            r.shape = Shape::Shapeless(vec![input, material]);
            r.outputs = result(obj.get("result"), None).into_iter().collect();
        }
        "minecraft:smelting"
        | "minecraft:blasting"
        | "minecraft:smoking"
        | "minecraft:campfire_cooking" => {
            r.category = match kind.path() {
                "smelting" => Category::Smelting,
                "blasting" => Category::Blasting,
                "smoking" => Category::Smoking,
                _ => Category::Campfire,
            };
            let default_ticks = match kind.path() {
                "smelting" => 200,
                "campfire_cooking" => 600,
                _ => 100,
            };
            r.shape = Shape::Single(obj.get("ingredient").map(ingredient).unwrap_or_default());
            r.outputs = result(obj.get("result"), None).into_iter().collect();
            r.cook_ticks = Some(
                obj.get("cookingtime")
                    .and_then(Value::as_u64)
                    .map(|t| t as u32)
                    .unwrap_or(default_ticks),
            );
            r.experience = obj
                .get("experience")
                .and_then(Value::as_f64)
                .map(|e| e as f32);
        }
        "minecraft:stonecutting" => {
            r.category = Category::Stonecutting;
            r.shape = Shape::Single(obj.get("ingredient").map(ingredient).unwrap_or_default());
            r.outputs = result(obj.get("result"), obj.get("count"))
                .into_iter()
                .collect();
        }
        "minecraft:smithing_transform" | "minecraft:smithing_trim" => {
            r.category = Category::Smithing;
            let template = obj.get("template").map(ingredient).unwrap_or_default();
            let base = obj.get("base").map(ingredient).unwrap_or_default();
            let addition = obj.get("addition").map(ingredient).unwrap_or_default();
            if kind.path() == "smithing_transform" {
                r.outputs = result(obj.get("result"), None).into_iter().collect();
            } else {
                // Trims keep the base item; JEI shows the base as the output.
                r.outputs = base
                    .items
                    .iter()
                    .map(|i| Stack {
                        item: i.clone(),
                        count: 1,
                        components: None,
                    })
                    .collect();
            }
            r.shape = Shape::Smithing {
                template,
                base,
                addition,
            };
        }
        p if p.starts_with("minecraft:crafting_special_")
            || p == "minecraft:crafting_decorated_pot" =>
        {
            r.special = true;
            r.shape = Shape::Inputs(vec![]);
        }
        _ => {
            // A recipe type from another mod: read the common field names generically.
            r.category = Category::Modded(kind.clone());
            let mut inputs = Vec::new();
            for key in ["ingredients", "inputs", "input", "ingredient", "items"] {
                if let Some(x) = obj.get(key) {
                    match x {
                        Value::Array(a) => inputs.extend(a.iter().map(ingredient)),
                        other => inputs.push(ingredient(other)),
                    }
                }
            }
            if let (Some(pattern), Some(_)) = (obj.get("pattern"), obj.get("key")) {
                // Modded shaped crafting (e.g. a mod's own shaped type) - reuse vanilla logic.
                let mut copy = obj.clone();
                copy.insert(
                    "type".into(),
                    Value::String("minecraft:crafting_shaped".into()),
                );
                if pattern.is_array()
                    && let Ok(mut shaped) = parse_value(id, &Value::Object(copy), r.source.clone())
                {
                    shaped.kind = kind.clone();
                    shaped.category = Category::Modded(kind);
                    return Ok(shaped);
                }
            }
            inputs.retain(|i| !i.is_empty());
            r.shape = Shape::Inputs(inputs);
            for key in ["result", "results", "output", "outputs"] {
                if let Some(x) = obj.get(key) {
                    match x {
                        Value::Array(a) => r
                            .outputs
                            .extend(a.iter().filter_map(|e| result(Some(e), None))),
                        other => r.outputs.extend(result(Some(other), obj.get("count"))),
                    }
                }
            }
            r.cook_ticks = [
                "processingTime",
                "processing_time",
                "cookingtime",
                "time",
                "duration",
            ]
            .iter()
            .find_map(|k| obj.get(*k).and_then(Value::as_u64))
            .map(|t| t as u32);
            if r.outputs.is_empty() && r.inputs().is_empty() {
                return Err(ParseError::Skipped(
                    "modded recipe with no readable inputs or outputs",
                ));
            }
        }
    }
    Ok(r)
}

/// Fabric (`fabric:load_conditions`) and NeoForge (`neoforge:conditions`) conditions that are
/// statically false. Only `false`/`not true` literal conditions can be judged without the game;
/// anything else is assumed to pass (the server's synced list is authoritative anyway).
fn conditions_false(v: &Value) -> bool {
    for key in [
        "neoforge:conditions",
        "fabric:load_conditions",
        "forge:conditions",
    ] {
        if let Some(arr) = v.get(key).and_then(Value::as_array) {
            for c in arr {
                let t = c
                    .get("type")
                    .or_else(|| c.get("condition"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if t.ends_with(":false") {
                    return true;
                }
            }
        }
    }
    false
}

/// Ingredient forms: `"minecraft:stick"`, `"#minecraft:planks"`, `["a","b"]`,
/// `{"item":..}`, `{"tag":..}`, `[{"item":..},{"tag":..}]`, NeoForge `{"type":..,"items":..}`.
pub fn ingredient(v: &Value) -> Ingredient {
    let mut ing = Ingredient::default();
    add_ingredient(v, &mut ing);
    ing
}

fn add_ingredient(v: &Value, ing: &mut Ingredient) {
    match v {
        Value::String(s) => {
            if let Some(t) = s.strip_prefix('#') {
                ing.tags.push(Id::parse(t));
            } else {
                ing.items.push(Id::parse(s));
            }
        }
        Value::Array(a) => a.iter().for_each(|x| add_ingredient(x, ing)),
        Value::Object(o) => {
            if let Some(s) = o.get("item").and_then(Value::as_str) {
                ing.items.push(Id::parse(s));
            }
            if let Some(s) = o.get("id").and_then(Value::as_str) {
                ing.items.push(Id::parse(s));
            }
            if let Some(s) = o.get("tag").and_then(Value::as_str) {
                ing.tags.push(Id::parse(s.trim_start_matches('#')));
            }
            for k in ["items", "children", "ingredients", "ingredient", "base"] {
                if let Some(x) = o.get(k) {
                    add_ingredient(x, ing);
                }
            }
        }
        _ => {}
    }
}

/// Result forms: `{"id":..,"count":..}` (26.x), `{"item":..,"count":..}` (old), `"id"` + `count`.
pub fn result(v: Option<&Value>, count: Option<&Value>) -> Option<Stack> {
    let v = v?;
    let fallback_count = count.and_then(Value::as_u64).unwrap_or(1) as u32;
    match v {
        Value::String(s) => Some(Stack {
            item: Id::parse(s),
            count: fallback_count,
            components: None,
        }),
        Value::Object(o) => {
            let item = o
                .get("id")
                .or_else(|| o.get("item"))
                .and_then(Value::as_str)?;
            let count = o
                .get("count")
                .and_then(Value::as_u64)
                .map(|c| c as u32)
                .unwrap_or(fallback_count);
            let components = o.get("components").map(|c| c.to_string());
            Some(Stack {
                item: Id::parse(item),
                count,
                components,
            })
        }
        _ => None,
    }
}

/// Parses an item tag file (`data/<ns>/tags/item/<path>.json`).
/// Returns (entries that are items, entries that are other tags, replace flag).
pub fn parse_tag(text: &str) -> Option<(Vec<Id>, Vec<Id>, bool)> {
    let v: Value = mod_api::serde_json::from_str(text).ok()?;
    let replace = v.get("replace").and_then(Value::as_bool).unwrap_or(false);
    let mut items = vec![];
    let mut tags = vec![];
    for e in v.get("values")?.as_array()? {
        let s = match e {
            Value::String(s) => s.as_str(),
            Value::Object(o) => match o.get("id").and_then(Value::as_str) {
                Some(s) => s,
                None => continue,
            },
            _ => continue,
        };
        if let Some(t) = s.strip_prefix('#') {
            tags.push(Id::parse(t));
        } else {
            items.push(Id::parse(s));
        }
    }
    Some((items, tags, replace))
}
