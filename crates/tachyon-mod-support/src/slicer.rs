//! Slice & Dice 4.3.4 converts Farmer's Delight 1.3.4 cutting-board results
//! into Create outputs. This adapter handles one plain input per completed cut.
//! The host supplies the mounted item's tags, speed and per-item stack limits.
use serde::Deserialize;

mod block;
mod storage;
pub use block::{SlicerBlock, SlicerDrive, SlicerInventory, SlicerTick};
pub use storage::{DepotData, DepotGap, SlicerData, SlicerRegistry, SlicerTool};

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

#[derive(Debug, Deserialize)]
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
    input: Ingredient,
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
        Ok(Self::parse_with_tags(bytes)?.filter(|r| matches!(r.input, Ingredient::Item { .. })))
    }

    /// Keep ingredient tags for runtime resolution against the active pack.
    pub fn parse_with_tags(bytes: &[u8]) -> Result<Option<Self>, String> {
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
        let [input] = recipe.ingredients;
        let (Ingredient::Item { item: id } | Ingredient::Tag { tag: id }) = &input;
        if !valid_id(id) {
            return Err("invalid cutting input".into());
        }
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

    /// The item or tag id. Use `matches_input` to check an actual stack.
    pub fn input(&self) -> &str {
        match &self.input {
            Ingredient::Item { item } => item,
            Ingredient::Tag { tag } => tag,
        }
    }
    pub fn matches_input(&self, id: &str, tag_matches: impl Fn(&str, &str) -> bool) -> bool {
        match &self.input {
            Ingredient::Item { item } => item == id,
            Ingredient::Tag { tag } => valid_id(id) && tag_matches(tag, id),
        }
    }
    pub fn tool_tag(&self) -> &str {
        &self.tool_tag
    }
    /// Potential outputs and their independent roll chances.
    pub fn outputs(&self) -> impl Iterator<Item = (&str, u32, f32)> {
        self.result
            .iter()
            .map(|entry| (entry.item.id.as_str(), entry.item.count, entry.chance))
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
        draw: impl FnMut() -> f32,
    ) -> Result<Vec<Product>, String> {
        if !self.matches_input(input_id, |_, _| false) {
            return Err("wrong or empty slicer input".into());
        }
        self.process_matched(count, tool_tag, durability, draw)
    }

    fn process_matched(
        &self,
        count: &mut u32,
        tool_tag: &str,
        durability: &mut u32,
        mut draw: impl FnMut() -> f32,
    ) -> Result<Vec<Product>, String> {
        if !(1..=64).contains(&*count) {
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

/// State at a processing boundary. Components on non-plain input stacks must
/// be handled by the host rather than discarded during conversion to Product.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slicer {
    pub input: Product,
    pub tool_tag: String,
    pub durability: u32,
    pub outputs: Vec<Option<Product>>,
}

fn insert(slots: &mut [Option<Product>], product: &Product, limit: u32) -> Result<(), String> {
    if !(1..=99).contains(&limit) {
        return Err("unavailable slicer product".into());
    }
    let mut left = product.count;
    for stack in slots.iter_mut().flatten().filter(|s| s.id == product.id) {
        let moved = limit.saturating_sub(stack.count).min(left);
        stack.count += moved;
        left -= moved;
        if left == 0 {
            return Ok(());
        }
    }
    for slot in slots.iter_mut().filter(|s| s.is_none()) {
        let moved = limit.min(left);
        *slot = Some(Product {
            id: product.id.clone(),
            count: moved,
        });
        left -= moved;
        if left == 0 {
            return Ok(());
        }
    }
    Err("slicer output blocked".into())
}

impl Slicer {
    /// Complete one cut after the rotation timer fires. Reserve every possible
    /// output before rolling chance units, then commit all changes together.
    pub fn complete(
        &mut self,
        cut: &Cut,
        rpm: f32,
        stack_limit: impl Fn(&str) -> u32,
        draw: impl FnMut() -> f32,
    ) -> Result<(), String> {
        self.complete_with_tags(cut, rpm, |_, _| false, stack_limit, draw)
    }

    /// Resolve the ingredient again when completing a cut. The host supplies
    /// the current mounted tool's tag in `self.tool_tag`.
    pub fn complete_with_tags(
        &mut self,
        cut: &Cut,
        rpm: f32,
        tag_matches: impl Fn(&str, &str) -> bool,
        stack_limit: impl Fn(&str) -> u32,
        draw: impl FnMut() -> f32,
    ) -> Result<(), String> {
        self.complete_into(
            cut,
            rpm,
            tag_matches,
            |slots, item| insert(slots, item, stack_limit(&item.id)),
            draw,
        )
    }

    // The reservation and the actual rolls must use the same slot routing.
    fn complete_into(
        &mut self,
        cut: &Cut,
        rpm: f32,
        tag_matches: impl Fn(&str, &str) -> bool,
        place: impl Fn(&mut [Option<Product>], &Product) -> Result<(), String>,
        draw: impl FnMut() -> f32,
    ) -> Result<(), String> {
        if !rpm.is_finite() || rpm == 0.0 {
            return Err("slicer stopped".into());
        }
        if !cut.matches_input(&self.input.id, tag_matches) {
            return Err("wrong or empty slicer input".into());
        }
        let mut outputs = self.outputs.clone();
        for product in cut.max_outputs() {
            place(&mut outputs, product)?;
        }
        let mut count = self.input.count;
        let mut durability = self.durability;
        let actual = cut.process_matched(&mut count, &self.tool_tag, &mut durability, draw)?;
        outputs.clone_from(&self.outputs);
        for product in actual {
            place(&mut outputs, &product)?;
        }
        self.input.count = count;
        self.durability = durability;
        self.outputs = outputs;
        Ok(())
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
    fn stopped_and_blocked_slicer_preserves_tool_and_inputs_before_any_roll() {
        let cut = Cut::parse(RECIPE.as_bytes()).unwrap().unwrap();
        let mut machine = Slicer {
            input: Product {
                id: "example:plant".into(),
                count: 2,
            },
            tool_tag: "c:tools/knife".into(),
            durability: 1,
            outputs: vec![
                Some(Product {
                    id: "example:leaf".into(),
                    count: 3,
                }),
                None,
            ],
        };
        let before = machine.clone();
        for rpm in [0.0, f32::NAN, 32.0] {
            assert!(
                machine
                    .complete(&cut, rpm, |_| 4, || panic!("draw on failed operation"))
                    .is_err()
            );
            assert_eq!(machine, before);
        }
        machine.outputs.push(None);
        let mut rolls = [0.6, 0.2].into_iter();
        machine
            .complete(&cut, -32.0, |_| 4, || rolls.next().unwrap())
            .unwrap();
        assert_eq!((machine.input.count, machine.durability), (1, 0));
        let stored: Vec<_> = machine
            .outputs
            .iter()
            .flatten()
            .map(|p| (p.id.as_str(), p.count))
            .collect();
        assert_eq!(
            stored,
            [
                ("example:leaf", 4),
                ("example:leaf", 1),
                ("example:seed", 1)
            ]
        );
    }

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
