//! One preview per player. The client acknowledges a release, never supplies a block list.
use super::*;
use crate::glue::{MAX_MASS, MAX_REJECTED, MAX_SELECTED, RADIUS, SmartView};
use aeronautics_physics::catalog;
use create_kinetics::rules::{
    contraption::{self, World, relative},
    super_glue::is_side_sticky,
};
use mod_api::{LevelRef, Tag};
use std::collections::VecDeque;

#[derive(Clone)]
pub(super) struct Preview {
    pub dimension: String,
    pub view: SmartView,
    selection: Selection,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Selection {
    blocks: Vec<(Pos, BlockState)>,
    edges: Vec<[Pos; 2]>,
    rejected: Vec<Pos>,
    mass: f64,
    overflow: bool,
}

struct Grid<'a> {
    host: &'a dyn ServerHost,
    level: LevelRef,
    bounds: std::ops::Range<i32>,
    occupied: HashSet<Pos>,
}

impl Grid<'_> {
    fn loaded(&self, pos: Pos) -> bool {
        self.bounds.contains(&pos[1])
            && [0, 2]
                .into_iter()
                .all(|i| (-30_000_000..30_000_000).contains(&pos[i]))
            && self.level.is_loaded(self.host, pos)
    }
}
impl World for Grid<'_> {
    fn state(&self, pos: Pos) -> Option<CreateState> {
        if !self.loaded(pos) {
            return None;
        }
        let raw = self.level.block_state(self.host, pos)?;
        Some(CreateState::parse(&self.host.block_state_string(raw)?))
    }
    fn collision_empty(&self, pos: Pos) -> bool {
        self.level
            .block_state(self.host, pos)
            .and_then(|s| {
                self.level
                    .block_shape(self.host, s, pos, mod_api::BlockShapeKind::Collision)
            })
            .is_none_or(|boxes| !boxes.iter().any(|b| (0..3).all(|i| b[i] < b[i + 3])))
    }
    fn in_tag(&self, name: &str, tag: &str) -> bool {
        self.host
            .block_state_id(name)
            .and_then(|s| self.host.block_in_tag(s.block(), tag))
            .unwrap_or(false)
    }
    fn running(&self, pos: Pos) -> bool {
        self.host
            .block_entity(self.level, pos)
            .and_then(|be| be.data(self.host))
            .is_some_and(|c| match c.get(&"Running".into()) {
                Some(Tag::Byte(n)) => *n != 0,
                Some(Tag::Int(n)) => *n != 0,
                _ => false,
            })
    }
}

#[derive(Clone)]
struct Candidate {
    raw: BlockState,
    state: CreateState,
    shape: Vec<[f64; 6]>,
}

impl Candidate {
    fn touches(&self, other: &Self, dir: Dir) -> bool {
        let axis = dir.axis().index();
        let (lo, hi) = if dir.sign() > 0 {
            (self, other)
        } else {
            (other, self)
        };
        lo.shape.iter().any(|a| {
            a[axis + 3] >= 1.
                && hi.shape.iter().any(|b| {
                    b[axis] <= 0.
                        && (0..3).all(|i| i == axis || a[i].max(b[i]) < a[i + 3].min(b[i + 3]))
                })
        })
    }

    fn connects(&self, other: &Self, dir: Dir) -> bool {
        let (a, b) = (&self.state, &other.state);
        if chassis::is_chassis(&a.name) || chassis::is_chassis(&b.name) {
            return (chassis::is_chassis(&a.name) && chassis::is_sticky(a, dir))
                || (chassis::is_chassis(&b.name) && chassis::is_sticky(b, dir.opposite()));
        }
        let sticky =
            |s: &CreateState| s.is("minecraft:slime_block") || s.is("minecraft:honey_block");
        if sticky(a) || sticky(b) {
            return contraption::can_stick_to(a, b);
        }
        is_side_sticky(a, dir) || is_side_sticky(b, dir.opposite()) || self.touches(other, dir)
    }
}

impl Grid<'_> {
    fn candidate(&self, pos: Pos) -> Result<Option<Candidate>, bool> {
        if !self.loaded(pos) {
            return Err(true);
        }
        if self.occupied.contains(&pos) {
            return Err(false);
        }
        let raw = self.level.block_state(self.host, pos).ok_or(true)?;
        let state = CreateState::parse(&self.host.block_state_string(raw).ok_or(true)?);
        if state.is_air() {
            return Ok(None);
        }
        if catalog::is_unmovable(&state.name)
            || state.is("simulated:swivel_bearing_link_block")
            || (state.is("simulated:swivel_bearing") && state.flag("assembled"))
            || !contraption::movement_allowed(self, &state, pos)
        {
            return Err(false);
        }
        let mut shape = self
            .level
            .block_shape(self.host, raw, pos, mod_api::BlockShapeKind::Collision)
            .ok_or(true)?;
        shape.retain(|b| (0..3).all(|i| b[i] < b[i + 3]));
        if shape.is_empty() {
            return Err(false);
        }
        Ok(Some(Candidate { raw, state, shape }))
    }
}
fn scan(host: &mut dyn ServerHost, state: &State, dim: &str, seed: Pos) -> Result<Selection, Text> {
    let level = host
        .level(dim)
        .filter(|l| l.in_place(&*host))
        .ok_or_else(|| error("unloaded"))?;
    let (bottom, height) = level.height(&*host).ok_or_else(|| error("unloaded"))?;
    let mut glue = mod_create::read_super_glue(host).map_err(|_| error("save"))?;
    glue.boxes.extend(
        state
            .glued_boxes
            .get(dim)
            .into_iter()
            .flatten()
            .map(|[a, b]| GlueBox::span(*a, *b)),
    );
    let occupied = state
        .vessels
        .values()
        .filter(|v| v.dimension == dim)
        .flat_map(|v| {
            v.body.blocks.iter().map(|b| {
                v.body
                    .local_to_world(b.local.map(|n| f64::from(n) + 0.5))
                    .map(|n| n.floor() as i32)
            })
        })
        .collect();
    let grid = Grid {
        host,
        level,
        bounds: bottom..bottom.saturating_add(height),
        occupied,
    };
    let Some(root) = grid
        .candidate(seed)
        .map_err(|incomplete| error(if incomplete { "unloaded" } else { "anchor" }))?
    else {
        return Err(error("empty"));
    };
    let mut selection = Selection {
        blocks: vec![(seed, root.raw)],
        mass: catalog::classify(&root.state.name).mass_kg,
        ..Default::default()
    };
    let mut queue = VecDeque::from([(seed, root)]);
    let mut seen = HashSet::from([seed]);
    let mut rejected = HashSet::new();
    let mut rejected_order = Vec::new();
    let mut cache = HashMap::new();
    while let Some((pos, block)) = queue.pop_front() {
        for dir in Dir::ALL {
            let neighbor = relative(pos, dir, 1);
            if seen.contains(&neighbor) {
                continue;
            }
            let mut reject = || {
                if rejected.insert(neighbor) {
                    rejected_order.push(neighbor);
                }
            };
            let next = match cache
                .entry(neighbor)
                .or_insert_with(|| grid.candidate(neighbor))
            {
                Ok(Some(next)) => next,
                Ok(None) => continue,
                Err(incomplete) => {
                    selection.overflow |= *incomplete;
                    reject();
                    continue;
                }
            };
            let glued = glue.glued(pos, dir);
            if !glued && !block.connects(next, dir) {
                reject();
                continue;
            }
            let mass = selection.mass + catalog::classify(&next.state.name).mass_kg;
            if selection.blocks.len() >= MAX_SELECTED
                || mass > f64::from(MAX_MASS)
                || (0..3).any(|i| neighbor[i].abs_diff(seed[i]) > RADIUS as u32)
            {
                selection.overflow = true;
                reject();
                continue;
            }
            seen.insert(neighbor);
            selection.blocks.push((neighbor, next.raw));
            selection.mass = mass;
            if !glued {
                // A bounding cuboid would attach an unrelated block inside a hollow hull.
                let bond = GlueBox::span(pos, neighbor);
                selection.edges.push([bond.min, bond.max]);
            }
            queue.push_back((neighbor, next.clone()));
        }
    }
    selection.rejected = rejected_order
        .into_iter()
        .filter(|n| !seen.contains(n))
        .take(MAX_REJECTED)
        .collect();
    Ok(selection)
}

fn message(key: &str) -> Text {
    Text::translate(format!("tachyon_aeronautics.smart.{key}"), vec![])
}

fn await_release(s: &mut State, uuid: u128) {
    s.smart_token = s.smart_token.wrapping_add(1).max(1);
    s.glue_release.insert(uuid, s.smart_token);
}

pub(super) fn release(uuid: u128, token: u64) {
    let mut s = lock();
    if s.glue_release.get(&uuid) == Some(&token) {
        s.glue_release.remove(&uuid);
    }
    if let Some(p) = s.smart.get_mut(&uuid)
        && p.view.token == token
    {
        p.view.released = true;
    }
}

pub(super) fn interact(
    host: &mut dyn ServerHost,
    uuid: u128,
    dim: &str,
    pos: Pos,
    sneaking: bool,
) -> Result<Option<Text>, Text> {
    let mut s = lock();
    if !s.loaded {
        return Err(error("save"));
    }
    if s.glue_release.contains_key(&uuid) {
        return Ok(None);
    }
    if let Some(old) = s.smart.get(&uuid) {
        if dim != old.dimension || pos != old.view.seed {
            s.smart.remove(&uuid);
            await_release(&mut s, uuid);
            return Ok(Some(message("cancelled")));
        }
        if sneaking || !old.view.released {
            return Ok(None);
        }
        let old = s.smart.remove(&uuid).expect("preview exists");
        // Use repeats while held. A separate release after this press must
        // arrive before manual Honey Glue can begin another selection.
        await_release(&mut s, uuid);
        if old.view.overflow {
            return Err(message("limit"));
        }
        if old.selection.blocks.len() < 2 {
            return Err(message("single"));
        }
        let fresh = scan(host, &s, dim, pos)?;
        if fresh != old.selection {
            return Err(message("changed"));
        }
        if fresh.edges.is_empty() {
            return Ok(Some(message("already")));
        }
        let mut next = s.clone();
        next.glued_boxes
            .entry(dim.to_owned())
            .or_default()
            .extend(fresh.edges);
        persist(host, &next)?;
        *s = next;
        drop(s);
        if let Some(level) = host.level(dim) {
            crate::glue::effect(host, level, pos);
        }
        return Ok(Some(Text::translate(
            "tachyon_aeronautics.smart.saved",
            vec![Text::literal(fresh.blocks.len().to_string())],
        )));
    }
    s.glue_first_corner.remove(&uuid);
    let selection = scan(host, &s, dim, pos)?;
    let offset = |p: Pos| [0, 1, 2].map(|i| (p[i] - pos[i]) as i8);
    s.smart_token = s.smart_token.wrapping_add(1).max(1);
    let view = SmartView {
        seed: pos,
        token: s.smart_token,
        released: false,
        accepted: selection.blocks.iter().map(|(p, _)| offset(*p)).collect(),
        rejected: selection.rejected.iter().copied().map(offset).collect(),
        mass: selection.mass.ceil() as u32,
        overflow: selection.overflow,
    };
    s.smart.insert(
        uuid,
        Preview {
            dimension: dim.to_owned(),
            view,
            selection,
        },
    );
    Ok(Some(message("preview")))
}
