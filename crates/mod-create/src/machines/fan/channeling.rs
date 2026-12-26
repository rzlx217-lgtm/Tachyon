//! Aquatic Ambitions 2.0.4 channeling in the native Encased Fan.
//! Only the vanilla conduit is handled here. Its active flag is not persisted
//! in block entity NBT, so the fan checks the vanilla shape on current rebuild.

use super::{Host, ItemStack, Pos, fan};
use crate::recipes::{self, Processing};

/// Water in the 3×3×3 volume around an active conduit, including corners.
/// The next layer of ordinary water becomes washing again through `fan::segments`.
pub(super) fn active_at(host: &dyn Host, at: Pos) -> bool {
    if !host
        .recipes_of_type(fan::CHANNELING)
        .iter()
        .any(|raw| raw.json.get("neoforge:conditions").is_none())
    {
        return false;
    }
    neighbourhood(at)
        .any(|centre| host.block(centre) == "minecraft:conduit" && active_shape(host, centre))
}

fn neighbourhood([x, y, z]: Pos) -> impl Iterator<Item = Pos> {
    (-1..=1).flat_map(move |dx| {
        (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| [x + dx, y + dy, z + dz]))
    })
}

/// Same shape as Horizon's `Conduit::update_shape`: the whole central cube
/// must be wet and at least 16 of the 42 distinct frame positions must match.
fn active_shape(host: &dyn Host, [x, y, z]: Pos) -> bool {
    if !neighbourhood([x, y, z]).all(|pos| {
        let block = host.block(pos);
        fan::holds_water(&block, false)
            || host.block_property(pos, "waterlogged").as_deref() == Some("true")
    }) {
        return false;
    }
    let mut count = 0;
    for dx in -2i32..=2 {
        for dy in -2i32..=2 {
            for dz in -2i32..=2 {
                let delta = [dx, dy, dz];
                if !delta.contains(&0) || !delta.iter().any(|n| n.abs() == 2) {
                    continue;
                }
                let block = host.block([x + dx, y + dy, z + dz]);
                if host
                    .block_name_in_tag(&block, "minecraft:conduit_effect_block")
                    .unwrap_or(false)
                {
                    count += 1;
                    if count == 16 {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// The importer resolves optional mods before staging. Refuse an unresolved
/// condition or missing output instead of consuming an item for a partial result.
pub(super) fn recipe(host: &dyn Host, stack: &ItemStack) -> Option<Processing> {
    host.recipes_of_type(fan::CHANNELING)
        .iter()
        .find_map(|raw| {
            let json = &raw.json;
            if json.get("neoforge:conditions").is_some() {
                return None;
            }
            let [input] = json.get("ingredients")?.as_array()?.as_slice() else {
                return None;
            };
            if input.as_str().or_else(|| input.get("item")?.as_str())? != stack.item.as_ref() {
                return None;
            }
            let results = json.get("results")?.as_array()?;
            let recipe = recipes::parse(host, &raw.id, json)?;
            (!results.is_empty() && recipe.results.len() == results.len()).then_some(recipe)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::{
        CustomRecipe, Ingredient, NativeBlockReadError,
        serde_json::{Value, json},
    };
    use crate::machines::fan::{Kind, cell_at, type_can_process, type_process};

    struct World {
        recipes: Vec<CustomRecipe>,
        missing: Option<Pos>,
    }

    impl Host for World {
        fn block(&self, pos: Pos) -> String {
            let [x, y, z] = pos;
            if self.missing == Some(pos) {
                "minecraft:air"
            } else if pos == [0; 3] {
                "minecraft:conduit"
            } else if y == 0 && x.abs().max(z.abs()) == 2 {
                "minecraft:prismarine"
            } else {
                "minecraft:water"
            }
            .to_owned()
        }
        fn block_property(&self, pos: Pos, key: &str) -> Option<String> {
            (pos == [0; 3] && key == "waterlogged").then(|| "true".to_owned())
        }
        fn block_name_in_tag(&self, block: &str, tag: &str) -> Result<bool, NativeBlockReadError> {
            Ok(block == "minecraft:prismarine" && tag == "minecraft:conduit_effect_block")
        }
        fn recipes_of_type(&self, kind: &str) -> &[CustomRecipe] {
            if kind == fan::CHANNELING {
                &self.recipes
            } else {
                &[]
            }
        }
        fn recipe_ingredient(&self, json: &Value) -> Option<Ingredient> {
            Some(Ingredient(mod_api::Ingredient {
                items: [json.as_str()?.to_owned()].into_iter().collect(),
                order: Vec::new(),
                custom: None,
                children: None,
                rule: None,
                display: None,
            }))
        }
        fn recipe_result(&self, json: &Value) -> Option<ItemStack> {
            let id = json.get("id")?.as_str()?;
            (id == "minecraft:heart_of_the_sea").then(|| ItemStack::new(id, 1))
        }
        fn max_stack_size(&self, _: &str) -> Option<u32> {
            Some(64)
        }
    }

    fn world() -> World {
        World {
            recipes: vec![CustomRecipe {
                id: "test:channeling/ocean".into(),
                json: std::sync::Arc::new(json!({
                    "type":fan::CHANNELING,
                    "ingredients":[{"item":"minecraft:ender_eye"}],
                    "results":[{"id":"minecraft:heart_of_the_sea"}]
                })),
            }],
            missing: None,
        }
    }

    #[test]
    fn channeling_requires_the_addon_water_cube_and_sixteen_frame_blocks() {
        let mut host = world();
        let corner = [1, 1, 1];
        assert_eq!(cell_at(&host, corner).kind(), Some(Kind::Channeling));
        assert_eq!(cell_at(&host, [2, 1, 1]).kind(), Some(Kind::Splashing));
        for missing in [[2, 0, 0], [-1, -1, -1], [0; 3]] {
            host.missing = Some(missing);
            assert_eq!(cell_at(&host, corner).kind(), Some(Kind::Splashing));
        }
        host.missing = None;
        host.recipes.clear();
        assert_eq!(cell_at(&host, corner).kind(), Some(Kind::Splashing));
    }

    #[test]
    fn unresolved_recipes_neither_activate_channeling_nor_consume_items() {
        let mut host = world();
        std::sync::Arc::make_mut(&mut host.recipes[0].json)["neoforge:conditions"] = json!([{
            "type":"neoforge:mod_loaded", "modid":"upgrade_aquatic"
        }]);
        assert_eq!(cell_at(&host, [1, 1, 1]).kind(), Some(Kind::Splashing));
        let eyes = ItemStack::new("minecraft:ender_eye", 1);
        assert_eq!(
            type_process(&mut host, "minecraft:overworld", Kind::Channeling, &eyes),
            None
        );
    }

    #[test]
    fn flowing_through_plain_water_replaces_channeling_and_restarts_the_timer() {
        let host = world();
        let flow = fan::segments(3.0, true, |i| cell_at(&host, [i, 1, 1]).kind());
        let first = fan::kind_at_offset(&flow, 3.0, true, 0.5).unwrap();
        let last = fan::kind_at_offset(&flow, 3.0, true, 2.5).unwrap();
        assert_eq!((first, last), (Kind::Channeling, Kind::Splashing));
        let mut progress = fan::Progress::default();
        assert_eq!(fan::decrement(&mut progress, first, 1), 150);
        assert_eq!(progress.kind.as_deref(), Some(fan::CHANNELING));
        assert_eq!(fan::decrement(&mut progress, first, 1), 149);
        assert_eq!(fan::decrement(&mut progress, last, 1), 150);
    }

    #[test]
    fn native_fan_processes_the_whole_stack_and_preserves_unknown_inputs() {
        let mut host = world();
        let kind = cell_at(&host, [1, 1, 1]).kind().unwrap();
        let dimension = "minecraft:overworld";
        let eyes = ItemStack::new("minecraft:ender_eye", 3);
        assert_eq!(type_can_process(&host, dimension, kind, &eyes), Some(true));
        assert_eq!(
            type_process(&mut host, dimension, kind, &eyes),
            Some(vec![ItemStack::new("minecraft:heart_of_the_sea", 3)])
        );
        // The importer emits an item object. Rewritten packs may use the
        // equivalent modern string ingredient as well.
        std::sync::Arc::make_mut(&mut host.recipes[0].json)["ingredients"] =
            json!(["minecraft:ender_eye"]);
        assert_eq!(type_can_process(&host, dimension, kind, &eyes), Some(true));
        let other = ItemStack::new("minecraft:ender_pearl", 1);
        assert_eq!(type_process(&mut host, dimension, kind, &other), None);
        let json = std::sync::Arc::make_mut(&mut host.recipes[0].json);
        json["results"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"missing:output"}));
        assert_eq!(type_process(&mut host, dimension, kind, &eyes), None);
    }
}
