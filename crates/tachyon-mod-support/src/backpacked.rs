//! Backpacked 3.0.5 storage for one backpack. The host authorises unlocks and
//! supplies stack limits from its item registry. Backpacks have their own slots.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct Rules {
    total: usize,
    initial: usize,
    banned: BTreeSet<String>,
}

// BackpackInventory.isAllowedItem checks Items.BUNDLE directly and then
// Item.canFitInsideContainerItems. The player bridge supplies IDs rather
// than that capability, so recognise only known non-nestable items here.
fn non_nestable(id: &str) -> bool {
    if matches!(
        id,
        "backpacked:backpack" | "minecraft:bundle" | "minecraft:shulker_box"
    ) {
        return true;
    }
    let Some(dye) = id
        .strip_prefix("minecraft:")
        .and_then(|name| name.strip_suffix("_shulker_box"))
    else {
        return false;
    };
    matches!(
        dye,
        "white"
            | "orange"
            | "magenta"
            | "light_blue"
            | "yellow"
            | "lime"
            | "pink"
            | "gray"
            | "light_gray"
            | "cyan"
            | "purple"
            | "blue"
            | "brown"
            | "green"
            | "red"
            | "black"
    )
}

impl Rules {
    pub fn new(
        columns: usize,
        rows: usize,
        initial: usize,
        banned: BTreeSet<String>,
    ) -> Result<Self, String> {
        if !(1..=23).contains(&columns) || !(1..=11).contains(&rows) || initial > columns * rows {
            return Err("invalid backpack dimensions or unlocked slots".into());
        }
        Ok(Self {
            total: columns * rows,
            initial,
            banned,
        })
    }

    /// Read the inventory section of config/backpacked.backpack.toml.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Config {
            inventory: Inventory,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Inventory {
            size: Size,
            slots: Slots,
            banned_items: BTreeSet<String>,
        }
        #[derive(Deserialize)]
        struct Size {
            columns: u8,
            rows: u8,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Slots {
            initial_unlocked_slots: usize,
            unlock_all_slots: bool,
        }
        let Inventory {
            size,
            slots,
            banned_items,
        } = toml::from_str::<Config>(text)
            .map_err(|e| e.to_string())?
            .inventory;
        let (columns, rows) = (usize::from(size.columns), usize::from(size.rows));
        let unlocked = if slots.unlock_all_slots {
            columns * rows
        } else {
            slots.initial_unlocked_slots
        };
        // Config.updateBannedItemsList parses resource locations before
        // deduplicating, so e.g. `stone` and `minecraft:stone` share a ban.
        let banned_items = banned_items
            .into_iter()
            .map(|id| {
                if let Some(path) = id.strip_prefix(':') {
                    format!("minecraft:{path}")
                } else if id.contains(':') {
                    id
                } else {
                    format!("minecraft:{id}")
                }
            })
            .collect();
        Self::new(columns, rows, unlocked, banned_items)
    }

    pub fn banned_count(&self) -> usize {
        self.banned.len()
    }

    fn validate(&self, stack: &Stack) -> Result<(), String> {
        let id = stack.id.as_str();
        let segment = |s: &str| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        };
        if !id
            .split_once(':')
            .is_some_and(|(ns, name)| segment(ns) && name.split('/').all(segment))
            || id == "minecraft:air"
            || non_nestable(id)
            || self.banned.contains(id)
        {
            return Err(format!("item {id} is not allowed in this backpack"));
        }
        if !(1..=99).contains(&stack.max_size) || !(1..=stack.max_size).contains(&stack.count) {
            return Err(format!("invalid stack size for {id}"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stack {
    pub id: String,
    pub count: u32,
    pub max_size: u32,
    pub components: serde_json::Value,
}

#[derive(Debug)]
pub struct Backpack {
    rules: Rules,
    slots: Vec<Option<Stack>>,
}

impl Default for Backpack {
    /// Baseline grid only. Use `new` with the server's rules for a modpack.
    fn default() -> Self {
        Self::new(Rules {
            total: 45,
            initial: 9,
            banned: BTreeSet::new(),
        })
    }
}

impl Backpack {
    pub fn new(rules: Rules) -> Self {
        Self {
            slots: vec![None; rules.initial],
            rules,
        }
    }

    /// Currently unlocked slots.
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }
    pub fn max_capacity(&self) -> usize {
        self.rules.total
    }
    pub fn get(&self, index: usize) -> Option<&Stack> {
        self.slots.get(index)?.as_ref()
    }

    pub fn unlock_slot(&mut self) -> bool {
        if self.capacity() == self.max_capacity() {
            return false;
        }
        self.slots.push(None);
        true
    }

    /// First merge exact matches, then fill one open slot. The caller must keep
    /// its source stack on failure and retain any returned overflow on success.
    pub fn insert(&mut self, mut input: Stack) -> Result<Option<Stack>, String> {
        self.rules.validate(&input)?;
        for s in self.slots.iter_mut().flatten() {
            if s.id == input.id && s.max_size == input.max_size && s.components == input.components
            {
                let moved = input.count.min(s.max_size - s.count);
                s.count += moved;
                input.count -= moved;
                if input.count == 0 {
                    return Ok(None);
                }
            }
        }
        if let Some(empty) = self.slots.iter_mut().find(|s| s.is_none()) {
            *empty = Some(input);
            return Ok(None);
        }
        Ok(Some(input))
    }

    pub fn extract(&mut self, index: usize, count: u32) -> Option<Stack> {
        if count == 0 {
            return None;
        }
        let slot = self.slots.get_mut(index)?;
        let stack = slot.as_mut()?;
        if count >= stack.count {
            return slot.take();
        }
        stack.count -= count;
        Some(Stack {
            count,
            ..stack.clone()
        })
    }

    /// Local snapshot of contents and unlocks. Never restore rules from a save.
    pub fn save(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&self.slots).map_err(|e| e.to_string())
    }

    pub fn load(bytes: &[u8]) -> Result<Self, String> {
        Self::load_with(bytes, Self::default().rules)
    }

    pub fn load_with(bytes: &[u8], rules: Rules) -> Result<Self, String> {
        let mut slots: Vec<Option<Stack>> =
            serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if slots.len() > rules.total {
            return Err("backpack exceeds configured capacity".into());
        }
        for stack in slots.iter().flatten() {
            rules.validate(stack)?;
        }
        slots.resize(slots.len().max(rules.initial), None);
        Ok(Self { slots, rules })
    }

    /// Load against the active item registry. The serialized stack limit is
    /// treated as stale data and replaced with the registry value, while an
    /// unknown item or count above its current limit rejects the snapshot.
    pub fn load_with_item_limits(
        bytes: &[u8],
        rules: Rules,
        item_max_size: impl Fn(&str) -> Option<u32>,
    ) -> Result<Self, String> {
        let mut slots: Vec<Option<Stack>> =
            serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if slots.len() > rules.total {
            return Err("backpack exceeds configured capacity".into());
        }
        for stack in slots.iter_mut().flatten() {
            let max_size = item_max_size(&stack.id)
                .ok_or_else(|| format!("unknown backpack item {}", stack.id))?;
            if !(1..=99).contains(&max_size) {
                return Err(format!("invalid registry stack size for {}", stack.id));
            }
            stack.max_size = max_size;
            rules.validate(stack)?;
        }
        slots.resize(slots.len().max(rules.initial), None);
        Ok(Self { slots, rules })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn stack(count: u32) -> Stack {
        Stack {
            id: "minecraft:stone".into(),
            count,
            max_size: 64,
            components: json!({}),
        }
    }

    #[test]
    fn partial_transfer_cannot_spill_into_locked_slots() {
        let rules = Rules::from_toml(
            r#"
            [inventory]
            bannedItems = ["create:red_toolbox"]
            [inventory.size]
            columns = 2
            rows = 1
            [inventory.slots]
            initialUnlockedSlots = 1
            unlockAllSlots = false
        "#,
        )
        .unwrap();
        let mut pack = Backpack::new(rules);
        assert!(
            pack.insert(Stack {
                id: "create:red_toolbox".into(),
                ..stack(1)
            })
            .is_err()
        );
        assert_eq!(pack.insert(stack(60)), Ok(None));
        assert_eq!(pack.insert(stack(8)), Ok(Some(stack(4))));
        assert!(pack.unlock_slot());
        assert!(!pack.unlock_slot());
        assert_eq!(pack.insert(stack(4)), Ok(None));
        assert_eq!(pack.extract(0, 0), None);
        assert_eq!(pack.extract(0, 63), Some(stack(63)));
        assert_eq!(pack.get(0), Some(&stack(1)));
        assert_eq!(pack.extract(1, 64), Some(stack(4)));
        assert_eq!(pack.extract(1, 1), None);
    }

    #[test]
    fn components_survive_reload_and_matching_stacks_precede_holes() {
        let mut pack = Backpack::default();
        let named = Stack {
            components: json!({"minecraft:custom_name":{"text":"A"}}),
            ..stack(1)
        };
        pack.insert(stack(2)).unwrap();
        pack.insert(named.clone()).unwrap();
        assert_eq!(pack.extract(0, 2), Some(stack(2)));
        pack.insert(named.clone()).unwrap();
        let mut loaded = Backpack::load(&pack.save().unwrap()).unwrap();
        assert_eq!(loaded.get(0), None);
        assert_eq!(loaded.extract(1, 2), Some(Stack { count: 2, ..named }));
    }

    #[test]
    fn default_backpack_unlocks_from_nine_to_forty_five_and_persists_capacity() {
        let mut pack = Backpack::default();
        assert_eq!(pack.capacity(), 9);
        assert_eq!(pack.max_capacity(), 45);
        for expected in 10..=45 {
            assert!(pack.unlock_slot());
            assert_eq!(pack.capacity(), expected);
        }
        assert!(!pack.unlock_slot());
        pack.insert(stack(12)).unwrap();

        let bytes = pack.save().unwrap();
        let loaded = Backpack::load_with_item_limits(&bytes, pack.rules.clone(), |id| {
            (id == "minecraft:stone").then_some(64)
        })
        .unwrap();
        assert_eq!(loaded.capacity(), 45);
        assert_eq!(loaded.max_capacity(), 45);
        assert_eq!(loaded.get(0), Some(&stack(12)));
        assert_eq!(loaded.get(44), None);
    }

    #[test]
    fn reload_revalidates_current_bans_and_item_registry_stack_limits() {
        let rules = Rules::new(2, 1, 1, BTreeSet::new()).unwrap();
        let mut source = Backpack::new(rules.clone());
        let mut stale_limit = stack(32);
        stale_limit.max_size = 99;
        source.insert(stale_limit).unwrap();
        let bytes = source.save().unwrap();

        let banned = Rules::new(2, 1, 1, BTreeSet::from(["minecraft:stone".to_owned()])).unwrap();
        assert!(Backpack::load_with_item_limits(&bytes, banned, |_| Some(64)).is_err());
        assert!(Backpack::load_with_item_limits(&bytes, rules.clone(), |_| None).is_err());

        let loaded = Backpack::load_with_item_limits(&bytes, rules.clone(), |id| {
            (id == "minecraft:stone").then_some(64)
        })
        .unwrap();
        assert_eq!(loaded.get(0).unwrap().max_size, 64);
        assert_eq!(loaded.get(0).unwrap().count, 32);

        let stale_smaller_limit =
            br#"[{"id":"minecraft:stone","count":32,"max_size":16,"components":{}}]"#;
        assert!(
            Backpack::load_with_item_limits(stale_smaller_limit, rules.clone(), |id| {
                (id == "minecraft:stone").then_some(16)
            })
            .is_err()
        );
        let loaded = Backpack::load_with_item_limits(stale_smaller_limit, rules, |id| {
            (id == "minecraft:stone").then_some(64)
        })
        .unwrap();
        assert_eq!(loaded.get(0).unwrap().max_size, 64);
        assert_eq!(loaded.get(0).unwrap().count, 32);
    }

    #[test]
    fn built_in_container_bans_apply_to_insertion_and_restore_without_matching_mod_names() {
        let mut pack = Backpack::default();
        for id in [
            "minecraft:bundle",
            "minecraft:shulker_box",
            "minecraft:light_gray_shulker_box",
            "minecraft:red_shulker_box",
        ] {
            let item = Stack {
                id: id.into(),
                max_size: 1,
                ..stack(1)
            };
            assert!(pack.insert(item.clone()).is_err());
            assert!(Backpack::load(&serde_json::to_vec(&[item]).unwrap()).is_err());
        }
        let other = Stack {
            id: "example:red_shulker_box".into(),
            ..stack(1)
        };
        assert_eq!(pack.insert(other.clone()), Ok(None));
        assert_eq!(pack.get(0), Some(&other));
    }

    #[test]
    fn unqualified_bans_use_the_default_namespace_only() {
        let rules = Rules::from_toml(
            r#"
            [inventory]
            bannedItems = ["stone"]
            [inventory.size]
            columns = 1
            rows = 1
            [inventory.slots]
            initialUnlockedSlots = 1
            unlockAllSlots = false
        "#,
        )
        .unwrap();
        let mut pack = Backpack::new(rules);
        assert!(pack.insert(stack(1)).is_err());
        assert_eq!(
            pack.insert(Stack {
                id: "example:stone".into(),
                ..stack(1)
            }),
            Ok(None)
        );
    }

    #[test]
    fn invalid_stacks_and_oversized_saves_are_rejected() {
        let mut pack = Backpack::default();
        for item in [
            stack(0),
            stack(65),
            Stack {
                id: "backpacked:backpack".into(),
                ..stack(1)
            },
        ] {
            assert!(pack.insert(item.clone()).is_err());
            assert!(Backpack::load(&serde_json::to_vec(&[item]).unwrap()).is_err());
        }
        assert!(pack.get(0).is_none());
        assert!(Backpack::load(&serde_json::to_vec(&[(); 46][..]).unwrap()).is_err());
    }
}
