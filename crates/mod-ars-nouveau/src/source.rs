//! Clean-room Source automation and crafting rules for Ars Nouveau.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

pub type Pos = [i32; 3];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interaction {
    pub consume: bool,
    pub give: Vec<String>,
    pub message: &'static str,
    pub source: u32,
    pub capacity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceEvent {
    Crop { magic: bool },
    Tree { magic: bool },
    Birth,
    Death,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Craft {
    item: String,
    output: String,
    remaining: u32,
    xp: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Node {
    block: String,
    source: u32,
    capacity: u32,
    item: Option<String>,
    fill: u8,
    craft: Option<Craft>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceWorld {
    nodes: BTreeMap<String, Node>,
    #[serde(skip)]
    recipes: Option<Arc<Recipes>>,
    #[serde(skip)]
    last_tick: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphRecipe {
    pub id: String,
    pub output: String,
    pub experience: u32,
    pub input: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recipes {
    pub glyphs: BTreeMap<String, GlyphRecipe>,
    pub imbuement: BTreeMap<String, Value>,
    pub apparatus: BTreeMap<String, Value>,
    pub enchantment: BTreeMap<String, Value>,
}

impl Recipes {
    pub fn from_resolved_files(files: &[(String, Vec<Vec<u8>>)]) -> Self {
        let mut out = Self::default();
        for (path, layers) in files {
            if !path.contains("data/ars_nouveau/recipe/") {
                continue;
            }
            for bytes in layers {
                let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
                    continue;
                };
                let Some(kind) = value.get("type").and_then(Value::as_str) else {
                    continue;
                };
                let id = path
                    .rsplit('/')
                    .next()
                    .unwrap_or(path)
                    .trim_end_matches(".json")
                    .to_owned();
                match kind {
                    "ars_nouveau:glyph" => {
                        let output = value
                            .pointer("/output/id")
                            .and_then(Value::as_str)
                            .or_else(|| value.pointer("/output/item").and_then(Value::as_str));
                        if let Some(output) = output {
                            let input = value
                                .get("inputs")
                                .and_then(Value::as_array)
                                .map(|v| {
                                    v.iter()
                                        .filter_map(|x| x.get("item").or_else(|| x.get("tag")))
                                        .filter_map(Value::as_str)
                                        .map(str::to_owned)
                                        .collect()
                                })
                                .unwrap_or_default();
                            let experience =
                                value.get("exp").and_then(Value::as_u64).unwrap_or(0) as u32;
                            out.glyphs.insert(
                                id.clone(),
                                GlyphRecipe {
                                    id,
                                    output: output.to_owned(),
                                    experience,
                                    input,
                                },
                            );
                        }
                    }
                    "ars_nouveau:imbuement" => {
                        out.imbuement.insert(id, value);
                    }
                    "ars_nouveau:apparatus" => {
                        out.apparatus.insert(id, value);
                    }
                    "ars_nouveau:enchantment" => {
                        out.enchantment.insert(id, value);
                    }
                    _ => {}
                }
            }
        }
        out
    }
}

fn key(pos: Pos) -> String {
    format!("{},{},{}", pos[0], pos[1], pos[2])
}
fn unkey(s: &str) -> Option<Pos> {
    let mut i = s.split(",").map(str::parse::<i32>);
    Some([i.next()?.ok()?, i.next()?.ok()?, i.next()?.ok()?])
}

fn properties(block: &str) -> (u32, u8) {
    match block {
        "ars_nouveau:source_jar" => (10_000, 0),
        "ars_nouveau:creative_source_jar" => (1_000_000, 0),
        "ars_nouveau:source_relay" => (2_000, 0),
        "ars_nouveau:source_condenser" => (10_000, 0),
        "ars_nouveau:volcanic_sourcelink" | "ars_nouveau:mycelial_sourcelink" => (2_000, 0),
        "ars_nouveau:agronomic_sourcelink" | "ars_nouveau:vitalic_sourcelink" => (2_000, 0),
        "ars_nouveau:alchemical_sourcelink" => (2_000, 0),
        "ars_nouveau:arcane_pedestal" => (1_000, 0),
        "ars_nouveau:imbuement_chamber" => (1_000, 0),
        "ars_nouveau:scribes_table" => (1_000, 0),
        "ars_nouveau:arcane_core" => (1_000, 0),
        _ => (0, 0),
    }
}

pub fn handles(block: &str) -> bool {
    properties(block).0 != 0
        || block.starts_with("ars_nouveau:")
            && matches!(
                block,
                "ars_nouveau:source_jar" | "ars_nouveau:creative_source_jar"
            )
}

impl SourceWorld {
    pub fn set_recipes(&mut self, recipes: Arc<Recipes>) {
        self.recipes = Some(recipes);
    }
    pub fn place(&mut self, pos: Pos, block: &str) -> bool {
        let (capacity, fill) = properties(block);
        if capacity == 0 {
            return false;
        }
        if let Some(old) = self.nodes.get(&key(pos)) {
            return old.block == block;
        }
        self.nodes.insert(
            key(pos),
            Node {
                block: block.to_owned(),
                source: 0,
                capacity,
                item: None,
                fill,
                craft: None,
            },
        );
        true
    }
    pub fn remove(&mut self, pos: Pos) -> Vec<String> {
        let Some(node) = self.nodes.remove(&key(pos)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(item) = node.item {
            out.push(item);
        }
        if let Some(craft) = node.craft {
            out.push(craft.item);
        }
        out
    }
    pub fn positions(&self) -> impl Iterator<Item = Pos> + '_ {
        self.nodes.keys().filter_map(|p| unkey(p))
    }
    pub fn amount(&self, pos: Pos) -> u32 {
        self.nodes.get(&key(pos)).map_or(0, |n| n.source)
    }
    pub fn item(&self, pos: Pos) -> Option<&str> {
        self.nodes.get(&key(pos)).and_then(|n| n.item.as_deref())
    }
    pub fn fill(&self, pos: Pos) -> u8 {
        self.nodes.get(&key(pos)).map_or(0, |n| n.fill)
    }
    pub fn creative_jar(&mut self, pos: Pos, sneaking: bool) -> bool {
        let Some(node) = self.nodes.get_mut(&key(pos)) else {
            return false;
        };
        if node.block != "ars_nouveau:creative_source_jar" {
            return false;
        }
        node.source = if sneaking { 0 } else { node.capacity };
        true
    }
    pub fn interact(&mut self, pos: Pos, block: &str, held: Option<&str>) -> Option<Interaction> {
        if !handles(block) {
            return None;
        }
        let (capacity, _) = properties(block);
        let node = self.nodes.entry(key(pos)).or_insert_with(|| Node {
            block: block.to_owned(),
            source: 0,
            capacity,
            item: None,
            fill: 0,
            craft: None,
        });
        let held = held.unwrap_or("");
        if held.ends_with("source_gem") || held == "ars_nouveau:source" {
            let moved = (node.capacity - node.source).min(1_000);
            node.source += moved;
            return Some(Interaction {
                consume: moved > 0,
                give: Vec::new(),
                message: "tachyon.ars.source",
                source: node.source,
                capacity: node.capacity,
            });
        }
        if held == "ars_nouveau:source_jar" && node.block == "ars_nouveau:arcane_pedestal" {
            return Some(Interaction {
                consume: true,
                give: Vec::new(),
                message: "tachyon.ars.accepted",
                source: node.source,
                capacity: node.capacity,
            });
        }
        if held.is_empty() {
            if let Some(craft) = node.craft.take() {
                if craft.remaining == 0 {
                    return Some(Interaction {
                        consume: false,
                        give: vec![craft.output],
                        message: "tachyon.ars.collected",
                        source: node.source,
                        capacity: node.capacity,
                    });
                }
                node.craft = Some(craft);
            }
            if let Some(item) = node.item.take() {
                return Some(Interaction {
                    consume: false,
                    give: vec![item],
                    message: "tachyon.ars.collected",
                    source: node.source,
                    capacity: node.capacity,
                });
            }
            return Some(Interaction {
                consume: false,
                give: Vec::new(),
                message: "tachyon.ars.empty",
                source: node.source,
                capacity: node.capacity,
            });
        }
        None
    }
    pub fn start_glyph(
        &mut self,
        pos: Pos,
        glyph_item_id: &str,
        available_xp_points: u32,
        creative: bool,
    ) -> Result<u32, &'static str> {
        let Some(node) = self.nodes.get_mut(&key(pos)) else {
            return Err("ars_nouveau.scribes_table.started_crafting");
        };
        if node.block != "ars_nouveau:scribes_table" {
            return Err("ars_nouveau.scribes_table.started_crafting");
        }
        if node.craft.is_some() {
            return Err("tachyon.ars.busy");
        }
        let recipes = self
            .recipes
            .as_ref()
            .ok_or("ars_nouveau.imbuement.norecipe")?;
        let id = glyph_item_id
            .rsplit(':')
            .next()
            .unwrap_or(glyph_item_id)
            .trim_start_matches("glyph_");
        let recipe = recipes
            .glyphs
            .values()
            .find(|r| {
                r.output == glyph_item_id
                    || r.output.ends_with(&format!(":glyph_{id}"))
                    || r.id == id
            })
            .ok_or("ars_nouveau.apparatus.norecipe")?;
        if !creative && available_xp_points < recipe.experience {
            return Err("ars_nouveau.not_enough_exp");
        }
        node.craft = Some(Craft {
            item: glyph_item_id.to_owned(),
            output: recipe.output.clone(),
            remaining: 120,
            xp: recipe.experience,
        });
        Ok(if creative { 0 } else { recipe.experience })
    }
    pub fn glyph_cost(&self, glyph_item_id: &str) -> Option<u32> {
        let recipes = self.recipes.as_ref()?;
        recipes
            .glyphs
            .values()
            .find(|r| r.output == glyph_item_id || r.output.ends_with(glyph_item_id))
            .map(|r| r.experience)
    }
    pub fn glyph_refund(&mut self, pos: Pos) -> u32 {
        self.nodes
            .get_mut(&key(pos))
            .and_then(|n| n.craft.take())
            .map_or(0, |c| c.xp)
    }
    pub fn event(&mut self, pos: Pos, event: SourceEvent) -> bool {
        let Some(node) = self.nodes.get_mut(&key(pos)) else {
            return false;
        };
        let gain = match (&node.block[..], event) {
            ("ars_nouveau:agronomic_sourcelink", SourceEvent::Crop { magic }) => {
                if magic {
                    250
                } else {
                    100
                }
            }
            ("ars_nouveau:vitalic_sourcelink", SourceEvent::Birth) => 200,
            ("ars_nouveau:vitalic_sourcelink", SourceEvent::Death) => 50,
            ("ars_nouveau:mycelial_sourcelink", SourceEvent::Tree { magic }) => {
                if magic {
                    150
                } else {
                    50
                }
            }
            ("ars_nouveau:volcanic_sourcelink", SourceEvent::Death) => 150,
            _ => 0,
        };
        if gain == 0 {
            return false;
        }
        node.source = node.source.saturating_add(gain).min(node.capacity);
        true
    }
    pub fn tick(&mut self, game_time: u64) {
        if game_time == self.last_tick {
            return;
        }
        self.last_tick = game_time;
        for node in self.nodes.values_mut() {
            if let Some(craft) = node.craft.as_mut() {
                craft.remaining = craft.remaining.saturating_sub(1);
            }
            if node.block.ends_with("source_jar") && node.source > node.capacity {
                node.source = node.capacity;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jars_and_events_are_persistent_rules() {
        let mut w = SourceWorld::default();
        assert!(w.place([0, 64, 0], "ars_nouveau:source_jar"));
        let r = w
            .interact(
                [0, 64, 0],
                "ars_nouveau:source_jar",
                Some("ars_nouveau:source_gem"),
            )
            .unwrap();
        assert!(r.consume && w.amount([0, 64, 0]) == 1000);
        assert!(!w.event([0, 64, 0], SourceEvent::Crop { magic: true }));
        let bytes = serde_json::to_vec(&w).unwrap();
        let loaded: SourceWorld = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(loaded.amount([0, 64, 0]), 1000);
    }
    #[test]
    fn glyph_recipes_are_discovered_from_pack_layers() {
        let files = vec![("data/ars_nouveau/recipe/glyph_harm.json".into(), vec![br#"{"type":"ars_nouveau:glyph","exp":12,"output":{"id":"ars_nouveau:glyph_harm"}}"#.to_vec()])];
        let recipes = Recipes::from_resolved_files(&files);
        assert_eq!(recipes.glyphs["glyph_harm"].experience, 12);
    }
}
