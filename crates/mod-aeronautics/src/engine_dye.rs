//! PortableEngineDyeingRecipe. Match occupied slots, then copy the engine's
//! component patch to one engine of the selected colour.
use create_kinetics::belt::DYE_COLORS;
use mod_api::{
    CraftingGrid, CraftingRecipeCodec, CraftingRecipeKind, ItemKey, ItemStack, Registrar,
};

struct EngineDye {
    // The crafting callbacks receive item keys but no host to look up names.
    variants: [(ItemKey, ItemKey); DYE_COLORS.len()],
}

pub(super) fn register(r: &mut dyn Registrar) {
    let variants = DYE_COLORS.map(|color| {
        let engine = r.item_key(&format!("simulated:{color}_portable_engine"));
        let dye = r.item_key(&format!("minecraft:{color}_dye"));
        (engine, dye)
    });
    r.register_crafting_recipe_serializer("portable_engine_dyeing", EngineDye { variants });
}

impl EngineDye {
    fn ingredients(&self, grid: CraftingGrid) -> Option<(ItemStack, ItemKey)> {
        let mut engine = None;
        let mut output = None;
        for stack in grid.cells.into_iter().flatten() {
            let key = stack.item();
            if engine.is_none() && self.variants.iter().any(|&(item, _)| item == key) {
                engine = Some(stack);
            } else if output.is_none() {
                output = Some(self.variants.iter().find(|&&(_, dye)| dye == key)?.0);
            } else {
                return None;
            }
        }
        Some((engine?, output?))
    }
}

impl CraftingRecipeKind for EngineDye {
    type Value = String;

    fn codec(&self) -> Option<CraftingRecipeCodec<String>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, json: &str) -> Result<String, String> {
        let fields: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(json).map_err(|e| e.to_string())?;
        match fields.get("category").map(serde_json::Value::as_str) {
            None => Ok("misc".into()),
            Some(Some(category @ ("misc" | "building" | "redstone" | "equipment"))) => {
                Ok(category.into())
            }
            _ => Err("invalid portable engine crafting category".into()),
        }
    }

    fn write(&self, category: &String) -> Result<String, String> {
        Ok(serde_json::json!({"category":category}).to_string())
    }

    fn matches(&self, _: &String, grid: CraftingGrid) -> bool {
        self.ingredients(grid).is_some()
    }

    fn assemble(&self, _: &String, grid: CraftingGrid) -> Option<ItemStack> {
        let (engine, target) = self.ingredients(grid)?;
        let mut output = ItemStack::of(target);
        if let Some(patch) = engine.components() {
            output.apply_components(patch.as_nbt()).ok()?;
        }
        // The API stores numeric damage outside the raw components patch.
        if let Some(damage) = engine.damage_component() {
            output.set_damage(damage);
        }
        Some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{__private::parts_installation::item_key, Compound, Tag};

    fn recipe() -> EngineDye {
        EngineDye {
            variants: std::array::from_fn(|index| {
                (item_key(index as u32), item_key(16 + index as u32))
            }),
        }
    }

    #[test]
    fn either_order_and_same_colour_preserve_only_the_engine_patch() {
        let recipe = recipe();
        let category = recipe.decode(r#"{"category":"misc"}"#).unwrap();
        assert_eq!(
            recipe.decode(&recipe.write(&category).unwrap()).unwrap(),
            category
        );
        let mut engine = ItemStack::new(item_key(14), 5).unwrap();
        let mut data = Compound::new();
        data.insert("Fuel".into(), Tag::Int(37));
        let mut patch = Compound::new();
        patch.insert("minecraft:block_entity_data".into(), Tag::Compound(data));
        patch.insert("!minecraft:lore".into(), Tag::Compound(Compound::new()));
        engine.set_components(patch).unwrap();
        engine.set_damage(0);
        for color in 0..16 {
            let mut dye = ItemStack::new(item_key(16 + color), 3).unwrap();
            dye.set_damage(9);
            for grid in [
                CraftingGrid::new(1, 2, vec![Some(engine.clone()), Some(dye.clone())]).unwrap(),
                CraftingGrid::new(2, 2, vec![Some(dye), None, None, Some(engine.clone())]).unwrap(),
            ] {
                assert!(recipe.matches(&category, grid.clone()));
                let result = recipe.assemble(&category, grid).unwrap();
                assert_eq!(result.item(), item_key(color));
                assert_eq!(result.count(), 1);
                assert!(result.same_components(&engine));
            }
        }
    }

    #[test]
    fn exactly_one_engine_and_one_dye_slot_are_required() {
        let recipe = recipe();
        let category = recipe.decode("{}").unwrap();
        for keys in [
            &[0][..],
            &[16],
            &[0, 1],
            &[16, 17],
            &[0, 16, 17],
            &[0, 16, 1],
            &[0, 16, 32],
            &[32, 0],
        ] {
            let cells = keys
                .iter()
                .map(|&id| Some(ItemStack::of(item_key(id))))
                .collect();
            let grid = CraftingGrid::new(keys.len() as u32, 1, cells).unwrap();
            assert!(!recipe.matches(&category, grid.clone()));
            assert!(recipe.assemble(&category, grid).is_none());
        }
    }
}
