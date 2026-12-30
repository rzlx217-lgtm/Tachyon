use super::*;
use horizon_port_pack::carry::{renamed_ids, upgrade_recipe};

// Only evaluate Aviate constants from this pinned beta. Preserve dependency
// predicates for the pack loader to evaluate against the active mod set.
fn convert(mut recipe: Value, alias: Option<&str>) -> Result<Option<Value>, String> {
    let conditions = recipe
        .as_object_mut()
        .and_then(|r| r.remove("neoforge:conditions"))
        .ok_or("missing conditions")?;
    let mut keep = Vec::new();
    for condition in conditions.as_array().ok_or("invalid conditions")? {
        match condition["type"].as_str() {
            Some("neoforge:mod_loaded") => keep.push(condition),
            Some("create_aviate:guns_on") => {}
            Some("create_aviate:shown") => match condition["feature"].as_str() {
                Some("landing_gear" | "radiators") => {}
                Some("paper_envelopes" | "skywriter" | "cargo_parachute" | "tanker_saddle") => {
                    return Ok(None);
                }
                _ => return Err(condition.to_string()),
            },
            _ => return Err(condition.to_string()),
        }
    }
    if let Some(id) = alias {
        recipe["result"]["id"] = json!(format!("create_aviate:{id}"));
    }
    renamed_ids(&mut recipe);
    if !upgrade_recipe(&mut recipe) {
        return Err(recipe.to_string());
    }
    if !keep.is_empty() {
        recipe["neoforge:conditions"] = json!(keep);
    }
    Ok(Some(recipe))
}

pub(super) fn stage(work: &Path, dir: &Path) -> Result<(), String> {
    let source = work.join("outside/data/create_aviate/recipe");
    let output = dir.join(DATA).join("recipe");
    for id in ids(&source)? {
        let name = format!("{id}.json");
        if let Some(recipe) = convert(read(&source.join(&name))?, None)? {
            write(&output.join(name), &recipe)?;
        }
    }
    let source = work.join("outside/data/copycats/recipe/stonecutting");
    for id in COPYCATS {
        let name = format!("{id}.json");
        if let Some(recipe) = convert(read(&source.join(&name))?, Some(id))? {
            write(&output.join("stonecutting").join(name), &recipe)?;
        }
    }
    Ok(())
}

pub(super) fn stage_tags(work: &Path, dir: &Path) -> Result<(), String> {
    for (namespace, kind, name) in [
        ("aeronautics", "block", "envelope"),
        ("create", "block", "copycat_allow"),
        ("create", "block", "safe_nbt"),
        ("create", "block", "windmill_sails"),
        ("simulated", "block", "handles"),
        ("electroenergetics", "item", "electrical_panel_attachment"),
        ("sable", "block", "silent_assembly_removal"),
        ("sable", "entity_type", "retain_in_sub_level"),
    ] {
        let folder = if namespace == "sable" {
            "carry"
        } else {
            "outside"
        };
        let path = work.join(format!("{folder}/data/{namespace}/tags/{kind}/{name}.json"));
        let mut tag = read(&path)?;
        tag["replace"] = json!(false);
        write(
            &dir.join(DATA)
                .join(format!("tags/{kind}/compat/{namespace}/{name}.json")),
            &tag,
        )?;
    }
    let tags = dir.join("data/c/tags/item");
    for (tag, item) in [
        ("glass_blocks", "minecraft:glass"),
        ("ingots/iron", "minecraft:iron_ingot"),
        ("ingots/zinc", "create:zinc_ingot"),
        ("nuggets/copper", "create:copper_nugget"),
        ("nuggets/iron", "minecraft:iron_nugget"),
        ("nuggets/zinc", "create:zinc_nugget"),
        ("plates/brass", "create:brass_sheet"),
        ("plates/copper", "create:copper_sheet"),
        ("plates/iron", "create:iron_sheet"),
        ("strings", "minecraft:string"),
    ] {
        write(
            &tags.join(format!("{tag}.json")),
            &json!({"replace":false,"values":[{"id":item,"required":false}]}),
        )?;
    }
    for dye in horizon_mod_package::content::DYE_COLORS {
        write(
            &tags.join(format!("dyes/{dye}.json")),
            &json!({"replace":false,"values":[format!("minecraft:{dye}_dye")]}),
        )?;
    }
    Ok(())
}
