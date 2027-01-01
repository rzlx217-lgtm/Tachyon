//! Blocks with block states no vanilla block has (a stack's size, how much of a cake is eaten):
//! without the mod's Java nothing changes those states, so the block takes the template that
//! covers the most of them and its block state file keeps only the resting look of the rest.
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The template covering the most of `properties`, and the ones it lacks. `None` when no
/// template covers any of them: nothing then says what shape the block is.
pub(crate) fn template(
    name: &str,
    properties: &BTreeSet<String>,
) -> Option<(&'static str, Vec<String>)> {
    let all: Vec<&String> = properties.iter().collect();
    // Largest subsets first: a block state file has a handful of properties.
    for keep in (1..all.len()).rev() {
        let mut best: Option<(&'static str, Vec<String>)> = None;
        for mask in 0u32..(1 << all.len().min(16)) {
            if mask.count_ones() as usize != keep {
                continue;
            }
            let kept: BTreeSet<String> = (0..all.len())
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| all[i].clone())
                .collect();
            if let Some(t) = crate::carry::template(name, &kept) {
                let missing = properties.difference(&kept).cloned().collect();
                best.get_or_insert((t, missing));
            }
        }
        if best.is_some() {
            return best;
        }
    }
    None
}

/// The value a state rests at, of those the block state file names.
fn resting(property: &str, values: &BTreeSet<String>) -> String {
    // A block that hides itself rests visible.
    let preferred: &[&str] = match property {
        "visible" => &["true"],
        _ => &["false", "none", "bottom", "lower", "single"],
    };
    if let Some(v) = preferred.iter().find(|v| values.contains(**v)) {
        return (*v).to_owned();
    }
    let number = values.iter().filter_map(|v| v.parse::<i64>().ok()).min();
    number.map_or_else(
        || values.first().cloned().unwrap_or_default(),
        |n| n.to_string(),
    )
}

fn pairs(key: &str) -> impl Iterator<Item = (&str, &str)> {
    key.split(',').filter_map(|p| p.split_once('='))
}

/// `when` with the dropped states at rest: `None` when it can then never hold, an empty
/// object when it always does.
fn rest_condition(when: &Value, rest: &BTreeMap<&str, String>) -> Option<Value> {
    let Some(object) = when.as_object() else {
        return Some(when.clone());
    };
    let mut out = Map::new();
    for (key, value) in object {
        match key.as_str() {
            "OR" | "AND" => {
                let list = value.as_array()?;
                let left: Vec<Value> = list
                    .iter()
                    .filter_map(|c| rest_condition(c, rest))
                    .collect();
                let always = |c: &Value| c.as_object().is_some_and(Map::is_empty);
                if key == "OR" {
                    if left.iter().any(always) {
                        continue;
                    }
                    if left.is_empty() {
                        return None;
                    }
                    out.insert(key.clone(), left.into());
                } else {
                    if left.len() != list.len() {
                        return None;
                    }
                    let left: Vec<Value> = left.into_iter().filter(|c| !always(c)).collect();
                    if !left.is_empty() {
                        out.insert(key.clone(), left.into());
                    }
                }
            }
            property => match rest.get(property) {
                Some(at) => {
                    let text = match value {
                        Value::String(s) => s.clone(),
                        v => v.to_string(),
                    };
                    let (not, text) = match text.strip_prefix('!') {
                        Some(t) => (true, t),
                        None => (false, text.as_str()),
                    };
                    if text.split('|').any(|v| v == at) == not {
                        return None;
                    }
                }
                None => {
                    out.insert(key.clone(), value.clone());
                }
            },
        }
    }
    Some(Value::Object(out))
}

/// Takes `dropped` out of a block state file, showing each at rest; the `property=value`
/// pairs it rests at.
pub(crate) fn states(state: &mut Value, dropped: &[String]) -> Vec<String> {
    let rest: BTreeMap<&str, String> = dropped
        .iter()
        .map(|p| {
            let mut values = BTreeSet::new();
            for key in state["variants"].as_object().into_iter().flatten() {
                values.extend(
                    pairs(key.0)
                        .filter(|(k, _)| k == p)
                        .map(|(_, v)| v.to_owned()),
                );
            }
            collect_when(&state["multipart"], p, &mut values);
            (p.as_str(), resting(p, &values))
        })
        .collect();
    if let Some(variants) = state["variants"].as_object() {
        // Per remaining key, the variant agreeing with the most resting states: not every
        // combination need exist.
        let mut best: BTreeMap<String, (usize, Value)> = BTreeMap::new();
        for (key, variant) in variants {
            let kept: Vec<String> = pairs(key)
                .filter(|(k, _)| !rest.contains_key(k))
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            let score = pairs(key)
                .filter(|(k, v)| rest.get(k).is_some_and(|at| at == v))
                .count();
            let entry = best.entry(kept.join(","));
            let entry = entry.or_insert_with(|| (score, variant.clone()));
            if score > entry.0 {
                *entry = (score, variant.clone());
            }
        }
        state["variants"] = best
            .into_iter()
            .map(|(k, (_, v))| (k, v))
            .collect::<Map<_, _>>()
            .into();
    }
    if let Some(parts) = state.get_mut("multipart").and_then(Value::as_array_mut) {
        parts.retain_mut(|part| {
            let Some(when) = part.get("when") else {
                return true;
            };
            let Some(new) = rest_condition(when, &rest) else {
                return false;
            };
            if let Some(object) = part.as_object_mut() {
                if new.as_object().is_some_and(Map::is_empty) {
                    object.remove("when");
                } else {
                    object.insert("when".into(), new);
                }
            }
            true
        });
    }
    rest.iter().map(|(k, v)| format!("{k}={v}")).collect()
}

/// The values a multipart's conditions name for `property`.
fn collect_when(v: &Value, property: &str, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                match x.as_str() {
                    Some(s) if k == property => {
                        out.extend(s.trim_start_matches('!').split('|').map(str::to_owned));
                    }
                    _ => collect_when(x, property, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_when(x, property, out)),
        _ => {}
    }
}
