//! Supplementaries 4.1.4 Curios item flags. Other conditions are left in
//! place for the normal loader, which rejects unknown conditional entries.
use super::JarInfo;
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) struct Accessories {
    key: bool,
    quiver: bool,
}

impl Accessories {
    pub(super) fn read(jar: &Path, info: &JarInfo) -> Option<Self> {
        if info.mod_id != "supplementaries" || info.version != "1.21.1-4.1.4" {
            return None;
        }
        let mods = jar.parent()?;
        if mods.file_name()? != "mods" {
            return None;
        }
        let config =
            fs::File::open(mods.parent()?.join("config/supplementaries-common.toml")).ok()?;
        let len = config.metadata().ok()?.len();
        let text = crate::entry::read_text(config, len, 1 << 20).ok()?;
        Self::from_toml(&text)
    }

    fn from_toml(text: &str) -> Option<Self> {
        let settings: toml::Value = toml::from_str(text).ok()?;
        let on = |path: &[&str]| {
            path.iter()
                .try_fold(&settings, |value, &key| value.get(key))
                .and_then(toml::Value::as_bool)
                == Some(true)
        };
        // CommonConfigs.isEnabled("key") checks these three suppliers, even
        // when simple_safes is true. There is no standalone key setting.
        Some(Self {
            key: on(&["building", "netherite_doors", "door"])
                || on(&["building", "netherite_doors", "trapdoor"])
                || on(&["functional", "safe", "enabled"]),
            quiver: on(&["tools", "quiver", "enabled"]),
        })
    }

    pub(super) fn resolve(&self, name: &str, bytes: &mut Vec<u8>) {
        let flag = match name {
            "data/curios/tags/item/belt.json" if self.quiver => "quiver",
            "data/supplementaries/tags/item/keys.json" if self.key => "key",
            _ => return,
        };
        let Ok(mut tag) = serde_json::from_slice::<Value>(bytes) else {
            return;
        };
        if tag.get("neoforge:conditions").is_some() || tag.get("fabric:load_conditions").is_some() {
            return;
        }
        let Some(entries) = tag.get_mut("values").and_then(Value::as_array_mut) else {
            return;
        };
        let id = format!("supplementaries:{flag}");
        let neo = json!([{"type":"supplementaries:flag", "flag":flag}]);
        let fabric = json!([{"condition":"supplementaries:flag", "flag":flag}]);
        let mut changed = false;
        for entry in entries.iter_mut().filter_map(Value::as_object_mut) {
            if entry.get("id").and_then(Value::as_str) == Some(id.as_str())
                && entry.get("neoforge:conditions") == Some(&neo)
                && entry
                    .get("fabric:load_conditions")
                    .is_none_or(|v| v == &fabric)
            {
                entry.remove("neoforge:conditions");
                entry.remove("fabric:load_conditions");
                changed = true;
            }
        }
        if changed && let Ok(resolved) = serde_json::to_vec_pretty(&tag) {
            *bytes = resolved;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tachyon_mod_support::curios::Loader;

    #[test]
    fn key_depends_on_any_door_or_safe_and_quiver_on_its_own_flag() {
        let belt = "data/curios/tags/item/belt.json";
        let keys = "data/supplementaries/tags/item/keys.json";
        for (settings, key, quiver) in [
            ("", false, false),
            ("building.netherite_doors.door=true", true, false),
            ("building.netherite_doors.trapdoor=true", true, false),
            (
                "functional.safe.enabled=true\nfunctional.safe.simple_safes=true",
                true,
                false,
            ),
            ("tools.quiver.enabled=true", false, true),
            (
                "tools.quiver.enabled=true\nfunctional.safe.enabled=true",
                true,
                true,
            ),
            (
                "tools.quiver.enabled=false\nfunctional.safe.enabled=false",
                false,
                false,
            ),
        ] {
            let flags = Accessories::from_toml(settings).unwrap();
            let mut loader = Loader::default();
            loader.assign_default_player_slots();
            loader
                .load("data/curios/curios/slots/belt.json", b"{}")
                .unwrap();
            for (name, flag, extra) in [
                (belt, "quiver", json!("#supplementaries:keys")),
                (
                    keys,
                    "key",
                    json!({"id":"suppsquared:heavy_key", "required":false}),
                ),
            ] {
                let mut bytes = serde_json::to_vec(&json!({"values":[{
                    "id":format!("supplementaries:{flag}"),
                    "fabric:load_conditions":[{"condition":"supplementaries:flag","flag":flag}],
                    "neoforge:conditions":[{"type":"supplementaries:flag","flag":flag}]
                }, extra]}))
                .unwrap();
                flags.resolve(name, &mut bytes);
                loader.load(name, &bytes).unwrap();
            }
            let slots = loader.player_slots_with(|id| id != "suppsquared:heavy_key");
            assert_eq!(slots[0].items.contains("supplementaries:key"), key);
            assert_eq!(slots[0].items.contains("supplementaries:quiver"), quiver);
            assert!(loader.player_slots_with(|_| false)[0].items.is_empty());
            assert!(
                loader.player_slots_with(|_| true)[0]
                    .items
                    .contains("suppsquared:heavy_key")
            );
        }
    }

    #[test]
    fn extra_conditions_and_unrelated_entries_remain_gated() {
        let flags = Accessories {
            key: true,
            quiver: true,
        };
        let before = serde_json::to_vec(&json!({"values":[
            {"id":"supplementaries:other", "neoforge:conditions":[{"type":"supplementaries:flag","flag":"key"}]},
            {"id":"supplementaries:key", "neoforge:conditions":[{"type":"supplementaries:flag","flag":"key"},{"type":"neoforge:false"}]},
            {"id":"supplementaries:key", "neoforge:conditions":[{"type":"supplementaries:flag","flag":"key"}],"fabric:load_conditions":[{}]}
        ]})).unwrap();
        let mut bytes = before.clone();
        flags.resolve("data/supplementaries/tags/item/keys.json", &mut bytes);
        assert_eq!(before, bytes);
    }
}
