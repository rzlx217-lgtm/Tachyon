// game-module-visibility: pub
//! Player-owned Backpacked inventory data stored in the active player's NBT record.
//!
//! This is the server-side persistence bridge. A visible backpack screen and
//! the item-use action that opens it are wired separately.
use horizon_client::{
    items::{ItemStack, Items},
    save::Level,
};
use horizon_client_core::nbt_value::number;
use horizon_core::nbt::Tag;
use horizon_items::item_nbt;
use std::mem;
use tachyon_mod_support::backpacked::{Backpack as RulesBackpack, Rules, Stack};

/// Player-record field used by the native Backpacked integration.
pub const PLAYER_DATA_KEY: &str = "tachyon:backpacked_inventory";

/// A player's unlocked backpack slots and their full item component data.
#[derive(Clone, Debug)]
pub struct PlayerBackpack {
    rules: Rules,
    slots: Vec<Option<ItemStack>>,
}

impl PlayerBackpack {
    pub fn new(rules: Rules) -> Self {
        let capacity = RulesBackpack::new(rules.clone()).capacity();
        Self {
            rules,
            slots: vec![None; capacity],
        }
    }

    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    pub fn max_capacity(&self) -> usize {
        RulesBackpack::new(self.rules.clone()).max_capacity()
    }

    pub fn get(&self, index: usize) -> Option<&ItemStack> {
        self.slots.get(index)?.as_ref()
    }

    pub fn unlock_slot(&mut self) -> bool {
        if self.capacity() >= self.max_capacity() {
            return false;
        }
        self.slots.push(None);
        true
    }

    /// Place a complete stack into an unlocked slot, returning any old stack.
    pub fn set_slot(
        &mut self,
        index: usize,
        stack: Option<ItemStack>,
        items: &Items,
    ) -> Result<Option<ItemStack>, String> {
        let slot = self
            .slots
            .get_mut(index)
            .ok_or_else(|| format!("backpack slot {index} is locked or out of range"))?;
        if let Some(stack) = &stack {
            validate_stack(&self.rules, stack, items)?;
        }
        Ok(mem::replace(slot, stack))
    }

    /// Merge matching stacks, then fill one free unlocked slot. Any remainder
    /// stays with the caller.
    pub fn insert(
        &mut self,
        mut input: ItemStack,
        items: &Items,
    ) -> Result<Option<ItemStack>, String> {
        validate_stack(&self.rules, &input, items)?;
        for current in self.slots.iter_mut().flatten() {
            if current.same_item_same_components(&input) {
                let room = current.max_stack_size(items).saturating_sub(current.count);
                let moved = input.count.min(room);
                current.count += moved;
                input.count -= moved;
                if input.count == 0 {
                    return Ok(None);
                }
            }
        }
        if let Some(empty) = self.slots.iter_mut().find(|slot| slot.is_none()) {
            *empty = Some(input);
            return Ok(None);
        }
        Ok(Some(input))
    }

    pub fn extract(&mut self, index: usize, count: u32) -> Option<ItemStack> {
        if count == 0 {
            return None;
        }
        let slot = self.slots.get_mut(index)?;
        let stack = slot.as_mut()?;
        if count >= stack.count {
            return slot.take();
        }
        stack.count -= count;
        Some(ItemStack {
            count,
            ..stack.clone()
        })
    }

    pub fn to_nbt(&self) -> Tag {
        Tag::compound([
            ("capacity", Tag::Int(self.capacity() as i32)),
            (
                "items",
                Tag::List(
                    self.slots
                        .iter()
                        .enumerate()
                        .filter_map(|(index, stack)| {
                            let stack = stack.as_ref()?;
                            let mut fields = vec![("slot", Tag::Int(index as i32))];
                            fields.extend(item_nbt::encode_item(stack));
                            Some(Tag::compound(fields))
                        })
                        .collect(),
                ),
            ),
        ])
    }

    /// Read and validate an entire snapshot before returning any contents.
    pub fn from_nbt(tag: Option<&Tag>, rules: Rules, items: &Items) -> Result<Self, String> {
        let Some(tag) = tag else {
            return Ok(Self::new(rules));
        };
        if !matches!(tag, Tag::Compound(_)) {
            return Err("Backpacked player data must be a compound".into());
        }
        let capacity_value = number(tag.get("capacity"))
            .ok_or_else(|| "Backpacked player data has no capacity".to_owned())?;
        let capacity = usize::try_from(capacity_value)
            .map_err(|_| format!("Backpacked capacity {capacity_value} is out of range"))?;
        let mut result = Self::new(rules);
        if capacity < result.capacity() || capacity > result.max_capacity() {
            return Err(format!(
                "Backpacked capacity {capacity} is outside {}..={}",
                result.capacity(),
                result.max_capacity()
            ));
        }
        while result.capacity() < capacity {
            if !result.unlock_slot() {
                return Err("Backpacked capacity exceeds the active rules".into());
            }
        }
        let Some(Tag::List(entries)) = tag.get("items") else {
            return Err("Backpacked player data has no item list".into());
        };
        for entry in entries {
            let raw_index = number(entry.get("slot"))
                .ok_or_else(|| "Backpacked item entry has no slot index".to_owned())?;
            let index = usize::try_from(raw_index)
                .map_err(|_| format!("Backpacked slot index {raw_index} is out of range"))?;
            if index >= result.capacity() {
                return Err(format!("Backpacked slot {index} is locked or out of range"));
            }
            if result.slots[index].is_some() {
                return Err(format!("duplicate Backpacked slot {index}"));
            }
            let stack = item_nbt::item_from_nbt(entry)
                .ok_or_else(|| format!("Backpacked slot {index} has no valid item"))?;
            validate_stack(&result.rules, &stack, items)?;
            result.slots[index] = Some(stack);
        }
        Ok(result)
    }
}

fn validate_stack(rules: &Rules, stack: &ItemStack, items: &Items) -> Result<(), String> {
    if items.get(&stack.item).is_none() {
        return Err(format!("unknown Backpacked item {}", stack.item));
    }
    let mut validation = RulesBackpack::new(rules.clone());
    if validation.capacity() == 0 && !validation.unlock_slot() {
        return Err("Backpacked rules have no available slots".into());
    }
    let candidate = Stack {
        id: stack.item.to_string(),
        count: stack.count,
        max_size: stack.max_stack_size(items),
        components: serde_json::Value::Object(Default::default()),
    };
    if validation.insert(candidate)?.is_some() {
        return Err("Backpacked validation slot unexpectedly filled".into());
    }
    Ok(())
}

/// Load the active player's backpack from the current player record.
pub fn load(level: &Level, rules: Rules, items: &Items) -> Result<PlayerBackpack, String> {
    let Some(extra) = level.player_extra.as_ref() else {
        return Ok(PlayerBackpack::new(rules));
    };
    if !matches!(extra, Tag::Compound(_)) {
        return Err("player extra data must be a compound".into());
    }
    PlayerBackpack::from_nbt(extra.get(PLAYER_DATA_KEY), rules, items)
}

/// Save a backpack snapshot while retaining unrelated player fields.
pub fn store(level: &mut Level, backpack: &PlayerBackpack) -> Result<(), String> {
    let extra = level
        .player_extra
        .get_or_insert_with(|| Tag::Compound(Default::default()));
    let Tag::Compound(map) = extra else {
        return Err("player extra data must be a compound".into());
    };
    let initial = RulesBackpack::new(backpack.rules.clone()).capacity();
    if backpack.capacity() == initial && backpack.slots.iter().all(Option::is_none) {
        map.remove(&PLAYER_DATA_KEY.into());
    } else {
        map.insert(PLAYER_DATA_KEY.into(), backpack.to_nbt());
    }
    Ok(())
}

/// The in-game server-side access point. The active LAN turn swaps the guest's
/// `player_extra` into `Game::level`, so these operations target that player.
#[allow(
    dead_code,
    reason = "used by the Backpacked inventory screen integration"
)]
impl super::Game<'_> {
    pub(super) fn backpack(&self, rules: Rules) -> Result<PlayerBackpack, String> {
        load(&self.level, rules, self.items())
    }

    pub(super) fn store_backpack(&mut self, backpack: &PlayerBackpack) -> Result<(), String> {
        store(&mut self.level, backpack)
    }

    pub(super) fn insert_backpack_item(
        &mut self,
        rules: Rules,
        stack: ItemStack,
    ) -> Result<Option<ItemStack>, String> {
        let mut backpack = load(&self.level, rules, self.items())?;
        let remainder = backpack.insert(stack, self.items())?;
        store(&mut self.level, &backpack)?;
        Ok(remainder)
    }

    pub(super) fn extract_backpack_item(
        &mut self,
        rules: Rules,
        slot: usize,
        count: u32,
    ) -> Result<Option<ItemStack>, String> {
        let mut backpack = load(&self.level, rules, self.items())?;
        let extracted = backpack.extract(slot, count);
        store(&mut self.level, &backpack)?;
        Ok(extracted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs};

    fn item_catalog() -> Items {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("data/minecraft/loot_table")).unwrap();
        fs::write(root.join("items.json"), r#"{"minecraft:stone":{}}"#).unwrap();
        let defaults = horizon_world::item_defaults::read(root).unwrap();
        let items = Items::catalog(root, &horizon_world::loot::PackOverlay::NONE, &defaults)
            .expect("minimal item catalog");
        items
    }

    fn rules() -> Rules {
        Rules::new(5, 9, 9, BTreeSet::new()).unwrap()
    }

    fn component_stack(items: &Items) -> ItemStack {
        let raw = Tag::compound([
            ("id", Tag::String("minecraft:stone".into())),
            ("count", Tag::Int(3)),
            (
                "components",
                Tag::compound([(
                    "minecraft:custom_data",
                    Tag::compound([("marker", Tag::Int(73))]),
                )]),
            ),
        ]);
        let stack = item_nbt::item_from_nbt(&raw).unwrap();
        assert_eq!(stack.max_stack_size(items), 64);
        stack
    }

    #[test]
    fn player_nbt_round_trip_keeps_full_stacks_and_unlocked_capacity() {
        let items = item_catalog();
        let mut backpack = PlayerBackpack::new(rules());
        assert_eq!(backpack.capacity(), 9);
        for _ in 0..3 {
            assert!(backpack.unlock_slot());
        }
        assert_eq!(backpack.capacity(), 12);

        let stack = component_stack(&items);
        assert_eq!(backpack.insert(stack.clone(), &items).unwrap(), None);
        let mut level = Level {
            player_extra: Some(Tag::compound([("other", Tag::Int(5))])),
            ..Level::default()
        };
        store(&mut level, &backpack).unwrap();
        let player_tag = level.player_tag();
        assert_eq!(player_tag.get("other"), Some(&Tag::Int(5)));
        let mut reloaded = Level::default();
        reloaded.read_player(&player_tag);
        reloaded.player_extra = Some(player_tag);
        let loaded = load(&reloaded, rules(), &items).unwrap();
        assert_eq!(loaded.capacity(), 12);
        assert_eq!(loaded.get(0), Some(&stack));
    }

    #[test]
    fn malformed_or_newly_banned_snapshot_is_rejected_atomically() {
        let items = item_catalog();
        let mut backpack = PlayerBackpack::new(rules());
        backpack
            .set_slot(0, Some(component_stack(&items)), &items)
            .unwrap();
        let saved = backpack.to_nbt();
        let banned = Rules::new(5, 9, 9, BTreeSet::from(["minecraft:stone".to_owned()])).unwrap();
        assert!(PlayerBackpack::from_nbt(Some(&saved), banned, &items).is_err());

        let duplicate = Tag::compound([
            ("capacity", Tag::Int(9)),
            (
                "items",
                Tag::List(vec![
                    Tag::compound([
                        ("slot", Tag::Int(0)),
                        ("id", Tag::String("minecraft:stone".into())),
                        ("count", Tag::Int(1)),
                    ]),
                    Tag::compound([
                        ("slot", Tag::Int(0)),
                        ("id", Tag::String("minecraft:stone".into())),
                        ("count", Tag::Int(1)),
                    ]),
                ]),
            ),
        ]);
        assert!(PlayerBackpack::from_nbt(Some(&duplicate), rules(), &items).is_err());
    }
}
