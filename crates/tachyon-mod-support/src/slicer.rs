//! Slice & Dice 4.3.4 converts Farmer's Delight 1.3.4 cutting-board results
//! into Create outputs. This adapter handles one plain input per completed cut.
//! The host checks rotation, the mounted item's tags and destination space.
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Product {
    pub id: String,
    pub count: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResultEntry {
    item: Product,
    #[serde(default = "certain")]
    chance: f32,
}

fn certain() -> f32 {
    1.0
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Ingredient {
    Item { item: String },
    Tag { tag: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ability {
    #[serde(rename = "type")]
    kind: String,
    action: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolTag {
    tag: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    #[serde(rename = "type")]
    kind: String,
    ingredients: [Ingredient; 1],
    tool: (Ability, ToolTag),
    result: Vec<ResultEntry>,
    #[serde(rename = "sound")]
    _sound: Option<serde::de::IgnoredAny>,
}

#[derive(Debug)]
pub struct Cut {
    input: String,
    tool_tag: String,
    result: Vec<ResultEntry>,
}

fn valid_id(id: &str) -> bool {
    let part = |s: &str| {
        !matches!(s, "" | "." | "..")
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
    };
    id != "minecraft:air"
        && id
            .split_once(':')
            .is_some_and(|(ns, path)| part(ns) && path.split('/').all(part))
}

impl Cut {
    /// Input scope: `data/farmersdelight/recipe/cutting/*.json`. Skip an
    /// unresolved ingredient tag or a tool outside the pack's allowed_tools.
    pub fn parse(bytes: &[u8]) -> Result<Option<Self>, String> {
        let recipe: Recipe = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let (ability, tool) = recipe.tool;
        if recipe.kind != "farmersdelight:cutting" || ability.kind != "farmersdelight:item_ability"
        {
            return Err("unexpected cutting recipe or tool type".into());
        }
        if !matches!(
            (tool.tag.as_str(), ability.action.as_str()),
            ("c:tools/knife", "knife_dig") | ("minecraft:axes", "axe_strip" | "axe_dig")
        ) {
            return Ok(None);
        }
        let input = match recipe.ingredients {
            [Ingredient::Item { item }] if valid_id(&item) => item,
            [Ingredient::Tag { tag }] if valid_id(&tag) => return Ok(None),
            _ => return Err("invalid cutting input".into()),
        };
        if !(1..=3).contains(&recipe.result.len())
            || recipe.result.iter().any(|r| {
                !valid_id(&r.item.id)
                    || !(1..=64).contains(&r.item.count)
                    || !(r.chance > 0.0 && r.chance <= 1.0)
            })
        {
            return Err("invalid cutting results".into());
        }
        Ok(Some(Self {
            input,
            tool_tag: tool.tag,
            result: recipe.result,
        }))
    }

    pub fn input(&self) -> &str {
        &self.input
    }
    pub fn tool_tag(&self) -> &str {
        &self.tool_tag
    }
    /// Reserve space for every possible unit before drawing a single roll.
    pub fn max_outputs(&self) -> impl Iterator<Item = &Product> {
        self.result.iter().map(|r| &r.item)
    }

    /// The pack consumes one use from a plain damageable tool per operation.
    /// `tool_tag` comes from the host registry for the actual mounted tool.
    pub fn process(
        &self,
        input_id: &str,
        count: &mut u32,
        tool_tag: &str,
        durability: &mut u32,
        mut draw: impl FnMut() -> f32,
    ) -> Result<Vec<Product>, String> {
        if input_id != self.input || !(1..=64).contains(&*count) {
            return Err("wrong or empty slicer input".into());
        }
        if tool_tag != self.tool_tag || *durability == 0 {
            return Err("wrong or broken slicer tool".into());
        }
        let mut products = Vec::with_capacity(self.result.len());
        for entry in &self.result {
            let mut item = entry.item.clone();
            // Create ProcessingOutput rolls each chance unit independently,
            // including equality. Guaranteed results do not consume any rolls.
            if entry.chance < 1.0 {
                for _ in 0..entry.item.count {
                    let roll = draw();
                    if !(0.0..1.0).contains(&roll) {
                        return Err("invalid slicer roll".into());
                    }
                    if roll > entry.chance {
                        item.count -= 1;
                    }
                }
            }
            if item.count > 0 {
                products.push(item);
            }
        }
        *count -= 1;
        *durability -= 1;
        Ok(products)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECIPE: &str = r#"{
        "type":"farmersdelight:cutting",
        "ingredients":[{"item":"example:plant"}],
        "tool":[{"type":"farmersdelight:item_ability", "action":"knife_dig"},{"tag":"c:tools/knife"}],
        "result":[{"item":{"id":"example:leaf","count":2}},
                  {"item":{"id":"example:seed","count":2},"chance":0.5}]
    }"#;

    #[test]
    fn filter_uses_the_mounted_tool_and_declines_unresolved_ingredients() {
        let axe = RECIPE
            .replace("knife_dig", "axe_strip")
            .replace("c:tools/knife", "minecraft:axes");
        assert_eq!(
            Cut::parse(axe.as_bytes()).unwrap().unwrap().tool_tag(),
            "minecraft:axes"
        );
        let shovel = RECIPE
            .replace("knife_dig", "shovel_dig")
            .replace("c:tools/knife", "minecraft:shovels");
        assert!(Cut::parse(shovel.as_bytes()).unwrap().is_none());
        let tag = RECIPE.replacen("\"item\"", "\"tag\"", 1);
        assert!(Cut::parse(tag.as_bytes()).unwrap().is_none());
        assert!(Cut::parse(RECIPE.replace("0.5", "1.5").as_bytes()).is_err());
    }

    #[test]
    fn rolls_only_chance_units_and_consumes_the_last_tool_use() {
        let cut = Cut::parse(RECIPE.as_bytes()).unwrap().unwrap();
        let (mut count, mut uses) = (2, 1);
        let mut draws = [0.5, 0.8].into_iter();
        let out = cut
            .process(cut.input(), &mut count, cut.tool_tag(), &mut uses, || {
                draws.next().unwrap()
            })
            .unwrap();
        assert_eq!(
            out[0],
            Product {
                id: "example:leaf".into(),
                count: 2
            }
        );
        assert_eq!(
            out[1],
            Product {
                id: "example:seed".into(),
                count: 1
            }
        );
        assert!(
            cut.process(
                cut.input(),
                &mut count,
                cut.tool_tag(),
                &mut uses,
                || unreachable!()
            )
            .is_err()
        );
        assert_eq!((count, uses), (1, 0));
    }

    #[test]
    fn wrong_tool_or_bad_draw_preserves_input_and_durability() {
        let cut = Cut::parse(RECIPE.as_bytes()).unwrap().unwrap();
        let (mut count, mut uses) = (4, 9);
        assert!(
            cut.process(
                cut.input(),
                &mut count,
                "minecraft:axes",
                &mut uses,
                || unreachable!()
            )
            .is_err()
        );
        assert!(
            cut.process(cut.input(), &mut count, cut.tool_tag(), &mut uses, || {
                f32::NAN
            })
            .is_err()
        );
        assert_eq!((count, uses), (4, 9));
    }
}
