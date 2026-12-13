//! Capture the complete state before moving a block. Resolve the entire batch before
//! touching the world; on failure put back even the block whose NBT write failed.
use aeronautics_physics::Pos;
use create_kinetics::rules::contraption::{State, Transform};
use mod_api::{
    BlockState, BlockUpdateFlags, Compound, HostBlockStates, LevelRef, ServerHost, Tag, Text,
};
use serde::{Deserialize, Serialize};

pub(crate) fn error(key: &str) -> Text {
    Text::translate(format!("tachyon_aeronautics.transfer.{key}"), vec![])
}

pub(crate) fn is_container_block(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:chest" | "minecraft:trapped_chest" | "minecraft:barrel" | "minecraft:shulker_box"
    ) || block_id.ends_with("_shulker_box")
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct CargoBlock {
    pub state: String,
    nbt: Option<Vec<u8>>,
}

#[derive(Clone)]
pub(crate) struct Cell {
    pub state: BlockState,
    data: Option<Compound>,
}

impl Cell {
    pub fn empty(state: BlockState) -> Self {
        Self { state, data: None }
    }

    pub fn capture(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Result<Self, Text> {
        let state = level
            .block_state(host, pos)
            .ok_or_else(|| error("unloaded"))?;
        let data = match host.block_entity(level, pos) {
            Some(entity) => Some(entity.data(host).ok_or_else(|| error("cargo"))?),
            None if host.block_states().has_block_entity(state) == Some(false) => None,
            None => return Err(error("cargo")),
        };
        Ok(Self { state, data })
    }

    pub fn pack(&self, host: &dyn ServerHost) -> Result<CargoBlock, Text> {
        let state = host
            .block_state_string(self.state)
            .ok_or_else(|| error("state"))?;
        let nbt = self
            .data
            .as_ref()
            .map(|d| Vec::<u8>::try_from(&Tag::from(d)))
            .transpose()
            .map_err(|_| error("cargo"))?;
        Ok(CargoBlock { state, nbt })
    }

    fn write(&self, host: &mut dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
        let flags = BlockUpdateFlags::CLIENTS
            | BlockUpdateFlags::KNOWN_SHAPE
            | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS
            | BlockUpdateFlags::SKIP_ON_PLACE;
        if level.block_state(&*host, pos) != Some(self.state)
            && (level.set_block(host, pos, self.state, flags) != Ok(true)
                || level.block_state(&*host, pos) != Some(self.state))
        {
            return false;
        }
        if let Some(data) = &self.data {
            let Some(entity) = host.block_entity(level, pos) else {
                return false;
            };
            if entity.data(&*host).as_ref() != Some(data) {
                return entity.replace_data(host, data.clone()).is_ok()
                    && host
                        .block_entity(level, pos)
                        .and_then(|be| be.data(&*host))
                        .as_ref()
                        == Some(data);
            }
        }
        true
    }
}

impl CargoBlock {
    pub fn data(&self) -> Result<Option<Compound>, Text> {
        self.nbt.as_ref().map(|bytes| {
            let tag = Tag::try_from(bytes.clone()).map_err(|_| error("cargo"))?;
            Compound::try_from(tag).map_err(|_| error("cargo"))
        }).transpose()
    }

    pub fn replace_data(&mut self, data: &Compound) -> Result<(), Text> {
        self.nbt = Some(Vec::<u8>::try_from(&Tag::from(data)).map_err(|_| error("cargo"))?);
        Ok(())
    }

    pub fn unpack(&self, host: &dyn ServerHost, transform: &Transform) -> Result<Cell, Text> {
        let state = transform.apply_state(&State::parse(&self.state));
        let state = host
            .block_state_id(&state.text())
            .ok_or_else(|| error("state"))?;
        if self.nbt.is_none() && host.block_states().has_block_entity(state) != Some(false) {
            // A missing payload must not turn a carried container into an empty one.
            return Err(error("cargo"));
        }
        let data = self.data()?;
        Ok(Cell { state, data })
    }

    pub fn read_items(&self) -> Vec<(u8, String, u32)> {
        let Some(bytes) = &self.nbt else {
            return Vec::new();
        };
        let Ok(tag) = Tag::try_from(bytes.clone()) else {
            return Vec::new();
        };
        let Ok(root) = Compound::try_from(tag) else {
            return Vec::new();
        };
        let Some(Tag::List(list)) = root.get(&"Items".into()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for entry in list {
            let Tag::Compound(item) = entry else { continue };
            let slot = match item.get(&"Slot".into()) {
                Some(Tag::Byte(b)) if *b >= 0 => *b as u8,
                Some(Tag::Int(i)) if (0..=255).contains(i) => *i as u8,
                _ => continue,
            };
            let Some(Tag::String(id)) = item.get(&"id".into()) else {
                continue;
            };
            let count = match item.get(&"count".into()).or_else(|| item.get(&"Count".into())) {
                Some(Tag::Int(n)) if *n > 0 => *n as u32,
                Some(Tag::Byte(n)) if *n > 0 => *n as u32,
                _ => continue,
            };
            out.push((slot, id.to_string_lossy(), count));
        }
        out
    }

    pub fn write_items(&mut self, slots: &[(u8, String, u32)]) -> bool {
        let mut root = self
            .nbt
            .as_ref()
            .and_then(|bytes| Tag::try_from(bytes.clone()).ok())
            .and_then(|tag| Compound::try_from(tag).ok())
            .unwrap_or_default();

        // Preserve any extra component sub-tags on matching (slot, id) entries.
        let mut preserved: Vec<(u8, String, Compound)> = Vec::new();
        if let Some(Tag::List(existing)) = root.get(&"Items".into()) {
            for entry in existing {
                if let Tag::Compound(c) = entry
                    && let Some(Tag::String(id)) = c.get(&"id".into())
                {
                    let slot = match c.get(&"Slot".into()) {
                        Some(Tag::Byte(b)) if *b >= 0 => Some(*b as u8),
                        Some(Tag::Int(i)) if (0..=255).contains(i) => Some(*i as u8),
                        _ => None,
                    };
                    if let Some(s) = slot {
                        preserved.push((s, id.to_string_lossy(), c.clone()));
                    }
                }
            }
        }

        let mut list = Vec::with_capacity(slots.len());
        for (slot, id, count) in slots {
            if *count == 0 {
                continue;
            }
            let mut item = preserved
                .iter()
                .find(|(s, pid, _)| *s == *slot && pid == id)
                .map(|(_, _, c)| c.clone())
                .unwrap_or_default();
            item.insert("Slot".into(), Tag::Byte(*slot as i8));
            item.insert("id".into(), Tag::String(id.as_str().into()));
            item.insert("count".into(), Tag::Int((*count).min(99) as i32));
            list.push(Tag::from(&item));
        }
        root.insert("Items".into(), Tag::List(list));
        self.replace_data(&root).is_ok()
    }
}

pub(crate) struct Edit {
    pub pos: Pos,
    pub before: Cell,
    pub after: Cell,
}

/// The final commit includes the world-scoped vessel save. Run it only after all
/// blocks were written; on refusal both the world and vessel stay on the original side.
pub(crate) fn apply(
    host: &mut dyn ServerHost,
    level: LevelRef,
    edits: &[Edit],
    commit: impl FnOnce(&mut dyn ServerHost) -> Result<(), Text>,
) -> Result<(), Text> {
    change_batch(
        host,
        edits.len(),
        |host, i, undo| {
            let edit = &edits[i];
            (if undo { &edit.before } else { &edit.after }).write(host, level, edit.pos)
        },
        |host| commit(host),
    )
}

fn change_batch<W: ?Sized>(
    world: &mut W,
    count: usize,
    mut write: impl FnMut(&mut W, usize, bool) -> bool,
    finish: impl FnOnce(&mut W) -> Result<(), Text>,
) -> Result<(), Text> {
    let failed = (0..count).find(|&i| !write(world, i, false));
    let (attempted, reason) = match failed {
        Some(i) => (i + 1, error("write")),
        None => match finish(world) {
            Ok(()) => return Ok(()),
            Err(reason) => (count, reason),
        },
    };
    let mut complete = true;
    for j in (0..attempted).rev() {
        complete &= write(world, j, true);
    }
    if !complete {
        log::error!("Aeronautics: could not roll back a block transfer");
        return Err(error("rollback"));
    }
    Err(reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_cargo_or_save_restores_every_modified_cell() {
        for fail_at in [Some(1), None] {
            let mut cells = [1, 2, 3];
            let before = cells;
            let transfer = change_batch(
                &mut cells,
                3,
                |world, i, undo| {
                    world[i] = if undo { before[i] } else { 0 };
                    undo || fail_at != Some(i)
                },
                |_| Err(error("save")),
            );
            assert!(transfer.is_err());
            assert_eq!(cells, before);
        }
    }

    #[test]
    fn container_cargo_read_write_preserves_custom_nbt() {
        let mut stack = Compound::new();
        stack.insert("id".into(), Tag::String("minecraft:diamond".into()));
        stack.insert("count".into(), Tag::Int(17));
        stack.insert("Slot".into(), Tag::Byte(5));
        let mut root = Compound::new();
        root.insert("CustomName".into(), Tag::String("Airship Locker".into()));
        root.insert("Items".into(), Tag::List(vec![Tag::from(&stack)]));
        let bytes = Vec::<u8>::try_from(&Tag::from(&root)).unwrap();

        let mut cargo = CargoBlock {
            state: "minecraft:chest[facing=north,type=single,waterlogged=false]".into(),
            nbt: Some(bytes),
        };
        assert_eq!(cargo.read_items(), vec![(5, "minecraft:diamond".into(), 17)]);
        assert!(cargo.write_items(&[(5, "minecraft:diamond".into(), 12)]));
        assert_eq!(cargo.read_items(), vec![(5, "minecraft:diamond".into(), 12)]);

        let decoded = Compound::try_from(Tag::try_from(cargo.nbt.clone().unwrap()).unwrap()).unwrap();
        assert_eq!(
            decoded.get(&"CustomName".into()),
            Some(&Tag::String("Airship Locker".into()))
        );
    }
}
