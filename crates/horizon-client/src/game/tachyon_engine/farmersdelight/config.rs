//! Common settings are read once per loaded registry. Both the window and
//! its integrated server share the same settings through Resources.
use horizon_world::registry::{BlockRegistry, BlockStateId};
use mod_farmers_delight::ROPE;
use std::path::Path;

#[derive(Clone, Copy)]
pub(in crate::game) struct CommonConfig {
    pub reel: bool,
    pub climb_tagged: bool,
    pub keep_rope: bool,
    pub other_rope: Option<BlockStateId>,
    pub boost_chance: f64,
}

impl Default for CommonConfig {
    fn default() -> Self {
        Self {
            reel: true,
            climb_tagged: true,
            keep_rope: true,
            other_rope: None,
            boost_chance: 0.2,
        }
    }
}

impl CommonConfig {
    pub fn load(game_dir: &Path, registry: &BlockRegistry) -> Self {
        if registry.default_state(ROPE).is_none() {
            return Self::default();
        }
        let path = game_dir.join("config/farmersdelight-common.toml");
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(err) => {
                log::warn!("{}: {err}", path.display());
                return Self::default();
            }
        };
        let table = match toml::from_str::<toml::Table>(&text) {
            Ok(table) => table,
            Err(err) => {
                log::warn!("{}: {err}", path.display());
                return Self::default();
            }
        };
        let get = |section: &str, name: &str| table.get(section)?.get(name);
        let mut config = Self::default();
        for (section, name, value) in [
            ("settings", "enableRopeReeling", &mut config.reel),
            (
                "farming",
                "enableTomatoVineClimbingTaggedRopes",
                &mut config.climb_tagged,
            ),
            ("debug", "enableTomatoRopePermanence", &mut config.keep_rope),
        ] {
            if let Some(v) = get(section, name).and_then(toml::Value::as_bool) {
                *value = v;
            }
        }
        if let Some(v) = get("farming", "richSoilBoostChance")
            && let Some(chance) = v.as_float().or_else(|| v.as_integer().map(|n| n as f64))
            && (0.0..=1.0).contains(&chance)
        {
            config.boost_chance = chance;
        }
        if let Some(name) = get("farming", "defaultTomatoVineRope").and_then(toml::Value::as_str)
            && name != ROPE
        {
            let id = if name.contains(':') {
                name.to_owned()
            } else {
                format!("minecraft:{name}")
            };
            config.other_rope = registry.default_state(&id);
            if config.other_rope.is_none() {
                log::warn!(
                    "{}: unknown defaultTomatoVineRope {name:?}, using {ROPE}",
                    path.display()
                );
            }
        }
        config
    }
}
