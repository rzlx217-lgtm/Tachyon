//! Curios 9.6.1 data used by All of Create. Tachyon starts players with five
//! configured slots, and a pack player assignment can replace that default. A
//! slot definition alone never grants it.
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Curios slots granted to a player by the Tachyon modpack. Keeping this list
/// in the native layer gives the game and save loader one canonical contract.
pub const PLAYER_SLOT_IDS: [&str; 5] = ["head", "body", "back", "belt", "linked_typewriter"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub id: String,
    pub size: u16,
    pub order: i32,
    pub icon: Option<String>,
    pub render_toggle: bool,
    pub items: BTreeSet<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
enum Operation {
    #[default]
    Set,
    Add,
    Remove,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Definition {
    replace: bool,
    size: Option<u16>,
    operation: Operation,
    order: Option<i32>,
    icon: Option<String>,
    render_toggle: Option<bool>,
    validators: Vec<String>,
}

#[derive(Default)]
struct Layout {
    base: Option<u16>,
    modifier: i64,
    order: Option<i32>,
    icon: Option<String>,
    render_toggle: Option<bool>,
}

impl Layout {
    fn merge(&mut self, d: Definition) {
        // SET and cumulative adjustments are separate, so a later SET cannot
        // swallow an earlier ADD unless the pack explicitly requests replacement.
        if let Some(n) = d.size {
            if d.replace {
                self.modifier = 0;
            }
            match d.operation {
                Operation::Set => {
                    self.base = Some(if d.replace {
                        n
                    } else {
                        n.max(self.base.unwrap_or(0))
                    })
                }
                Operation::Add => self.modifier += i64::from(n),
                Operation::Remove => self.modifier -= i64::from(n),
            }
        }
        if let Some(n) = d.order {
            self.order = Some(if d.replace {
                n
            } else {
                n.min(self.order.unwrap_or(n))
            });
        }
        if let Some(toggle) = d.render_toggle {
            self.render_toggle = Some(toggle && (d.replace || self.render_toggle.unwrap_or(true)));
        }
        if d.icon.is_some() {
            self.icon = d.icon;
        }
    }
}

#[derive(Deserialize)]
struct Assignment {
    #[serde(default)]
    replace: bool,
    entities: Vec<String>,
    slots: Vec<String>,
}

#[derive(Deserialize)]
struct ItemTag {
    #[serde(rename = "neoforge:conditions")]
    conditions: Option<serde_json::Value>,
    #[serde(default)]
    replace: bool,
    values: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    Direct(String),
    Detailed {
        id: String,
        required: Option<bool>,
        #[serde(rename = "neoforge:conditions")]
        conditions: Option<serde_json::Value>,
    },
}

enum Resource<'a> {
    Slot(&'a str),
    Assignment,
    Tag(&'a str, &'a str),
}

fn valid_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

fn resource(path: &str) -> Option<Resource<'_>> {
    let (ns, tail) = path
        .strip_prefix("data/")?
        .strip_suffix(".json")?
        .split_once('/')?;
    // Only claim the Curios namespace and the external tag referenced by
    // Supplementaries' belt. Other item tags belong to the main pack loader.
    if let Some(name) = tail.strip_prefix("tags/item/") {
        return ((ns == "curios" || (ns == "supplementaries" && name == "keys"))
            && name.split('/').all(valid_name))
        .then_some(Resource::Tag(ns, name));
    }
    let (folder, name) = tail.rsplit_once('/')?;
    if !valid_name(ns) || !valid_name(name) {
        return None;
    }
    match folder {
        "curios/slots" => Some(Resource::Slot(name)),
        "curios/entities" => Some(Resource::Assignment),
        _ => None,
    }
}

/// Feed archive paths in increasing resource priority. No dependency on JAR
/// traversal order between definitions, player assignments and item tags.
#[derive(Default)]
pub struct Loader {
    definitions: BTreeMap<String, Layout>,
    assigned: BTreeSet<String>,
    tags: BTreeMap<String, Vec<Entry>>,
}

impl Loader {
    pub fn accepts(path: &str) -> bool {
        resource(path).is_some()
    }

    /// Assign the five Curios slots used by a Tachyon player. Definitions are
    /// still loaded from resource packs, so a missing definition remains
    /// unavailable instead of creating an implicit slot.
    pub fn assign_default_player_slots(&mut self) {
        self.assigned
            .extend(PLAYER_SLOT_IDS.into_iter().map(str::to_owned));
    }

    /// Assign player slots after validating their identifiers. This is the
    /// player-integration entry point used by a host after loading its packs.
    pub fn assign_player_slots<I, S>(&mut self, slots: I) -> Result<(), String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut ids = BTreeSet::new();
        for slot in slots {
            let id = slot.as_ref();
            if !valid_name(id) {
                return Err(format!("invalid player slot identifier {id}"));
            }
            ids.insert(id.to_owned());
        }
        self.assigned.extend(ids);
        Ok(())
    }

    pub fn load(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        let invalid = |err: serde_json::Error| format!("{path}: {err}");
        match resource(path) {
            Some(Resource::Slot(id)) => {
                let d: Definition = serde_json::from_slice(bytes).map_err(invalid)?;
                if d.validators.iter().any(|v| v != "curios:tag") {
                    return Err(format!("{path}: unsupported slot validator"));
                }
                self.definitions.entry(id.into()).or_default().merge(d);
            }
            Some(Resource::Assignment) => {
                let a: Assignment = serde_json::from_slice(bytes).map_err(invalid)?;
                if a.entities
                    .iter()
                    .any(|e| e == "player" || e == "minecraft:player")
                {
                    if a.slots.iter().any(|id| !valid_name(id)) {
                        return Err(format!("{path}: invalid slot identifier"));
                    }
                    if a.replace {
                        self.assigned.clear();
                    }
                    self.assigned.extend(a.slots);
                }
            }
            Some(Resource::Tag(ns, id)) => {
                let tag: ItemTag = serde_json::from_slice(bytes).map_err(invalid)?;
                if tag.conditions.is_some() {
                    return Ok(());
                }
                let items = self.tags.entry(format!("{ns}:{id}")).or_default();
                if tag.replace {
                    items.clear();
                }
                items.extend(tag.values);
            }
            None => return Err(format!("{path}: not a supported Curios resource")),
        }
        Ok(())
    }

    /// Without an item registry, expose only fully required paths. Conditional
    /// items (e.g. Supplementaries flags) stay unavailable in both modes.
    pub fn player_slots(&self) -> Vec<Slot> {
        self.resolve(|_, required| required)
    }

    /// Only offer items known to the destination registry, including optional ones.
    pub fn player_slots_with(&self, exists: impl Fn(&str) -> bool) -> Vec<Slot> {
        self.resolve(|id, _| exists(id))
    }

    fn tag_items(&self, slot: &str, include: &impl Fn(&str, bool) -> bool) -> BTreeSet<String> {
        let mut items = BTreeSet::new();
        let root = format!("curios:{slot}");
        let mut pending = vec![(root.as_str(), true)];
        let mut visited = BTreeSet::new();
        // The same nested tag can appear first through an optional path and
        // later through a required one. Follow each kind of path at most once.
        while let Some((tag, required_path)) = pending.pop() {
            let Some(entries) = self.tags.get(tag) else {
                continue;
            };
            if !visited.insert((tag, required_path)) {
                continue;
            }
            for entry in entries {
                let (id, required) = match entry {
                    Entry::Direct(id) => (id, true),
                    Entry::Detailed {
                        id,
                        required,
                        conditions: None,
                    } => (id, required.unwrap_or(true)),
                    Entry::Detailed { .. } => continue,
                };
                let required = required_path && required;
                if let Some(nested) = id.strip_prefix('#') {
                    pending.push((nested, required));
                    continue;
                }
                let (ns, name) = id.split_once(':').unwrap_or(("minecraft", id));
                if !valid_name(ns) || !name.split('/').all(valid_name) {
                    continue;
                }
                let item = format!("{ns}:{name}");
                if include(&item, required) {
                    items.insert(item);
                }
            }
        }
        items
    }

    fn resolve(&self, include: impl Fn(&str, bool) -> bool) -> Vec<Slot> {
        let mut slots = Vec::new();
        for id in &self.assigned {
            let Some(layout) = self.definitions.get(id) else {
                continue;
            };
            let size = (i64::from(layout.base.unwrap_or(1)) + layout.modifier)
                .clamp(0, i64::from(u16::MAX)) as u16;
            slots.push(Slot {
                id: id.clone(),
                size,
                order: layout.order.unwrap_or(1000),
                icon: layout.icon.clone(),
                render_toggle: layout.render_toggle.unwrap_or(true),
                items: self.tag_items(id, &include),
            });
        }
        slots.sort_by_key(|s| s.order);
        slots
    }
}

/// A decoded save snapshot which rejects duplicate JSON object keys instead of
/// silently accepting whichever value serde_json happens to retain.
struct EquipmentSnapshot(BTreeMap<String, BTreeMap<u16, String>>);

impl<'de> Deserialize<'de> for EquipmentSnapshot {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct SnapshotVisitor;

        impl<'de> Visitor<'de> for SnapshotVisitor {
            type Value = EquipmentSnapshot;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a Curios slot-to-index equipment map")
            }

            fn visit_map<M>(self, mut map: M) -> Result<Self::Value, M::Error>
            where
                M: MapAccess<'de>,
            {
                let mut slots = BTreeMap::new();
                while let Some((slot, items)) = map.next_entry::<String, SlotSnapshot>()? {
                    if slots.insert(slot.clone(), items.0).is_some() {
                        return Err(de::Error::custom(format!("duplicate Curios slot {slot}")));
                    }
                }
                Ok(EquipmentSnapshot(slots))
            }
        }

        deserializer.deserialize_map(SnapshotVisitor)
    }
}

struct SlotSnapshot(BTreeMap<u16, String>);

impl<'de> Deserialize<'de> for SlotSnapshot {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct SlotVisitor;

        impl<'de> Visitor<'de> for SlotVisitor {
            type Value = SlotSnapshot;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a Curios index-to-item map")
            }

            fn visit_map<M>(self, mut map: M) -> Result<Self::Value, M::Error>
            where
                M: MapAccess<'de>,
            {
                let mut items = BTreeMap::new();
                while let Some((index, item)) = map.next_entry::<u16, String>()? {
                    if items.insert(index, item).is_some() {
                        return Err(de::Error::custom(format!(
                            "duplicate Curios item index {index}"
                        )));
                    }
                }
                Ok(SlotSnapshot(items))
            }
        }

        deserializer.deserialize_map(SlotVisitor)
    }
}

/// Per-player item IDs for validation. The inventory still owns stack components.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Equipment(BTreeMap<String, BTreeMap<u16, String>>);

/// Alias used by game integrations to make ownership explicit at call sites.
pub type PlayerEquipment = Equipment;

impl Equipment {
    pub fn get(&self, slot: &str, index: u16) -> Option<&str> {
        self.0.get(slot)?.get(&index).map(String::as_str)
    }

    /// Iterate occupied destinations in deterministic slot/index order.
    pub fn occupied(&self) -> impl Iterator<Item = (&str, u16, &str)> {
        self.0.iter().flat_map(|(slot, items)| {
            items
                .iter()
                .map(move |(index, item)| (slot.as_str(), *index, item.as_str()))
        })
    }

    /// Invalid or occupied destinations leave the original equipment intact.
    pub fn equip(
        &mut self,
        slots: &[Slot],
        slot: &str,
        index: u16,
        item: &str,
    ) -> Result<(), String> {
        let Some(layout) = slots.iter().find(|s| s.id == slot) else {
            return Err(format!("unknown slot {slot}"));
        };
        if index >= layout.size || !layout.items.contains(item) {
            return Err(format!("{item} cannot be equipped in {slot}[{index}]"));
        }
        if self.get(slot, index).is_some() {
            return Err(format!("occupied slot {slot}[{index}]"));
        }
        self.0
            .entry(slot.into())
            .or_default()
            .insert(index, item.into());
        Ok(())
    }

    pub fn unequip(&mut self, slot: &str, index: u16) -> Option<String> {
        let item = self.0.get_mut(slot)?.remove(&index);
        if self.0.get(slot).is_some_and(|items| items.is_empty()) {
            self.0.remove(slot);
        }
        item
    }

    /// Persist only occupied Curios destinations. Slot definitions and item
    /// components stay owned by the active pack and are revalidated on load.
    pub fn save(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&self.0).map_err(|e| format!("curios equipment save: {e}"))
    }

    /// Load a player equipment snapshot against the current pack definitions.
    /// Invalid slots, indices and item tags are rejected atomically.
    pub fn load(bytes: &[u8], slots: &[Slot]) -> Result<Self, String> {
        let EquipmentSnapshot(raw) =
            serde_json::from_slice(bytes).map_err(|e| format!("curios equipment load: {e}"))?;
        let mut equipment = Self::default();
        for (slot, items) in raw {
            if !slots.iter().any(|layout| layout.id == slot) {
                return Err(format!("curios equipment load: unknown slot {slot}"));
            }
            for (index, item) in items {
                equipment
                    .equip(slots, &slot, index, &item)
                    .map_err(|e| format!("curios equipment load: {e}"))?;
            }
        }
        Ok(equipment)
    }

    /// Compatibility spelling for hosts that use `load_with` for validated
    /// component snapshots.
    pub fn load_with(bytes: &[u8], slots: &[Slot]) -> Result<Self, String> {
        Self::load(bytes, slots)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "data/curios/curios/slots/head.json";
    const PLAYER: &str = "data/example/curios/entities/players.json";
    const ITEMS: &str = "data/curios/tags/item/head.json";

    fn load(loader: &mut Loader, path: &str, json: &str) {
        assert!(Loader::accepts(path));
        loader.load(path, json.as_bytes()).unwrap();
    }

    #[test]
    fn only_assigned_and_declared_slots_are_offered_once_in_order() {
        let mut loader = Loader::default();
        load(
            &mut loader,
            PLAYER,
            r#"{"entities":["player"],"slots":["back","head","missing"]}"#,
        );
        load(
            &mut loader,
            PLAYER,
            r#"{"entities":["minecraft:player"],"slots":["back"]}"#,
        );
        load(
            &mut loader,
            PLAYER,
            r#"{"entities":["minecraft:zombie"],"replace":true,"slots":["ring"]}"#,
        );
        load(&mut loader, "data/curios/curios/slots/ring.json", "{}");
        load(
            &mut loader,
            "data/example/curios/slots/back.json",
            r#"{"render_toggle":false}"#,
        );
        load(
            &mut loader,
            HEAD,
            r#"{"order":40,"validators":["curios:tag"]}"#,
        );
        let slots = loader.player_slots();
        assert_eq!(
            slots.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["head", "back"]
        );
        assert_eq!(slots[1].size, 1);
        assert!(!slots[1].render_toggle);
        load(
            &mut loader,
            PLAYER,
            r#"{"entities":["player"],"replace":true,"slots":["ring"]}"#,
        );
        let slots = loader.player_slots();
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].id, "ring");
    }

    #[test]
    fn tags_merge_then_replace_and_unknown_conditions_do_not_grant_access() {
        let mut loader = Loader::default();
        load(&mut loader, ITEMS, r#"{"values":["example:old"]}"#);
        load(
            &mut loader,
            ITEMS,
            r#"{"replace":true,"values":["example:hat"]}"#,
        );
        load(
            &mut loader,
            ITEMS,
            r##"{"values":["#example:set", "example:helm", {"id":"example:opt","required":false},{"id":"example:quiver","neoforge:conditions":[{}]}]}"##,
        );
        load(&mut loader, HEAD, "{}");
        load(
            &mut loader,
            PLAYER,
            r#"{"entities":["player"],"slots":["head"]}"#,
        );
        assert_eq!(
            loader.player_slots()[0].items,
            BTreeSet::from(["example:hat".into(), "example:helm".into()])
        );
        assert_eq!(
            loader.player_slots_with(|id| id != "example:helm")[0].items,
            BTreeSet::from(["example:hat".into(), "example:opt".into()])
        );
    }

    #[test]
    fn belt_follows_replaced_key_tags_and_validates_equipment_against_the_live_registry() {
        let mut loader = Loader::default();
        loader.assign_default_player_slots();
        load(&mut loader, "data/example/curios/slots/belt.json", "{}");
        load(
            &mut loader,
            "data/curios/tags/item/belt.json",
            r##"{"values":["#supplementaries:keys"]}"##,
        );
        let keys = "data/supplementaries/tags/item/keys.json";
        load(&mut loader, keys, r#"{"values":["example:obsolete"]}"#);
        load(
            &mut loader,
            keys,
            r##"{"replace":true,"values":[
            {"id":"supplementaries:key","neoforge:conditions":[{"type":"supplementaries:flag","flag":"key"}]},
            {"id":"suppsquared:heavy_key","required":false},"#curios:extras/spare"]}"##,
        );
        load(
            &mut loader,
            keys,
            r#"{"replace":true,"neoforge:conditions":[{"type":"example:unknown"}],"values":["example:locked"]}"#,
        );
        load(
            &mut loader,
            "data/curios/tags/item/extras/spare.json",
            r##"{"values":["#curios:belt","example:spare"]}"##,
        );
        assert_eq!(
            loader.player_slots()[0].items,
            BTreeSet::from(["example:spare".into()])
        );
        let active = loader.player_slots_with(|id| id != "example:spare");
        assert_eq!(
            active[0].items,
            BTreeSet::from(["suppsquared:heavy_key".into()])
        );
        let mut equipment = Equipment::default();
        equipment
            .equip(&active, "belt", 0, "suppsquared:heavy_key")
            .unwrap();
        let saved = equipment.save().unwrap();
        let removed = loader.player_slots_with(|id| id != "suppsquared:heavy_key");
        assert!(Equipment::load(&saved, &removed).is_err());
    }

    #[test]
    fn pack_priority_adjusts_size_and_failed_overrides_are_atomic() {
        let mut loader = Loader::default();
        load(
            &mut loader,
            PLAYER,
            r#"{"entities":["player"],"slots":["head"]}"#,
        );
        load(&mut loader, HEAD, r#"{"size":3,"order":16}"#);
        load(&mut loader, HEAD, r#"{"size":2,"operation":"ADD"}"#);
        load(&mut loader, HEAD, r#"{"size":1,"order":32}"#);
        assert_eq!(loader.player_slots()[0].size, 5);
        assert_eq!(loader.player_slots()[0].order, 16);
        load(&mut loader, HEAD, r#"{"size":1,"order":32,"replace":true}"#);
        assert!(loader.load(HEAD, br#"{"size":-1}"#).is_err());
        assert!(
            loader
                .load(HEAD, br#"{"size":9,"validators":["example:custom"]}"#)
                .is_err()
        );
        assert_eq!(loader.player_slots()[0].size, 1);
        assert_eq!(loader.player_slots()[0].order, 32);
        load(&mut loader, HEAD, r#"{"size":2,"operation":"REMOVE"}"#);
        assert_eq!(loader.player_slots()[0].size, 0);
    }

    #[test]
    fn default_player_slots_are_assignable_and_equipment_round_trips_atomically() {
        let mut loader = Loader::default();
        loader.assign_default_player_slots();
        for id in PLAYER_SLOT_IDS {
            load(
                &mut loader,
                &format!("data/example/curios/slots/{id}.json"),
                r#"{"size":1}"#,
            );
            load(
                &mut loader,
                &format!("data/curios/tags/item/{id}.json"),
                &format!(r#"{{"values":["example:{id}"]}}"#),
            );
        }
        let slots = loader.player_slots();
        let mut ids = slots
            .iter()
            .map(|slot| slot.id.as_str())
            .collect::<Vec<_>>();
        ids.sort_unstable();
        let mut expected = PLAYER_SLOT_IDS.to_vec();
        expected.sort_unstable();
        assert_eq!(ids, expected);
        let mut equipment = Equipment::default();
        equipment.equip(&slots, "head", 0, "example:head").unwrap();
        equipment
            .equip(&slots, "linked_typewriter", 0, "example:linked_typewriter")
            .unwrap();
        let bytes = equipment.save().unwrap();
        assert_eq!(Equipment::load(&bytes, &slots).unwrap(), equipment);
        assert!(Equipment::load(br#"{"head":{"1":"example:head"}}"#, &slots).is_err());
        assert_eq!(equipment.get("head", 0), Some("example:head"));
        assert_eq!(
            equipment.unequip("head", 0).as_deref(),
            Some("example:head")
        );
        assert_eq!(equipment.get("head", 0), None);
    }

    #[test]
    fn equipment_load_rejects_unknown_empty_slots_and_duplicate_snapshot_keys() {
        let mut loader = Loader::default();
        load(
            &mut loader,
            PLAYER,
            r#"{"entities":["player"],"slots":["head"]}"#,
        );
        load(&mut loader, HEAD, "{}");
        load(&mut loader, ITEMS, r#"{"values":["example:hat"]}"#);
        let slots = loader.player_slots();

        assert!(Equipment::load(br#"{"unknown":{}}"#, &slots).is_err());
        assert!(
            Equipment::load(br#"{"head":{"0":"example:hat","0":"example:hat"}}"#, &slots).is_err()
        );
        assert!(
            Equipment::load(
                br#"{"head":{"0":"example:hat"},"head":{"0":"example:hat"}}"#,
                &slots
            )
            .is_err()
        );
    }

    #[test]
    fn custom_player_slot_assignment_rejects_invalid_ids() {
        let mut loader = Loader::default();
        assert!(loader.assign_player_slots(["head", "bad/id"]).is_err());
        assert!(loader.assign_player_slots(["head", "body"]).is_ok());
    }

    #[test]
    fn rejected_equips_do_not_displace_or_duplicate_an_item() {
        let mut loader = Loader::default();
        load(
            &mut loader,
            PLAYER,
            r#"{"entities":["player"],"slots":["head"]}"#,
        );
        load(&mut loader, HEAD, "{}");
        load(
            &mut loader,
            ITEMS,
            r#"{"values":["create:goggles","example:hat"]}"#,
        );
        let slots = loader.player_slots();
        let mut equipment = Equipment::default();
        assert!(equipment.equip(&slots, "head", 0, "example:boot").is_err());
        assert!(
            equipment
                .equip(&slots, "head", 1, "create:goggles")
                .is_err()
        );
        assert!(
            equipment
                .equip(&slots, "back", 0, "create:goggles")
                .is_err()
        );
        equipment
            .equip(&slots, "head", 0, "create:goggles")
            .unwrap();
        assert!(equipment.equip(&slots, "head", 0, "example:hat").is_err());
        assert_eq!(
            equipment.unequip("head", 0).as_deref(),
            Some("create:goggles")
        );
        assert!(equipment.unequip("head", 0).is_none());
    }
}
