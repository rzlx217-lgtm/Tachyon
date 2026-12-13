//! Data model shared by every part of the port.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub String);

impl Id {
    pub fn parse(s: &str) -> Id {
        let s = s.trim();
        if s.contains(':') {
            Id(s.to_ascii_lowercase())
        } else {
            Id(format!("minecraft:{}", s.to_ascii_lowercase()))
        }
    }
    pub fn namespace(&self) -> &str {
        self.0
            .split_once(':')
            .map(|(n, _)| n)
            .unwrap_or("minecraft")
    }
    pub fn path(&self) -> &str {
        self.0.split_once(':').map(|(_, p)| p).unwrap_or(&self.0)
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Stack {
    pub item: Id,
    pub count: u32,
    pub components: Option<String>,
}

impl Stack {
    pub fn of(item: &str, count: u32) -> Stack {
        Stack {
            item: Id::parse(item),
            count,
            components: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Ingredient {
    pub items: Vec<Id>,
    pub tags: Vec<Id>,
    pub variants: Vec<Stack>,
}

impl Ingredient {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.tags.is_empty() && self.variants.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Crafting,
    Smelting,
    Blasting,
    Smoking,
    Campfire,
    Stonecutting,
    Smithing,
    Brewing,
    Fuel,
    LootTable,
    Modded(Id),
}

impl Category {
    pub fn title(&self) -> String {
        match self {
            Category::Crafting => "Crafting".into(),
            Category::Smelting => "Smelting".into(),
            Category::Blasting => "Blasting".into(),
            Category::Smoking => "Smoking".into(),
            Category::Campfire => "Campfire Cooking".into(),
            Category::Stonecutting => "Stonecutting".into(),
            Category::Smithing => "Smithing".into(),
            Category::Brewing => "Brewing".into(),
            Category::Fuel => "Smelting Fuel".into(),
            Category::LootTable => "Loot / Drops".into(),
            Category::Modded(id) => title_case(id.path()),
        }
    }
    pub fn catalyst(&self) -> Option<Id> {
        let s = match self {
            Category::Crafting => "minecraft:crafting_table",
            Category::Smelting => "minecraft:furnace",
            Category::Blasting => "minecraft:blast_furnace",
            Category::Smoking => "minecraft:smoker",
            Category::Campfire => "minecraft:campfire",
            Category::Stonecutting => "minecraft:stonecutter",
            Category::Smithing => "minecraft:smithing_table",
            Category::Brewing => "minecraft:brewing_stand",
            Category::Fuel => "minecraft:furnace",
            Category::LootTable => "minecraft:chest",
            Category::Modded(_) => return None,
        };
        Some(Id(s.into()))
    }
}

pub fn title_case(s: &str) -> String {
    s.split(['_', '/'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Shaped {
        width: u8,
        height: u8,
        cells: Vec<Option<Ingredient>>,
    },
    Shapeless(Vec<Ingredient>),
    Single(Ingredient),
    Smithing {
        template: Ingredient,
        base: Ingredient,
        addition: Ingredient,
    },
    Inputs(Vec<Ingredient>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub id: Id,
    pub kind: Id,
    pub category: Category,
    pub shape: Shape,
    pub outputs: Vec<Stack>,
    pub cook_ticks: Option<u32>,
    pub experience: Option<f32>,
    pub special: bool,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Machine(String),
    DataPack(String),
    Synced,
}

impl Recipe {
    pub fn inputs(&self) -> Vec<&Ingredient> {
        match &self.shape {
            Shape::Shaped { cells, .. } => cells.iter().flatten().collect(),
            Shape::Shapeless(v) | Shape::Inputs(v) => v.iter().collect(),
            Shape::Single(i) => vec![i],
            Shape::Smithing {
                template,
                base,
                addition,
            } => vec![template, base, addition],
        }
    }
}
