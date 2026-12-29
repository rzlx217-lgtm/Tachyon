//! The block entity keeps the complete Simulated key list. The physics cell
//! only needs the two item ids for each key the client keyboard can send.
use super::{BLOCK, Target};
use crate::net::{TYPEWRITER_KEYS, valid_typewriter_frequency};
use crate::server::receiver::dyed_color;
use crate::server::{BlockCell, CargoBlock, State, error, persist};
use create_kinetics::rules::redstone_link::{Frequency, Key};
use mod_api::{BlockEntityPart, BlockPart, Compound, ServerHost, Tag, Text};

pub(in crate::server) struct Keyboard;

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("linked_typewriter")
        .blocks(&[BLOCK])
        .build();
    r.block_entity_part(&kind, Keyboard)
        .expect("linked typewriter storage");
}

#[mod_api::horizon_part]
impl BlockPart for Keyboard {
    fn has_analog_output(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::HasAnalogOutputEvent,
    ) {
        event.output = true;
    }
    fn analog_output(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::AnalogOutputEvent,
    ) {
        event.output = if level
            .state_string(event.state)
            .is_some_and(|s| crate::server::CreateState::parse(&s).flag("powered"))
        {
            15
        } else {
            0
        };
    }
}
#[mod_api::horizon_part]
impl BlockEntityPart for Keyboard {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(initial())
    }
    fn block_entity_on_load(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::BlockEntityOnLoadEvent,
    ) {
        if let mod_api::HostSide::Server(host) = host
            && !crate::server::gust::transfer_in_progress()
        {
            super::ground::reset_lamp(host, event.entity);
        }
    }
    fn block_entity_update_tag(
        &self,
        _: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        // Only the controller receives the projected bindings, when opening the screen.
        Some(Compound::new())
    }
}

fn initial() -> Compound {
    Compound::from([
        ("Keys".into(), Tag::List(Vec::new())),
        ("typedEntry".into(), Tag::String("".into())),
    ])
}

const SLOTS: [&str; 2] = ["FirstItem", "SecondItem"];

// GLFW uses ASCII for the number row, uppercase letters and space. Never
// serialize a UI row index or the translated key caption as a GLFW code.
fn glfw(index: usize) -> i32 {
    let name = TYPEWRITER_KEYS[index].0.rsplit('.').next().unwrap();
    if name == "space" {
        32
    } else {
        i32::from(name.as_bytes()[0].to_ascii_uppercase())
    }
}

fn code(entry: &Tag) -> Option<i32> {
    let Tag::Compound(fields) = entry else {
        return None;
    };
    let Tag::Int(code) = fields.get(&"GLFWKey".into())? else {
        return None;
    };
    Some(*code)
}

fn slot(fields: &Compound, name: &str) -> Result<Frequency, Text> {
    let Some(Tag::Compound(stack)) = fields.get(&name.into()) else {
        return Err(error("cargo"));
    };
    if stack.is_empty() {
        return Ok(Frequency::empty());
    }
    let Some(Tag::String(id)) = stack.get(&"id".into()) else {
        return Err(error("cargo"));
    };
    let id = id.to_string_lossy();
    if !valid_typewriter_frequency(&id) {
        return Err(error("cargo"));
    }
    Ok(Frequency::of(&id, dyed_color(stack)))
}

pub(super) fn read(data: &Compound) -> Result<Vec<Key>, Text> {
    let mut pairs = Vec::new();
    let Some(keys) = data.get(&"Keys".into()) else {
        return Ok(pairs);
    };
    let Tag::List(entries) = keys else {
        return Err(error("cargo"));
    };
    for entry in entries {
        let Some(key) = code(entry) else { continue };
        let Some(index) = (0..TYPEWRITER_KEYS.len()).find(|&i| glfw(i) == key) else {
            continue;
        };
        let Tag::Compound(fields) = entry else {
            unreachable!()
        };
        if pairs.len() <= index {
            pairs.resize_with(index + 1, || Key(Frequency::empty(), Frequency::empty()));
        }
        pairs[index] = Key(slot(fields, SLOTS[0])?, slot(fields, SLOTS[1])?);
    }
    while pairs
        .last()
        .is_some_and(|p| p.0.is_empty() && p.1.is_empty())
    {
        pairs.pop();
    }
    Ok(pairs)
}

pub(super) fn ids(keys: &[Key]) -> Vec<[String; 2]> {
    keys.iter()
        .map(|Key(a, b)| [a.item.clone(), b.item.clone()])
        .collect()
}

// The client can only select the server's opening snapshot or clear the slot.
// Compare the network identity first to keep existing unrelated components.
pub(super) fn edit(data: &mut Compound, key: u8, which: u8, stack: Compound) -> Option<Vec<Key>> {
    let key = usize::from(key);
    let which = usize::from(which);
    let keys = read(data).ok()?;
    let old = keys.get(key).map(|k| if which == 0 { &k.0 } else { &k.1 });
    let same = if stack.is_empty() {
        old.is_none_or(Frequency::is_empty)
    } else {
        let Tag::String(id) = stack.get(&"id".into())? else {
            return None;
        };
        old.is_some_and(|freq| {
            freq.item == id.to_string_lossy() && freq.color == dyed_color(&stack)
        })
    };
    if same {
        return None;
    }
    set(data, key, which, stack).ok()?;
    read(data).ok()
}

// Edit just one stack, leaving unknown key codes, other components and any
// typed text intact. Removing a key must not expose an older duplicate.
fn set(data: &mut Compound, index: usize, which: usize, stack: Compound) -> Result<(), Text> {
    let key = glfw(index);
    let Tag::List(entries) = data
        .entry("Keys".into())
        .or_insert_with(|| Tag::List(Vec::new()))
    else {
        return Err(error("cargo"));
    };
    let pos = entries
        .iter()
        .rposition(|v| code(v) == Some(key))
        .unwrap_or_else(|| {
            entries.push(Tag::Compound(Compound::from([
                ("GLFWKey".into(), Tag::Int(key)),
                (SLOTS[0].into(), Tag::Compound(Compound::new())),
                (SLOTS[1].into(), Tag::Compound(Compound::new())),
            ])));
            entries.len() - 1
        });
    let Tag::Compound(fields) = &mut entries[pos] else {
        unreachable!()
    };
    if stack.is_empty() && slot(fields, SLOTS[1 - which])?.is_empty() {
        entries.retain(|v| code(v) != Some(key));
    } else {
        fields.insert(SLOTS[which].into(), Tag::Compound(stack));
    }
    Ok(())
}

pub(in crate::server) fn restore(cell: &mut BlockCell, cargo: &mut CargoBlock) -> Result<(), Text> {
    let mut data = cargo.data()?.unwrap_or_else(initial);
    data.remove(&"CurrentUser".into());
    let mut state = crate::server::CreateState::parse(&cargo.state);
    if state.flag("powered") {
        state.set("powered", "false");
        cargo.state = state.text();
    }
    // Vessels saved before the block entity existed have only the physics projection.
    if !cell.typewriter_frequencies.is_empty() && read(&data)?.is_empty() {
        for (i, pair) in cell
            .typewriter_frequencies
            .iter()
            .take(TYPEWRITER_KEYS.len())
            .enumerate()
        {
            for (which, id) in pair.iter().enumerate() {
                if !id.is_empty() {
                    set(
                        &mut data,
                        i,
                        which,
                        Compound::from([
                            ("id".into(), Tag::String(id.as_str().into())),
                            ("count".into(), Tag::Int(1)),
                        ]),
                    )?;
                }
            }
        }
    }
    cell.typewriter_frequencies = ids(&read(&data)?);
    cargo.replace_data(&data)
}

pub(super) fn commit(
    host: &dyn ServerHost,
    state: &mut State,
    target: Target,
    key: u8,
    which: u8,
    stack: Compound,
) -> Option<Vec<Key>> {
    let (id, index) = target;
    let vessel = state.vessels.get_mut(&id)?;
    let cell = vessel.body.blocks.get_mut(index)?;
    let cargo = vessel.cargo.get_mut(index)?;
    let mut data = cargo.data().ok()??;
    let keys = edit(&mut data, key, which, stack)?;
    let old = cargo.clone();
    cargo.replace_data(&data).ok()?;
    let pairs = ids(&keys);
    let old_pairs = std::mem::replace(&mut cell.typewriter_frequencies, pairs);
    if persist(host, state).is_err() {
        let vessel = state.vessels.get_mut(&id).unwrap();
        vessel.cargo[index] = old;
        vessel.body.blocks[index].typewriter_frequencies = old_pairs;
        return None;
    }
    Some(keys)
}
