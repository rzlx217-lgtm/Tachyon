//! Tank block entities are addressed in the coordinate system of their level.
//! Change a copy of the cargo, never the world cells reserved for rollback.
use super::{
    BlockCell, CargoBlock, CreateState, HashMap, Pos, Text, Transform, error, sublevel::number,
};
use create_kinetics::rules::fluid_tank::{self, MAX_HEIGHT, MAX_WIDTH};
use mod_api::{Compound, Tag};
use mod_create::sublevel::{globalise_controller, localise_controller};

pub(super) fn is_tank(id: &str) -> bool {
    matches!(id, "create:fluid_tank" | "create:creative_fluid_tank")
}

pub(super) fn controller(data: &Compound, pos: Pos) -> Option<Pos> {
    match data.get(&"Controller".into()) {
        None => Some(pos),
        Some(Tag::IntArray(coords)) => coords.as_slice().try_into().ok(),
        _ => None,
    }
}

fn dimensions(data: &Compound) -> Option<(i32, i32)> {
    let w = number(data, "Size").unwrap_or(1);
    let h = number(data, "Height").unwrap_or(1);
    ((1..=MAX_WIDTH).contains(&w) && (1..=MAX_HEIGHT).contains(&h)).then_some((w, h))
}

fn parts(
    blocks: &[BlockCell],
    cargo: &[CargoBlock],
) -> Result<HashMap<Pos, (usize, Compound)>, Text> {
    let mut parts = HashMap::new();
    for (i, cell) in blocks.iter().enumerate().filter(|(_, c)| is_tank(&c.id)) {
        let data = cargo[i].data()?.ok_or_else(|| error("cargo"))?;
        parts.insert(cell.local, (i, data));
    }
    Ok(parts)
}

/// A pre-M78 save has no record of the original assembly position. Recover
/// a link only for a complete footprint with a single shared old address.
fn legacy_links(
    blocks: &[BlockCell],
    parts: &HashMap<Pos, (usize, Compound)>,
) -> HashMap<Pos, Pos> {
    let mut links = HashMap::new();
    'roots: for (&root, (i, data)) in parts {
        if data.contains_key(&"Controller".into()) {
            continue;
        }
        let Some((w, h)) = dimensions(data) else {
            continue;
        };
        let mut old = None;
        let mut members = Vec::new();
        for x in 0..w {
            for y in 0..h {
                for z in 0..w {
                    if [x, y, z] == [0; 3] {
                        continue;
                    }
                    let p = [0, 1, 2].map(|a| root[a].saturating_add([x, y, z][a]));
                    let Some((j, member)) = parts.get(&p) else {
                        continue 'roots;
                    };
                    if blocks[*j].id != blocks[*i].id || !member.contains_key(&"Controller".into())
                    {
                        continue 'roots;
                    }
                    let Some(saved) = controller(member, p) else {
                        continue 'roots;
                    };
                    if old.replace(saved).is_some_and(|prior| prior != saved) {
                        continue 'roots;
                    }
                    members.push(p);
                }
            }
        }
        for p in members {
            links.insert(p, root);
        }
    }
    links
}

pub(super) fn capture(
    blocks: &[BlockCell],
    cargo: &mut [CargoBlock],
    origin: Option<Pos>,
) -> Result<(), Text> {
    let parts = parts(blocks, cargo)?;
    let legacy = origin.is_none().then(|| legacy_links(blocks, &parts));
    for (&pos, (i, data)) in &parts {
        if !data.contains_key(&"Controller".into()) {
            continue;
        }
        let addr = controller(data, pos).ok_or_else(|| error("cargo"))?;
        let root = match origin {
            Some(base) => {
                let offset = [0, 1, 2].map(|a| addr[a].checked_sub(base[a]));
                match offset {
                    [Some(x), Some(y), Some(z)] => Some([x, y, z]),
                    _ => None,
                }
            }
            None => legacy.as_ref().and_then(|m| m.get(&pos).copied()),
        }
        .filter(|p| {
            parts.get(p).is_some_and(|(j, head)| {
                blocks[*i].id == blocks[*j].id && !head.contains_key(&"Controller".into())
            })
        });
        let mut data = data.clone();
        localise_controller(&mut data, &|_| root.unwrap_or(pos), &|_| root.is_some());
        if root.is_none() {
            data.insert("Uninitialized".into(), Tag::Byte(1));
        }
        cargo[*i].replace_data(&data)?;
    }
    Ok(())
}

/// Moving a tank through a quarter turn can change which physical block is
/// at its minimum corner. Only controller-owned fields travel to that block.
pub(super) fn relocate(
    blocks: &[BlockCell],
    cargo: &mut [CargoBlock],
    t: &Transform,
) -> Result<(), Text> {
    let mut parts = parts(blocks, cargo)?;
    let mut groups: HashMap<Pos, Vec<Pos>> = HashMap::new();
    for (&pos, (i, data)) in &parts {
        let root = controller(data, pos).ok_or_else(|| error("cargo"))?;
        let Some((j, head)) = parts.get(&root) else {
            return Err(error("cargo"));
        };
        if blocks[*i].id != blocks[*j].id || controller(head, root) != Some(root) {
            return Err(error("cargo"));
        }
        groups.entry(root).or_default().push(pos);
    }
    for (root, group) in groups {
        let head = &parts[&root].1;
        let (w, h) = dimensions(head).ok_or_else(|| error("cargo"))?;
        let window = number(head, "Window") != Some(0);
        let mut lo = t.apply(root);
        let mut hi = lo;
        for &p in &group {
            let dest = t.apply(p);
            lo = [0, 1, 2].map(|a| lo[a].min(dest[a]));
            hi = [0, 1, 2].map(|a| hi[a].max(dest[a]));
        }
        // An incomplete tank must be rechecked by Create at its destination.
        let whole = group.len() == (w * w * h) as usize
            && [0, 1, 2].map(|a| hi[a].abs_diff(lo[a]))
                == [(w - 1) as u32, (h - 1) as u32, (w - 1) as u32];
        let new_root = if whole {
            group
                .iter()
                .copied()
                .find(|&p| t.apply(p) == lo)
                .unwrap_or(root)
        } else {
            root
        };
        if new_root != root {
            let [Some((_, a)), Some((_, b))] = parts.get_disjoint_mut([&root, &new_root]) else {
                return Err(error("cargo"));
            };
            for key in ["TankContent", "Boiler", "Synced", "Uninitialized"] {
                let from = a.remove(&key.into());
                if let Some(value) = b.remove(&key.into()) {
                    a.insert(key.into(), value);
                }
                if let Some(value) = from {
                    b.insert(key.into(), value);
                }
            }
        }
        for p in group {
            let (i, data) = parts.get_mut(&p).unwrap();
            if p == new_root {
                data.remove(&"Controller".into());
            } else {
                data.insert("Controller".into(), Tag::IntArray(new_root.to_vec()));
                globalise_controller(data, t);
            }
            if whole && t.quarters != 0 {
                let (bottom, top, shape) = fluid_tank::block_state(t.apply(p), lo, w, h, window);
                let mut state = CreateState::parse(&cargo[*i].state);
                for (key, value) in [
                    ("bottom", if bottom { "true" } else { "false" }),
                    ("top", if top { "true" } else { "false" }),
                    ("shape", shape.name()),
                ] {
                    if state.has(key) {
                        state.set(key, value);
                    }
                }
                cargo[*i].state = state.text();
            }
            cargo[*i].replace_data(data)?;
        }
    }
    Ok(())
}
