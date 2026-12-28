// game-module-visibility: pub
//! Player-owned Curios equipment, kept in the player's own NBT record.
//!
//! This module provides validated data and persistence APIs. A visible Curios
//! inventory screen and equipment rendering are not wired here yet.
use horizon_client::{items::ItemStack, save::Level};
use horizon_client_core::nbt_value::{number, text};
use horizon_core::nbt::Tag;
use horizon_items::item_nbt;
use std::collections::BTreeMap;
use tachyon_mod_support::curios::{self, Slot};

/// Private player-record field used by this native Curios integration.
pub const PLAYER_DATA_KEY: &str = "tachyon:curios_equipment";

/// Full component-bearing stacks keyed by Curios slot and its index.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerCurios {
    stacks: BTreeMap<(String, u16), ItemStack>,
}

impl PlayerCurios {
    pub fn get(&self, slot: &str, index: u16) -> Option<&ItemStack> {
        self.stacks.get(&(slot.to_owned(), index))
    }

    pub fn occupied(&self) -> impl Iterator<Item = (&str, u16, &ItemStack)> {
        self.stacks
            .iter()
            .map(|((slot, index), stack)| (slot.as_str(), *index, stack))
    }

    /// Equip a complete stack after checking the active Curios slot definition.
    /// Invalid or occupied destinations leave this snapshot unchanged.
    pub fn equip(
        &mut self,
        slots: &[Slot],
        slot: &str,
        index: u16,
        stack: ItemStack,
    ) -> Result<(), String> {
        if stack.count == 0 {
            return Err("empty item stacks cannot be equipped".into());
        }
        let mut validation = curios::Equipment::default();
        validation.equip(slots, slot, index, stack.item.as_ref())?;
        let key = (slot.to_owned(), index);
        if self.stacks.contains_key(&key) {
            return Err(format!("occupied slot {slot}[{index}]"));
        }
        self.stacks.insert(key, stack);
        Ok(())
    }

    pub fn unequip(&mut self, slot: &str, index: u16) -> Option<ItemStack> {
        self.stacks.remove(&(slot.to_owned(), index))
    }

    /// Encode the complete stack payload, including item components.
    pub fn to_nbt(&self) -> Tag {
        Tag::List(
            self.stacks
                .iter()
                .map(|((slot, index), stack)| {
                    let mut fields = vec![
                        ("slot", Tag::String(slot.as_str().into())),
                        ("index", Tag::Int(i32::from(*index))),
                    ];
                    fields.extend(item_nbt::encode_item(stack));
                    Tag::compound(fields)
                })
                .collect(),
        )
    }

    /// Read and revalidate the entire saved snapshot against the active pack.
    /// Any malformed, unknown, duplicate, or disallowed entry rejects the full
    /// snapshot before a caller can apply part of it.
    pub fn from_nbt(tag: Option<&Tag>, slots: &[Slot]) -> Result<Self, String> {
        let Some(tag) = tag else {
            return Ok(Self::default());
        };
        let Tag::List(entries) = tag else {
            return Err("Curios player equipment must be a list".into());
        };
        let mut result = Self::default();
        let mut validation = curios::Equipment::default();
        for entry in entries {
            let slot = text(entry.get("slot"))
                .ok_or_else(|| "Curios equipment entry has no slot id".to_owned())?;
            let raw_index = number(entry.get("index"))
                .ok_or_else(|| format!("Curios equipment entry for {slot} has no index"))?;
            let index = u16::try_from(raw_index)
                .map_err(|_| format!("Curios equipment index {raw_index} is out of range"))?;
            let stack = item_nbt::item_from_nbt(entry).ok_or_else(|| {
                format!("Curios equipment entry for {slot}[{index}] has no valid item")
            })?;
            if stack.count == 0 {
                return Err(format!("empty item stack in Curios slot {slot}[{index}]"));
            }
            validation
                .equip(slots, &slot, index, stack.item.as_ref())
                .map_err(|error| format!("Curios equipment load: {error}"))?;
            let key = (slot.clone(), index);
            if result.stacks.insert(key, stack).is_some() {
                return Err(format!("duplicate Curios slot {slot}[{index}]"));
            }
        }
        Ok(result)
    }
}

/// Load the player's Curios equipment from the current player record.
pub fn load(level: &Level, slots: &[Slot]) -> Result<PlayerCurios, String> {
    let Some(extra) = level.player_extra.as_ref() else {
        return Ok(PlayerCurios::default());
    };
    if !matches!(extra, Tag::Compound(_)) {
        return Err("player extra data must be a compound".into());
    }
    PlayerCurios::from_nbt(extra.get(PLAYER_DATA_KEY), slots)
}

/// Save a Curios snapshot into the player record, retaining unrelated player
/// fields for vanilla and LAN player-data round trips.
pub fn store(level: &mut Level, equipment: &PlayerCurios) -> Result<(), String> {
    let tag = equipment.to_nbt();
    let extra = level
        .player_extra
        .get_or_insert_with(|| Tag::Compound(Default::default()));
    let Tag::Compound(map) = extra else {
        return Err("player extra data must be a compound".into());
    };
    if equipment.stacks.is_empty() {
        map.remove(&PLAYER_DATA_KEY.into());
    } else {
        map.insert(PLAYER_DATA_KEY.into(), tag);
    }
    Ok(())
}

/// Validate, modify, and then persist a player's current snapshot atomically.
pub fn equip(
    level: &mut Level,
    slots: &[Slot],
    slot: &str,
    index: u16,
    stack: ItemStack,
) -> Result<(), String> {
    let mut equipment = load(level, slots)?;
    equipment.equip(slots, slot, index, stack)?;
    store(level, &equipment)
}

/// Remove one item from the player's snapshot and return the complete stack.
pub fn unequip(
    level: &mut Level,
    slots: &[Slot],
    slot: &str,
    index: u16,
) -> Result<Option<ItemStack>, String> {
    let mut equipment = load(level, slots)?;
    let Some(stack) = equipment.unequip(slot, index) else {
        return Ok(None);
    };
    store(level, &equipment)?;
    Ok(Some(stack))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn slots(items: &[&str]) -> Vec<Slot> {
        vec![Slot {
            id: "head".into(),
            size: 2,
            order: 0,
            icon: None,
            render_toggle: true,
            items: items
                .iter()
                .map(|item| (*item).to_owned())
                .collect::<BTreeSet<_>>(),
        }]
    }

    fn component_stack() -> ItemStack {
        let raw = Tag::compound([
            ("id", Tag::String("example:charm".into())),
            ("count", Tag::Int(2)),
            (
                "components",
                Tag::compound([(
                    "minecraft:custom_data",
                    Tag::compound([("marker", Tag::Int(73))]),
                )]),
            ),
        ]);
        item_nbt::item_from_nbt(&raw).unwrap()
    }

    #[test]
    fn local_player_nbt_round_trip_keeps_complete_curios_stacks() {
        let definitions = slots(&["example:charm"]);
        let mut level = Level {
            player_extra: Some(Tag::compound([("unrelated_player_field", Tag::Int(9))])),
            ..Level::default()
        };
        let stack = component_stack();
        equip(&mut level, &definitions, "head", 1, stack.clone()).unwrap();
        assert!(equip(&mut level, &definitions, "head", 1, stack.clone()).is_err());
        assert!(equip(&mut level, &definitions, "head", 2, stack.clone()).is_err());
        assert!(
            equip(
                &mut level,
                &definitions,
                "head",
                0,
                ItemStack {
                    item: "example:boot".into(),
                    count: 1,
                    damage: 0,
                    extra: None,
                }
            )
            .is_err()
        );

        let player_tag = level.player_tag();
        assert_eq!(player_tag.get("unrelated_player_field"), Some(&Tag::Int(9)));
        let mut loaded = Level::default();
        loaded.read_player(&player_tag);
        loaded.player_extra = Some(player_tag);
        let equipment = load(&loaded, &definitions).unwrap();
        let restored = equipment.get("head", 1).unwrap();
        assert_eq!(restored, &stack);
        assert_eq!(
            item_nbt::item_to_nbt(restored),
            item_nbt::item_to_nbt(&stack)
        );
        assert_eq!(
            unequip(&mut loaded, &definitions, "head", 1).unwrap(),
            Some(stack)
        );
        assert!(
            load(&loaded, &definitions)
                .unwrap()
                .get("head", 1)
                .is_none()
        );
    }

    #[test]
    fn changed_definitions_and_malformed_snapshots_fail_without_partial_updates() {
        let definitions = slots(&["example:charm"]);
        let stack = component_stack();
        let mut valid = PlayerCurios::default();
        valid.equip(&definitions, "head", 0, stack.clone()).unwrap();
        let mut entries = match valid.to_nbt() {
            Tag::List(entries) => entries,
            _ => unreachable!(),
        };
        let mut invalid_fields = vec![("slot", Tag::String("head".into())), ("index", Tag::Int(1))];
        invalid_fields.extend(item_nbt::encode_item(&ItemStack {
            item: "example:boot".into(),
            count: 1,
            damage: 0,
            extra: None,
        }));
        entries.push(Tag::compound(invalid_fields));
        let changed_definitions = Level {
            player_extra: Some(Tag::compound([(PLAYER_DATA_KEY, valid.to_nbt())])),
            ..Level::default()
        };
        assert!(load(&changed_definitions, &slots(&["example:boot"])).is_err());

        let before = Tag::compound([(PLAYER_DATA_KEY, Tag::List(entries))]);
        let mut level = Level {
            player_extra: Some(before.clone()),
            ..Level::default()
        };
        assert!(load(&level, &definitions).is_err());
        assert!(load(&level, &slots(&["example:boot"])).is_err());
        assert!(equip(&mut level, &definitions, "head", 1, stack).is_err());
        assert_eq!(level.player_extra, Some(before));
    }
}
