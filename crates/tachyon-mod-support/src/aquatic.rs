//! Create Aquatic Ambitions 2.0.4 channeling, one input item per operation.
//! The host detects an active conduit in the air stream and owns processing time,
//! the item registry and the server RNG. This module only processes plain items.

use serde::Deserialize;

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Stack {
    pub id: String,
    pub count: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Product {
    pub id: String,
    #[serde(default = "certain")]
    pub chance: f32,
}

fn certain() -> f32 {
    1.0
}

#[derive(Debug)]
pub struct ChannelingRecipe {
    input: String,
    results: Vec<Product>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProcessError {
    WrongInput,
    InvalidStack,
    OutputFull,
    InvalidDraw,
}

// These are the two ingredient shapes present in the 2.0.4 pack. Reject
// compound alternatives, tags and components until the host can resolve them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    item: String,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Ingredient {
    Direct(Item),
    Compound {
        #[serde(rename = "type")]
        kind: String,
        ingredients: [Item; 1],
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Condition {
    #[serde(rename = "type")]
    kind: String,
    modid: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeData {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, rename = "neoforge:conditions")]
    conditions: Vec<Condition>,
    ingredients: [Ingredient; 1],
    results: Vec<Product>,
}

fn name_part(b: u8) -> bool {
    b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b)
}

fn item_id(id: &str) -> bool {
    id != "minecraft:air"
        && id.split_once(':').is_some_and(|(namespace, path)| {
            !namespace.is_empty()
                && namespace.bytes().all(name_part)
                && !path.is_empty()
                && path.bytes().all(|b| name_part(b) || b == b'/')
        })
}

impl ChannelingRecipe {
    /// Parse one channeling JSON. `Ok(None)` means an optional mod is absent.
    /// Each supported recipe has one ingredient and one or two single-item results.
    pub fn parse(json: &[u8], mod_loaded: impl Fn(&str) -> bool) -> Result<Option<Self>, String> {
        let data: RecipeData = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        if data.kind != "create_aquatic_ambitions:channeling" {
            return Err("expected a channeling recipe".into());
        }
        for condition in &data.conditions {
            if condition.kind != "neoforge:mod_loaded"
                || condition.modid.is_empty()
                || !condition.modid.bytes().all(name_part)
            {
                return Err("unsupported channeling condition".into());
            }
        }
        if !data.conditions.iter().all(|c| mod_loaded(&c.modid)) {
            return Ok(None);
        }
        let [ingredient] = data.ingredients;
        let input = match ingredient {
            Ingredient::Direct(item) => item.item,
            Ingredient::Compound {
                kind,
                ingredients: [item],
            } if kind == "neoforge:compound" => item.item,
            _ => return Err("unsupported channeling ingredient".into()),
        };
        if !item_id(&input)
            || !(1..=2).contains(&data.results.len())
            || data.results.iter().any(|result| {
                !item_id(&result.id) || !(result.chance > 0.0 && result.chance <= 1.0)
            })
        {
            return Err("invalid channeling item, result count or chance".into());
        }
        Ok(Some(Self {
            input,
            results: data.results,
        }))
    }

    pub fn input(&self) -> &str {
        &self.input
    }
    pub fn results(&self) -> &[Product] {
        &self.results
    }

    /// Consume one item and return the number of products inserted. A miss still
    /// consumes the item. Reserve room for *all* possible outputs before drawing
    /// so a blocked fan cannot retry until it gets a preferred roll. The caller
    /// removes a depleted input stack. Output slots here hold 64 plain items each.
    pub fn process(
        &self,
        input: &mut Stack,
        outputs: &mut [Option<Stack>],
        mut roll: impl FnMut() -> f32,
    ) -> Result<usize, ProcessError> {
        if input.id != self.input {
            return Err(ProcessError::WrongInput);
        }
        if !(1..=64).contains(&input.count)
            || outputs
                .iter()
                .flatten()
                .any(|s| !(1..=64).contains(&s.count))
        {
            return Err(ProcessError::InvalidStack);
        }

        // Reserve existing stacks first. Two products can share a slot, or
        // split across slots when only one place is left on the first stack.
        let mut destinations = [0; 2];
        for (i, product) in self.results.iter().enumerate() {
            let fits = |slot: usize| {
                let reserved = i == 1 && destinations[0] == slot;
                match &outputs[slot] {
                    Some(stack) => stack.id == product.id && stack.count < 64 - u8::from(reserved),
                    None => !reserved || self.results[0].id == product.id,
                }
            };
            destinations[i] = (0..outputs.len())
                .filter(|&slot| fits(slot))
                .min_by_key(|&slot| outputs[slot].is_none())
                .ok_or(ProcessError::OutputFull)?;
        }

        let mut produced = [false; 2];
        for (i, product) in self.results.iter().enumerate() {
            if product.chance == 1.0 {
                produced[i] = true;
            } else {
                let draw = roll();
                if !(0.0..1.0).contains(&draw) {
                    return Err(ProcessError::InvalidDraw);
                }
                // Same inclusive comparison as create_kinetics::press::rolls.
                produced[i] = draw <= product.chance;
            }
        }
        input.count -= 1;
        let mut count = 0;
        for (i, product) in self.results.iter().enumerate() {
            if produced[i] {
                outputs[destinations[i]]
                    .get_or_insert_with(|| Stack {
                        id: product.id.clone(),
                        count: 0,
                    })
                    .count += 1;
                count += 1;
            }
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(id: &str, count: u8) -> Stack {
        Stack {
            id: id.to_owned(),
            count,
        }
    }

    fn parse(results: &str) -> Result<ChannelingRecipe, String> {
        let json = format!(
            r#"{{"type":"create_aquatic_ambitions:channeling","ingredients":[{{"item":"test:sample"}}],"results":{results}}}"#
        );
        ChannelingRecipe::parse(json.as_bytes(), |_| false).map(Option::unwrap)
    }

    #[test]
    fn only_matching_nonempty_input_can_produce_a_vanilla_heart() {
        let json = br#"{
            "type":"create_aquatic_ambitions:channeling",
            "ingredients":[{"item":"minecraft:ender_eye"}],
            "results":[{"id":"minecraft:heart_of_the_sea"}]
        }"#;
        let recipe = ChannelingRecipe::parse(json, |_| false).unwrap().unwrap();
        let mut input = stack("minecraft:ender_pearl", 1);
        let mut slots = [None];
        assert_eq!(
            recipe.process(&mut input, &mut slots, || unreachable!()),
            Err(ProcessError::WrongInput)
        );
        assert_eq!(input.count, 1);
        input.id = "minecraft:ender_eye".into();
        assert_eq!(
            recipe.process(&mut input, &mut slots, || unreachable!()),
            Ok(1)
        );
        assert_eq!(
            recipe.process(&mut input, &mut slots, || unreachable!()),
            Err(ProcessError::InvalidStack)
        );
        assert_eq!(slots, [Some(stack("minecraft:heart_of_the_sea", 1))]);
    }

    #[test]
    fn optional_compound_requires_the_requested_mod() {
        let json = br#"{
            "type":"create_aquatic_ambitions:channeling",
            "neoforge:conditions":[{"type":"neoforge:mod_loaded","modid":"optional"}],
            "ingredients":[{"type":"neoforge:compound","ingredients":[{"item":"optional:dried"}]}],
            "results":[{"id":"optional:wet"}]
        }"#;
        assert!(ChannelingRecipe::parse(json, |_| false).unwrap().is_none());
        let recipe = ChannelingRecipe::parse(json, |id| id == "optional")
            .unwrap()
            .unwrap();
        assert_eq!(recipe.input(), "optional:dried");
        let mut input = stack(recipe.input(), 1);
        let mut slots = [None];
        assert_eq!(
            recipe.process(&mut input, &mut slots, || unreachable!()),
            Ok(1)
        );
        assert_eq!(slots, [Some(stack("optional:wet", 1))]);
        assert_eq!(input.count, 0);
    }

    #[test]
    fn blocked_bonus_never_consumes_input_or_randomness() {
        let recipe = parse(r#"[{"id":"test:wet"},{"id":"test:wet","chance":0.25}]"#).unwrap();
        let mut input = stack("test:sample", 2);
        let mut slots = [Some(stack("test:wet", 63)), None];
        assert_eq!(
            recipe.process(&mut input, &mut slots[..1], || unreachable!()),
            Err(ProcessError::OutputFull)
        );
        assert_eq!(input.count, 2);
        assert_eq!(slots[0], Some(stack("test:wet", 63)));
        assert_eq!(recipe.process(&mut input, &mut slots, || 0.25), Ok(2));
        assert_eq!(
            slots,
            [Some(stack("test:wet", 64)), Some(stack("test:wet", 1))]
        );
        assert_eq!(input.count, 1);
        assert_eq!(recipe.process(&mut input, &mut slots, || 0.9), Ok(1));
        assert_eq!(slots[1], Some(stack("test:wet", 2)));
    }

    #[test]
    fn different_products_need_distinct_slots_and_roll_independently() {
        let recipe =
            parse(r#"[{"id":"test:rare","chance":0.1},{"id":"test:common","chance":0.5}]"#)
                .unwrap();
        let mut input = stack("test:sample", 3);
        let mut slots = [None, None];
        assert_eq!(
            recipe.process(&mut input, &mut slots[..1], || unreachable!()),
            Err(ProcessError::OutputFull)
        );
        assert_eq!(recipe.process(&mut input, &mut slots, || 0.8), Ok(0));
        assert_eq!(input.count, 2);
        let mut draws = [0.0, f32::NAN].into_iter();
        assert_eq!(
            recipe.process(&mut input, &mut slots, || draws.next().unwrap()),
            Err(ProcessError::InvalidDraw)
        );
        assert_eq!(slots, [None, None]);
        assert_eq!(input.count, 2);
        assert_eq!(recipe.process(&mut input, &mut slots, || 0.2), Ok(1));
        assert_eq!(slots, [None, Some(stack("test:common", 1))]);
        assert_eq!(recipe.process(&mut input, &mut slots, || 0.01), Ok(2));
        assert_eq!(
            slots,
            [Some(stack("test:rare", 1)), Some(stack("test:common", 2))]
        );
    }

    #[test]
    fn unsupported_data_is_never_silently_simplified() {
        for results in [
            r#"[]"#,
            r#"[{"id":"test:foo","chance":1.1}]"#,
            r#"[{"id":"minecraft:air"}]"#,
            r#"[{"id":"test:foo","count":2}]"#,
            r#"[{"id":"foo"}]"#,
            r#"[{"id":"a:b"},{"id":"a:c"},{"id":"a:d"}]"#,
        ] {
            assert!(parse(results).is_err(), "{results}");
        }
    }
}
