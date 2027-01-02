//! Client view of reciprocal Aviate hose links. The server only sends relative
//! offsets and activity flags. Tank contents never enter this cache.
use crate::{server::aviate::hose, solid::RenderVessel};
use aeronautics_physics::{Facing, Pos};
use mod_api::{ClientHost, Compound, Tag};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, PoisonError},
};

pub(crate) struct Endpoint {
    pub pos: Pos,
    pub facing: Facing,
    pub id: String,
    pub port: u8,
}

pub(crate) struct Span {
    /// The fluid code of a link that is delivering right now.
    pub flowing: Option<u8>,
    pub ends: [Endpoint; 2],
    pub vessel: Option<usize>,
}

type Link = (Pos, u8);
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Ports {
    flowing: Option<u8>,
    input: Option<(u8, Link)>,
    output: Option<Link>,
}

fn ports(pos: Pos, data: &Compound) -> Ports {
    let engine = matches!(
        data.get(&"EngineManifold".into()),
        Some(Tag::Byte(1) | Tag::Int(1))
    );
    let input = if engine { 7 } else { 0 };
    Ports {
        flowing: (!engine
            && hose::link(data, pos, 1).is_some()
            && crate::server::aviate::hose_flow::flowing(data))
        .then(|| crate::server::aviate::hose_flow::colour(data)),
        input: hose::link(data, pos, input).map(|link| (input, link)),
        output: if engine {
            None
        } else {
            hose::link(data, pos, 1)
        },
    }
}

pub(crate) fn tag(pos: Pos, data: &Compound) -> Compound {
    let mut visual = Compound::new();
    let p = ports(pos, data);
    if let Some(code) = p.flowing {
        visual.insert("TachyonHoseFlow".into(), Tag::Byte(1));
        if code != 0 {
            visual.insert("TachyonHoseFluid".into(), Tag::Byte(code as i8));
        }
    }
    for n in [p.input.map(|(port, _)| port), p.output.map(|_| 1)]
        .into_iter()
        .flatten()
    {
        if n == 7 {
            visual.insert("EngineManifold".into(), Tag::Byte(1));
        }
        if let Some(k) = hose::key(n) {
            visual.insert(k.into(), data[&k.into()].clone());
        }
    }
    visual
}

#[derive(Default)]
struct Ground(HashMap<Pos, Ports>);
impl Ground {
    fn update(&mut self, pos: Pos, data: &Compound) {
        let p = ports(pos, data);
        if p == Ports::default() {
            self.0.remove(&pos);
        } else {
            self.0.insert(pos, p);
        }
    }
    fn unload(&mut self, chunk: [i32; 2]) {
        self.0.retain(|pos, _| [pos[0] >> 4, pos[2] >> 4] != chunk);
    }
    fn links(&self) -> impl Iterator<Item = (Pos, Pos, u8, Option<u8>)> + '_ {
        self.0.iter().filter_map(|(&a, p)| {
            let (b, port) = p.output?;
            (self.0.get(&b)?.input == Some((port, (a, 1)))).then_some((a, b, port, p.flowing))
        })
    }
}

static GROUND: LazyLock<Mutex<HashMap<String, Ground>>> = LazyLock::new(Default::default);
pub(crate) fn clear() {
    GROUND
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}
pub(crate) fn unload(dimension: &str, chunk: [i32; 2]) {
    if let Some(ground) = GROUND
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_mut(dimension)
    {
        ground.unload(chunk);
    }
}
pub(crate) fn remove(dimension: &str, pos: Pos) {
    if let Some(ground) = GROUND
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_mut(dimension)
    {
        ground.0.remove(&pos);
    }
}

pub(crate) fn receive(host: &dyn ClientHost, event: &mod_api::BlockEntityDataReceivedEvent<'_>) {
    let Some(pos) = event.entity.position(host) else {
        return;
    };
    let mut cache = GROUND.lock().unwrap_or_else(PoisonError::into_inner);
    let dimension = host.dimension();
    if let Some(ground) = cache.get_mut(dimension) {
        ground.update(pos, event.tag);
    } else if ports(pos, event.tag) != Ports::default() {
        cache
            .entry(dimension.to_owned())
            .or_default()
            .update(pos, event.tag);
    }
}

pub(crate) fn endpoint(pos: Pos, id: String, facing: Facing, port: u8) -> Option<Endpoint> {
    use hose::Kind;
    match (hose::kind(&id)?, port) {
        (Kind::Engine, 7) | (Kind::Hook, 0 | 1) | (Kind::Radiator, 1) => Some(Endpoint {
            pos,
            id,
            facing,
            port,
        }),
        _ => None,
    }
}

pub(crate) fn spans(host: &dyn ClientHost, vessels: &[RenderVessel]) -> Vec<Span> {
    let mut out = Vec::new();
    let ground = GROUND
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(host.dimension())
        .map(|g| g.links().collect::<Vec<_>>())
        .unwrap_or_default();
    if !ground.is_empty()
        && let Some(level) = host.level(host.dimension())
    {
        let end = |pos, port| {
            if !level.is_loaded(host, pos) {
                return None;
            }
            let id = level.block(host, pos)?.id(host);
            let facing = level
                .block_property(host, pos, "facing")
                .as_deref()
                .and_then(Facing::from_name)
                .unwrap_or(Facing::North);
            endpoint(pos, id, facing, port)
        };
        for (a, b, port, flowing) in ground {
            if let (Some(a), Some(b)) = (end(a, 1), end(b, port)) {
                out.push(Span {
                    ends: [a, b],
                    vessel: None,
                    flowing,
                });
            }
        }
    }
    for (i, v) in vessels.iter().enumerate() {
        for (from, to, flowing) in crate::solid::hose_spans(v) {
            let (Some(a), Some(b)) = (
                v.blocks.get(usize::from(from)),
                v.blocks.get(usize::from(to)),
            ) else {
                continue;
            };
            let port = if hose::kind(&b.block_id) == Some(hose::Kind::Engine) {
                7
            } else {
                0
            };
            if let (Some(a), Some(b)) = (
                endpoint(a.local, a.block_id.clone(), a.facing, 1),
                endpoint(b.local, b.block_id.clone(), b.facing, port),
            ) {
                out.push(Span {
                    ends: [a, b],
                    vessel: Some(i),
                    flowing,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ground_hoses_wait_for_both_chunks_and_disappear_on_cut_or_unload() {
        let mut grid = Ground::default();
        let a = [-1, 64, 0];
        let b = [1, 64, 0];
        let c = [3, 64, 0];
        let rad = Compound::from([("TachyonHose1".into(), Tag::IntArray(vec![2, 0, 0, 0]))]);
        let hook = Compound::from([
            ("TachyonHose0".into(), Tag::IntArray(vec![-2, 0, 0, 1])),
            ("TachyonHose1".into(), Tag::IntArray(vec![2, 0, 0, 7])),
        ]);
        let engine = Compound::from([
            ("EngineManifold".into(), Tag::Byte(1)),
            ("TachyonHose7".into(), Tag::IntArray(vec![-2, 0, 0, 1])),
            ("EngineFuel".into(), Tag::Compound(Compound::new())),
            ("EngineOilPressure".into(), Tag::Float(35_f32.to_bits())),
        ]);
        let visible = tag(c, &engine);
        assert_eq!(visible.len(), 2);
        grid.update(b, &tag(b, &hook));
        assert_eq!(grid.links().count(), 0);
        grid.update(c, &visible);
        grid.update(a, &tag(a, &rad));
        assert_eq!(grid.links().count(), 2);
        grid.unload([-1, 0]);
        assert_eq!(grid.links().collect::<Vec<_>>(), [(b, c, 7, None)]);
        grid.update(a, &tag(a, &rad));
        grid.update(b, &Compound::new());
        assert_eq!(grid.links().count(), 0);
    }
    #[test]
    fn invalid_offsets_and_inactive_manifolds_are_not_sent() {
        let mut data = Compound::from([
            ("TachyonHose7".into(), Tag::IntArray(vec![1, 0, 0, 1])),
            ("TachyonHose1".into(), Tag::IntArray(vec![40, 0, 0, 7])),
        ]);
        assert!(tag([0; 3], &data).is_empty());
        data.insert("EngineManifold".into(), Tag::Byte(1));
        assert!(tag([i32::MAX, 0, 0], &data).is_empty());
    }
}
