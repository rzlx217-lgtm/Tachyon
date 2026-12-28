//! Integrated Dungeons and Structures 1.14.0. Select the active starting pool
//! before rewriting sets, which may precede their structures in the archive.
use crate::{entry, worldgen};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Seek},
};
use tachyon_mod_support::idas::{Start, resolve_start};

const ROOT: &str = "data/idas/worldgen/";

pub(super) struct Starts(BTreeMap<String, Result<String, String>>);

impl Starts {
    pub(super) fn read<R: Read + Seek>(
        zip: &mut zip::ZipArchive<R>,
        names: &BTreeSet<&str>,
        loaded: &dyn Fn(&str) -> bool,
    ) -> Self {
        let mut budget = entry::Budget::new(32 << 20);
        let mut read = |name: &str| {
            let file = zip.by_name(name).map_err(|e| e.to_string())?;
            let size = file.size();
            budget.read(file, size, 1 << 20).map_err(|e| e.to_string())
        };
        let mut starts = BTreeMap::new();
        for &name in names {
            let Some(path) = name
                .strip_prefix("data/idas/worldgen/structure/")
                .and_then(|path| path.strip_suffix(".json"))
            else {
                continue;
            };
            let pool = read(name).and_then(|bytes| {
                let selected = resolve_start(&bytes, loaded, &mut read, |n| names.contains(n))?;
                match selected {
                    Start::MissingMod(id) => Err(format!("requires {id}")),
                    Start::Resolved { pool, .. } => {
                        let v: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                        // The native assembler does not implement these start rules.
                        // Do not permanently place a structure at the wrong height.
                        if matches!(
                            v["type"].as_str(),
                            Some(
                                "integrated_api:nether_structure"
                                    | "integrated_api:over_lava_nether_structure"
                            )
                        ) || v["rotation_fixed"] == true
                            || v["search_for_highest_land"] == true
                            || v.get("land_search_direction").is_some()
                            || v.get("burying_type").is_some()
                            || v.get("allowed_y_range_from_start").is_some()
                        {
                            return Err("unsupported IDAS layout or terrain search".into());
                        }
                        if !matches!(v["size"].as_u64(), Some(0..=20))
                            || !v["start_height"]["absolute"].is_i64()
                            || v.get("max_distance_from_center")
                                .is_some_and(|n| !matches!(n.as_u64(), Some(1..=128)))
                        {
                            return Err("outside native jigsaw bounds".into());
                        }
                        Ok(pool)
                    }
                }
            });
            starts.insert(format!("idas:{path}"), pool);
        }
        Self(starts)
    }

    pub(super) fn rewrite(
        &self,
        name: &str,
        bytes: &mut Vec<u8>,
        report: &mut worldgen::Upgrade,
        tags: &BTreeMap<String, Vec<String>>,
    ) -> Result<(), String> {
        let Some((kind, path)) = name
            .strip_prefix(ROOT)
            .and_then(|s| s.strip_suffix(".json"))
            .and_then(|s| s.split_once('/'))
        else {
            return Ok(());
        };
        if !matches!(kind, "structure" | "structure_set" | "template_pool") {
            return Ok(());
        }
        let mut v: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        match kind {
            "structure" => {
                let pool = self
                    .0
                    .get(&format!("idas:{path}"))
                    .ok_or("unresolved IDAS start")?
                    .as_ref()
                    .map_err(Clone::clone)?;
                if !v.is_object() {
                    return Err("invalid IDAS structure".into());
                }
                v["type"] = "minecraft:jigsaw".into();
                v["start_pool"] = pool.as_str().into();
                let o = v.as_object_mut().unwrap();
                for key in ["required_mods", "change_pool_mods", "new_pool"] {
                    o.remove(key);
                }
                worldgen::start_checks(&mut v, "lowest", &mut report.rules_lost, false);
                terrain(&mut v, report);
            }
            "structure_set" => {
                let entries = v
                    .get_mut("structures")
                    .and_then(Value::as_array_mut)
                    .ok_or("invalid IDAS structure set")?;
                entries.retain(|entry| {
                    entry["structure"].as_str().is_some_and(|id| {
                        !id.starts_with("idas:") || self.0.get(id).is_some_and(Result::is_ok)
                    })
                });
                if entries.is_empty() {
                    return Err("no active structure starts".into());
                }
                if v["placement"]["type"] == "integrated_api:advanced_random_spread" {
                    let placement = &mut v["placement"];
                    worldgen::placement_rules(placement, tags, &mut report.rules_lost);
                    placement["type"] = "minecraft:random_spread".into();
                }
            }
            "template_pool" => {
                // The registry key is the file's path, not the optional `name`.
                let mut mapped = false;
                for entry in v
                    .get_mut("elements")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    let Some(element) = entry.get_mut("element") else {
                        continue;
                    };
                    if element["element_type"]
                        == "integrated_api:integrated_api_single_pool_element"
                    {
                        element["element_type"] = "minecraft:single_pool_element".into();
                        terrain(element, report);
                        for key in ["is_priority", "ignore_bounds"] {
                            if element[key] == true {
                                *report.rules_lost.entry(key.into()).or_default() += 1;
                            }
                        }
                        mapped = true;
                    }
                }
                if !mapped {
                    return Ok(());
                }
            }
            _ => unreachable!(),
        }
        *bytes = serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?;
        report.mapped += 1;
        Ok(())
    }
}

fn terrain(v: &mut Value, report: &mut worldgen::Upgrade) {
    let Some(kernel) = v
        .as_object_mut()
        .and_then(|o| o.remove(worldgen::ENHANCED_TERRAIN))
    else {
        return;
    };
    if kernel["type"] == "integrated_api:none" {
        return;
    }
    if kernel["type"] == "integrated_api:custom"
        && ["kernel_size", "kernel_distance"]
            .into_iter()
            .all(|key| matches!(kernel[key].as_u64(), Some(1..=64)))
    {
        v[worldgen::HORIZON_ENHANCED_TERRAIN] = json!({
            "kernel_size": kernel["kernel_size"], "kernel_distance": kernel["kernel_distance"],
            "top": if kernel["carves"] == true {"carve"} else {"none"},
            "bottom": if kernel["beards"] == true {"bury"} else {"none"},
        });
    } else {
        *report
            .rules_lost
            .entry(worldgen::ENHANCED_TERRAIN.into())
            .or_default() += 1;
    }
}
