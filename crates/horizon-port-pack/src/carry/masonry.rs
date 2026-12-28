//! Narrow no-oracle fallback for the two packs' stone-brick families. Read
//! only explicit local instance flags. Missing settings never enable a recipe.
use super::{JarInfo, recipe_result};
use serde_json::Value;
use std::{fs, path::Path};

pub(super) enum Masonry {
    Quark { bricks: bool },
    Supplementaries { ash: bool, lapis: bool },
}

impl Masonry {
    pub(super) fn read(jar: &Path, info: &JarInfo) -> Option<Self> {
        let filename = match (info.mod_id.as_str(), info.version.as_str()) {
            ("quark", "4.1-489") => "quark-common.toml",
            ("supplementaries", "1.21.1-4.1.4") => "supplementaries-common.toml",
            _ => return None,
        };
        let mods = jar.parent()?;
        if mods.file_name()? != "mods" {
            return None;
        }
        let config = fs::File::open(mods.parent()?.join("config").join(filename)).ok()?;
        let len = config.metadata().ok()?.len();
        let text = crate::entry::read_text(config, len, 1 << 20).ok()?;
        let settings: toml::Value = toml::from_str(&text).ok()?;
        let on = |path: &[&str]| {
            path.iter()
                .try_fold(&settings, |value, &key| value.get(key))
                .and_then(toml::Value::as_bool)
                == Some(true)
        };
        Some(if info.mod_id == "quark" {
            Self::Quark {
                bricks: on(&["categories", "building"])
                    && on(&["building", "More Stone Variants"])
                    && on(&["building", "more_stone_variants", "Enable Bricks"]),
            }
        } else {
            Self::Supplementaries {
                ash: on(&["building", "ash_bricks", "enabled"]),
                lapis: on(&["building", "lapis_bricks"]),
            }
        })
    }

    fn family<'a>(&self, name: &'a str) -> Option<&'a str> {
        let family = ["_slab", "_stairs", "_wall"]
            .into_iter()
            .find_map(|s| name.strip_suffix(s))
            .unwrap_or(name);
        match (self, family) {
            (
                Self::Quark { bricks: true },
                "andesite_bricks" | "granite_bricks" | "diorite_bricks",
            )
            | (Self::Supplementaries { ash: true, .. }, "ash_bricks")
            | (Self::Supplementaries { lapis: true, .. }, "lapis_bricks") => Some(family),
            _ => None,
        }
    }

    /// Only substitute the material when the inferred block shape matches.
    pub(super) fn template(&self, name: &str, guessed: &str) -> Option<&'static str> {
        let base = self.family(name)?;
        match (&name[base.len()..], guessed) {
            ("", "minecraft:stone") => Some("minecraft:stone_bricks"),
            ("_slab", "minecraft:oak_slab") => Some("minecraft:stone_brick_slab"),
            ("_stairs", "minecraft:oak_stairs") => Some("minecraft:stone_brick_stairs"),
            ("_wall", "minecraft:cobblestone_wall") => Some("minecraft:stone_brick_wall"),
            _ => None,
        }
    }

    pub(super) fn passes(&self, namespace: &str, recipe: &Value) -> bool {
        let Some((owner, name)) = recipe_result(recipe).and_then(|id| id.split_once(':')) else {
            return false;
        };
        let Some(base) = self.family(name) else {
            return false;
        };
        if namespace != owner
            || !matches!(
                recipe["type"].as_str(),
                Some("minecraft:crafting_shaped" | "minecraft:stonecutting")
            )
        {
            return false;
        }
        let flag = |condition: &Value| match self {
            Self::Quark { .. } => {
                owner == "quark"
                    && condition["type"] == "zeta:flag"
                    && condition["flag"].as_str().is_some_and(|id| {
                        matches!(id, "more_stone_variants" | "stone_bricks")
                            || Some(id) == base.strip_suffix("_bricks")
                    })
            }
            Self::Supplementaries { .. } => {
                owner == "supplementaries"
                    && condition["type"] == "supplementaries:flag"
                    && condition["flag"] == base
            }
        };
        recipe["neoforge:conditions"]
            .as_array()
            .is_some_and(|conditions| {
                !conditions.is_empty()
                    && conditions.iter().all(|c| {
                        if c["type"] == "neoforge:and" {
                            c["values"]
                                .as_array()
                                .is_some_and(|values| !values.is_empty() && values.iter().all(flag))
                        } else {
                            flag(c)
                        }
                    })
            })
    }
}
