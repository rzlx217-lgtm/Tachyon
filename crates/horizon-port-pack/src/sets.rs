//! NeoForge's set ingredients (`neoforge:compound`, `intersection`, `difference`), which 26.3
//! has no form for, worked out from the jar's own item tags into plain lists of items. A set
//! naming a tag the jar does not define (`c:`, vanilla's, another mod's) is left as it is:
//! its members are not known here.
use crate::zip_intake::Archive;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs::File};

/// Item tags by id, as their `values`.
pub(crate) type Tags = BTreeMap<String, Vec<String>>;

/// The item tags of the jar's own namespace.
pub(crate) fn item_tags(zip: &mut Archive<File>, id: &str) -> Tags {
    let prefix = format!("data/{id}/tags/item/");
    let names: Vec<String> = zip
        .file_names()
        .filter_map(Result::ok)
        .map(|n| n.into_owned())
        .filter(|n| n.starts_with(&prefix) && n.ends_with(".json"))
        .collect();
    let mut budget = crate::entry::Budget::archive();
    let mut tags = Tags::new();
    for name in names {
        let Ok(mut entry) = zip.by_name(&name) else {
            continue;
        };
        let size = entry.size();
        let Ok(bytes) = budget.read(&mut entry, size, crate::entry::MAX_TEXT) else {
            continue;
        };
        let Some(tag) = crate::carry::lenient_json(&bytes) else {
            continue;
        };
        let values = tag["values"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().or_else(|| v["id"].as_str()))
            .map(str::to_owned)
            .collect();
        let path = name[prefix.len()..].trim_end_matches(".json");
        tags.insert(format!("{id}:{path}"), values);
    }
    tags
}

fn members(tags: &Tags, tag: &str, depth: u8, out: &mut Vec<String>) -> Option<()> {
    if depth > 8 {
        return None;
    }
    for value in tags.get(tag)? {
        match value.strip_prefix('#') {
            Some(inner) => members(tags, inner, depth + 1, out)?,
            None if !out.contains(value) => out.push(value.clone()),
            None => {}
        }
    }
    Some(())
}

/// The items an ingredient stands for, when every part of it is known.
fn items(v: &Value, tags: &Tags) -> Option<Vec<String>> {
    let union = |list: &[Value]| {
        let mut out = Vec::new();
        for part in list {
            for item in items(part, tags)? {
                if !out.contains(&item) {
                    out.push(item);
                }
            }
        }
        Some(out)
    };
    match v {
        Value::Array(list) => union(list),
        Value::String(s) => match s.strip_prefix('#') {
            Some(tag) => {
                let mut out = Vec::new();
                members(tags, tag, 0, &mut out).map(|()| out)
            }
            None => Some(vec![s.clone()]),
        },
        Value::Object(o) => match o.get("type").and_then(Value::as_str) {
            Some("neoforge:compound") => union(o.get("children")?.as_array()?),
            Some("neoforge:intersection") => {
                let mut children = o.get("children")?.as_array()?.iter();
                let mut out = items(children.next()?, tags)?;
                for child in children {
                    let other = items(child, tags)?;
                    out.retain(|i| other.contains(i));
                }
                Some(out)
            }
            Some("neoforge:difference") => {
                let mut out = items(o.get("base")?, tags)?;
                let less = items(o.get("subtracted")?, tags)?;
                out.retain(|i| !less.contains(i));
                Some(out)
            }
            Some(_) => None,
            None if o.len() == 1 => match (o.get("item"), o.get("tag")) {
                (Some(Value::String(id)), _) => Some(vec![id.clone()]),
                (_, Some(Value::String(tag))) => items(&json!(format!("#{tag}")), tags),
                _ => None,
            },
            None => None,
        },
        _ => None,
    }
}

/// Whether an ingredient uses one of NeoForge's set types.
fn is_set(v: &Value) -> bool {
    match v {
        Value::Array(list) => list.iter().any(is_set),
        Value::Object(o) => matches!(
            o.get("type").and_then(Value::as_str),
            Some("neoforge:compound" | "neoforge:intersection" | "neoforge:difference")
        ),
        _ => false,
    }
}

/// A recipe's set ingredients as lists of items, in place; whether any was. An empty set is
/// left alone: no recipe takes it.
pub(crate) fn resolve(recipe: &mut Value, tags: &Tags) -> bool {
    let mut changed = false;
    let mut one = |v: &mut Value| {
        if !is_set(v) {
            return;
        }
        if let Some(mut list) = items(v, tags).filter(|l| !l.is_empty()) {
            *v = match list.len() {
                1 => json!(list.remove(0)),
                _ => json!(list),
            };
            changed = true;
        }
    };
    if let Some(key) = recipe.get_mut("key").and_then(Value::as_object_mut) {
        key.values_mut().for_each(&mut one);
    }
    if let Some(list) = recipe.get_mut("ingredients").and_then(Value::as_array_mut) {
        list.iter_mut().for_each(&mut one);
    }
    for field in ["ingredient", "base", "addition", "template"] {
        if let Some(v) = recipe.get_mut(field) {
            one(v);
        }
    }
    changed
}
