//! Easy Magic 21.1.4 server rules. The host owns the table, visible offers,
//! seed changes and conversion between the player's XP counters.
use serde::Deserialize;
use std::collections::BTreeSet;

const ENCHANTING: &str = "data/easymagic/tags/item/enchanting_catalysts.json";
const REROLL: &str = "data/easymagic/tags/item/reroll_catalysts.json";

/// Clientbound only. A fresh window starts with no reroll controls. A host
/// offering the normal two-slot table advertises the price once on open.
pub const REROLL_CHANNEL: &str = "tachyon:easy_magic/reroll_v1";

#[derive(Default)]
pub struct Catalysts {
    enchanting: BTreeSet<String>,
    reroll: BTreeSet<String>,
}

impl Catalysts {
    pub fn accepts(path: &str) -> bool {
        matches!(path, ENCHANTING | REROLL)
    }

    /// Merge direct item IDs in increasing pack priority. Reject unsupported
    /// nested tags and conditional entries before mutating a lower layer.
    pub fn load(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Tag {
            #[serde(default)]
            replace: bool,
            values: Vec<String>,
        }
        let ids = match path {
            ENCHANTING => &mut self.enchanting,
            REROLL => &mut self.reroll,
            _ => return Err(format!("unexpected catalyst tag {path}")),
        };
        let tag: Tag = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let part = |s: &str| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        };
        for id in &tag.values {
            if id == "minecraft:air"
                || !id
                    .split_once(':')
                    .is_some_and(|(ns, name)| part(ns) && name.split('/').all(part))
            {
                return Err(format!("invalid catalyst item {id}"));
            }
        }
        if tag.replace {
            ids.clear();
        }
        ids.extend(tag.values);
        Ok(())
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Experience {
    Points(u32),
    Levels(u32),
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Shelf {
    Bookshelf,
    Chiseled { books: u8, faces_table: bool },
}

#[derive(Debug, Copy, Clone, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Hint {
    None,
    Single,
    All,
}

#[derive(Debug, Copy, Clone, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
enum Chiseled {
    None,
    Facing,
    All,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Config {
    max_enchanting_power: u32,
    reroll_enchantments: bool,
    rerolling_takes_enchantment_levels: bool,
    lenient_bookshelves: bool,
    reroll_catalyst_cost: u32,
    enchantment_hint: Hint,
    chiseled_bookshelf_enchanting_power: Chiseled,
    dedicated_reroll_catalyst: bool,
    reroll_experience_points_cost: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_enchanting_power: 15,
            reroll_enchantments: true,
            rerolling_takes_enchantment_levels: false,
            lenient_bookshelves: true,
            reroll_catalyst_cost: 1,
            enchantment_hint: Hint::Single,
            chiseled_bookshelf_enchanting_power: Chiseled::Facing,
            dedicated_reroll_catalyst: false,
            reroll_experience_points_cost: 5,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Rules(Config);

impl Rules {
    /// Keep costs on the server. This copy is for the remote book tooltip,
    /// including point prices larger than a signed vanilla data-slot short.
    pub fn reroll_payload(&self, window: i32) -> Option<Vec<u8>> {
        if window <= 0 || !self.enabled() || self.dedicated_catalyst() {
            return None;
        }
        let mut bytes = Vec::with_capacity(10);
        bytes.extend_from_slice(&window.to_be_bytes());
        bytes.push(self.0.reroll_catalyst_cost as u8);
        bytes.push(u8::from(self.0.rerolling_takes_enchantment_levels));
        bytes.extend_from_slice(&self.0.reroll_experience_points_cost.to_be_bytes());
        Some(bytes)
    }

    /// Decode on a client only. Never accept payment settings from a player.
    pub fn read_reroll_payload(bytes: &[u8]) -> Option<(i32, Self)> {
        let bytes: &[u8; 10] = bytes.try_into().ok()?;
        let window = i32::from_be_bytes(bytes[..4].try_into().ok()?);
        let xp = u32::from_be_bytes(bytes[6..].try_into().ok()?);
        if window <= 0 || bytes[4] > 64 || bytes[5] > 1 || xp > i32::MAX as u32 {
            return None;
        }
        Some((
            window,
            Self(Config {
                reroll_catalyst_cost: u32::from(bytes[4]),
                rerolling_takes_enchantment_levels: bytes[5] == 1,
                reroll_experience_points_cost: xp,
                ..Config::default()
            }),
        ))
    }

    pub fn from_toml(text: &str) -> Result<Self, String> {
        let c: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        if c.max_enchanting_power > 50
            || c.reroll_catalyst_cost > 64
            || c.reroll_experience_points_cost > i32::MAX as u32
        {
            return Err("Easy Magic setting outside server range".into());
        }
        Ok(Self(c))
    }

    pub fn hint(&self) -> Hint {
        self.0.enchantment_hint
    }
    pub fn max_power(&self) -> u32 {
        self.0.max_enchanting_power
    }

    /// The host supplies the vanilla gap test and the block's collision shape.
    pub fn clear_path(&self, vanilla_open: bool, full_collision: bool) -> bool {
        vanilla_open || (self.0.lenient_bookshelves && !full_collision)
    }

    /// Only pass shelves in range with a clear path. Return the capped count,
    /// leaving the mapping to enchantment offers to the table host.
    pub fn power(&self, visible: impl IntoIterator<Item = Shelf>) -> u32 {
        let mut total = 0;
        for shelf in visible {
            if total >= self.max_power() {
                break;
            }
            total += match shelf {
                Shelf::Bookshelf => 1,
                Shelf::Chiseled { books, faces_table } => {
                    match self.0.chiseled_bookshelf_enchanting_power {
                        Chiseled::None => 0,
                        Chiseled::Facing if !faces_table => 0,
                        _ => u32::from(books.min(6) / 3),
                    }
                }
            };
        }
        total.min(self.max_power())
    }

    pub fn enabled(&self) -> bool {
        self.0.reroll_enchantments
    }
    pub fn dedicated_catalyst(&self) -> bool {
        self.0.dedicated_reroll_catalyst
    }
    pub fn catalysts<'a>(&self, tags: &'a Catalysts) -> &'a BTreeSet<String> {
        if self.dedicated_catalyst() {
            &tags.reroll
        } else {
            &tags.enchanting
        }
    }

    pub fn reroll_cost(&self) -> (u32, Experience) {
        let amount = self.0.reroll_experience_points_cost;
        let xp = if self.0.rerolling_takes_enchantment_levels {
            Experience::Levels(amount)
        } else {
            Experience::Points(amount)
        };
        (self.0.reroll_catalyst_cost, xp)
    }

    /// Debit one survival reroll. Call on the authoritative host after checking
    /// the table, offer and slot. Refresh the seed only on success.
    pub fn reroll(
        &self,
        tags: &Catalysts,
        item: &str,
        count: &mut u32,
        xp: &mut Experience,
    ) -> Result<(), String> {
        self.pay(self.catalysts(tags).contains(item), count, xp)
    }

    /// The host has already tested the item against the active catalyst tag.
    pub fn pay(
        &self,
        valid_catalyst: bool,
        count: &mut u32,
        xp: &mut Experience,
    ) -> Result<(), String> {
        if !self.enabled() {
            return Err("rerolls disabled".into());
        }
        let (cost, charge) = self.reroll_cost();
        if cost > 0 && (*count < cost || !valid_catalyst) {
            return Err("missing reroll catalyst".into());
        }
        let balance = match (*xp, charge) {
            (_, Experience::Points(0) | Experience::Levels(0)) => Some(*xp),
            (Experience::Levels(n), Experience::Levels(cost)) => {
                n.checked_sub(cost).map(Experience::Levels)
            }
            (Experience::Points(n), Experience::Points(cost)) => {
                n.checked_sub(cost).map(Experience::Points)
            }
            _ => return Err("wrong XP unit".into()),
        }
        .ok_or("insufficient XP")?;
        *xp = balance;
        *count -= cost;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Experience::{Levels, Points};

    #[test]
    fn only_enabled_two_slot_tables_advertise_their_exact_price() {
        for (levels, xp, price) in [(true, 0, 0), (false, 5, 1), (true, 2147483647, 64)] {
            let rules = Rules::from_toml(&format!(
                "rerolling_takes_enchantment_levels={levels}\nreroll_experience_points_cost={xp}\nreroll_catalyst_cost={price}"
            )).unwrap();
            let bytes = rules.reroll_payload(1234).unwrap();
            let (window, parsed) = Rules::read_reroll_payload(&bytes).unwrap();
            assert_eq!(window, 1234);
            assert_eq!(parsed.reroll_cost(), rules.reroll_cost());
        }
        for config in [
            "dedicated_reroll_catalyst=true",
            "reroll_enchantments=false",
        ] {
            assert!(
                Rules::from_toml(config)
                    .unwrap()
                    .reroll_payload(2)
                    .is_none()
            );
        }
        assert!(Rules::default().reroll_payload(0).is_none());
    }

    #[test]
    fn malformed_remote_prices_never_enable_rerolls() {
        let bytes = Rules::default().reroll_payload(4).unwrap();
        for end in 0..bytes.len() {
            assert!(Rules::read_reroll_payload(&bytes[..end]).is_none());
        }
        for (at, value) in [(3, 0), (0, 255), (4, 65), (5, 2), (6, 128)] {
            let mut bad = bytes.clone();
            bad[at] = value;
            assert!(Rules::read_reroll_payload(&bad).is_none());
        }
        let mut trailing = bytes;
        trailing.push(0);
        assert!(Rules::read_reroll_payload(&trailing).is_none());
    }

    #[test]
    fn every_failed_payment_keeps_both_balances_intact() {
        let mut tags = Catalysts::default();
        tags.load(ENCHANTING, br#"{"values":["test:gem"]}"#)
            .unwrap();
        let rules = Rules::default();
        for (id, n, balance) in [
            ("test:gem", 1, Points(4)),
            ("test:gem", 0, Points(5)),
            ("test:gem", 2, Levels(5)),
            ("test:other", 1, Points(5)),
        ] {
            let (mut count, mut xp) = (n, balance);
            assert!(rules.reroll(&tags, id, &mut count, &mut xp).is_err());
            assert_eq!((count, xp), (n, balance));
        }
        let (mut n, mut xp) = (1, Points(5));
        rules.reroll(&tags, "test:gem", &mut n, &mut xp).unwrap();
        assert_eq!((n, xp), (0, Points(0)));
    }

    #[test]
    fn dedicated_tag_and_level_mode_apply_together() {
        let rules = Rules::from_toml(
            "dedicated_reroll_catalyst=true\nrerolling_takes_enchantment_levels=true",
        )
        .unwrap();
        let mut tags = Catalysts::default();
        tags.load(ENCHANTING, br#"{"values":["test:gem"]}"#)
            .unwrap();
        tags.load(REROLL, br#"{"values":["test:old"]}"#).unwrap();
        tags.load(REROLL, br#"{"replace":true,"values":["test:new"]}"#)
            .unwrap();
        assert!(
            tags.load(REROLL, br##"{"replace":true,"values":["#test:tag"]}"##)
                .is_err()
        );
        let (mut n, mut xp) = (3, Levels(8));
        for id in ["test:gem", "test:old"] {
            assert!(rules.reroll(&tags, id, &mut n, &mut xp).is_err());
        }
        rules.reroll(&tags, "test:new", &mut n, &mut xp).unwrap();
        assert_eq!((n, xp), (2, Levels(3)));
    }

    #[test]
    fn zero_cost_does_not_override_the_disabled_switch() {
        let free = "reroll_catalyst_cost=0\nreroll_experience_points_cost=0";
        let (mut n, mut xp) = (0, Points(0));
        let tags = Catalysts::default();
        Rules::from_toml(free)
            .unwrap()
            .reroll(&tags, "", &mut n, &mut xp)
            .unwrap();
        let disabled = Rules::from_toml(&format!("{free}\nreroll_enchantments=false")).unwrap();
        assert!(disabled.reroll(&tags, "", &mut n, &mut xp).is_err());
        for bad in [
            "reroll_catalyst_cost=65",
            "reroll_experience_points_cost=-1",
            "max_enchanting_power=51",
            "enchantment_hint='INVALID'",
        ] {
            assert!(Rules::from_toml(bad).is_err());
        }
    }

    #[test]
    fn bookshelf_counts_follow_facing_gaps_and_server_cap() {
        let rules = Rules::from_toml("max_enchanting_power=3").unwrap();
        let shelf = |books, faces_table| Shelf::Chiseled { books, faces_table };
        assert!(rules.clear_path(false, false));
        assert!(!rules.clear_path(false, true));
        assert_eq!(
            rules.power([shelf(6, false), shelf(2, true), shelf(3, true)]),
            1
        );
        assert_eq!(rules.power([shelf(6, true), shelf(6, true)]), 3);
        let strict = Rules::from_toml(
            "chiseled_bookshelf_enchanting_power='ALL'\nlenient_bookshelves=false",
        )
        .unwrap();
        assert!(!strict.clear_path(false, false));
        assert_eq!(strict.power([shelf(6, false), Shelf::Bookshelf]), 3);
    }
}
