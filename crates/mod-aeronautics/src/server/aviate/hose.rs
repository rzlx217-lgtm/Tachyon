//! Cooling hoses in one level or one vessel grid. Each TachyonHoseN is an
//! int array [dx, dy, dz, peer_port] relative to the block holding port N.
//! Translating both endpoints together leaves their cargo unchanged.
use crate::server::Pos;
use create_kinetics::rules::contraption::{Transform, rotate_pos};
use mod_api::{Compound, Tag};

const MANIFOLD: u8 = 7;
const INPUT: u8 = 0;
const OUTPUT: u8 = 1;
const MAX_LINKS: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Engine,
    Hook,
    Radiator,
}

pub(crate) fn kind(id: &str) -> Option<Kind> {
    match id {
        "create_aviate:wire_hook" | "create_aviate:hose_hook" => Some(Kind::Hook),
        "create_aviate:radiator" => Some(Kind::Radiator),
        _ if aeronautics_physics::aviate::cylinders(id).is_some() => Some(Kind::Engine),
        _ => None,
    }
}

fn accepts(data: &Compound, kind: Kind, port: u8) -> bool {
    match kind {
        Kind::Engine => {
            port == MANIFOLD
                && matches!(
                    data.get(&"EngineManifold".into()),
                    Some(Tag::Byte(1) | Tag::Int(1))
                )
        }
        Kind::Hook => matches!(port, INPUT | OUTPUT),
        Kind::Radiator => port == OUTPUT,
    }
}

pub(crate) fn key(port: u8) -> Option<&'static str> {
    match port {
        INPUT => Some("TachyonHose0"),
        OUTPUT => Some("TachyonHose1"),
        MANIFOLD => Some("TachyonHose7"),
        _ => None,
    }
}

// The graph has integer block positions only. Bound each segment to 32
// blocks, checking components before squaring untrusted NBT values.
pub(crate) fn valid_offset(delta: Pos) -> bool {
    delta != [0; 3]
        && delta.iter().all(|d| (-32..=32).contains(d))
        && delta.into_iter().map(|d| d * d).sum::<i32>() <= 32 * 32
}

fn decode(raw: &[i32], port: u8) -> Option<(Pos, u8)> {
    let &[x, y, z, peer] = raw else {
        return None;
    };
    let peer = u8::try_from(peer).ok()?;
    key(peer)?;
    if (port == OUTPUT) == (peer == OUTPUT) || !valid_offset([x, y, z]) {
        return None;
    }
    Some(([x, y, z], peer))
}

/// Landing rotates relative vectors. The translation applies equally to both
/// ends, and port numbers describe flow roles independent of orientation.
pub(in crate::server) fn rotate(data: &mut Compound, transform: &Transform) {
    if transform.quarters.rem_euclid(4) == 0 {
        return;
    }
    for port in [INPUT, OUTPUT, MANIFOLD] {
        let Some(name) = key(port) else { continue };
        if let Some(Tag::IntArray(raw)) = data.get_mut(&name.into())
            && let Some((delta, _)) = decode(raw, port)
        {
            raw[..3].copy_from_slice(&rotate_pos(delta, transform.axis, transform.quarters));
        }
    }
}

/// Read one end only. A missing or invalid record is never proof of vacancy.
pub(crate) fn link(data: &Compound, pos: Pos, port: u8) -> Option<(Pos, u8)> {
    let Tag::IntArray(raw) = data.get(&key(port)?.into())? else {
        return None;
    };
    let ([x, y, z], peer) = decode(raw, port)?;
    let target = [
        pos[0].checked_add(x)?,
        pos[1].checked_add(y)?,
        pos[2].checked_add(z)?,
    ];
    Some((target, peer))
}

/// Both endpoints must belong to the same coordinate space.
pub(in crate::server) fn connect(
    (a, pa, ka, ia): (&mut Compound, Pos, Kind, u8),
    (b, pb, kb, ib): (&mut Compound, Pos, Kind, u8),
) -> bool {
    let (Some(ak), Some(bk)) = (key(ia), key(ib)) else {
        return false;
    };
    if !accepts(a, ka, ia)
        || !accepts(b, kb, ib)
        || (ia == OUTPUT) == (ib == OUTPUT)
        || a.contains_key(&ak.into())
        || b.contains_key(&bk.into())
    {
        return false;
    }
    let [x, y, z] = [0, 1, 2].map(|i| pb[i].saturating_sub(pa[i]));
    if !valid_offset([x, y, z]) {
        return false;
    }
    // A newly connected output has not sent anything to its new peer yet.
    let output = if ia == OUTPUT { &mut *a } else { &mut *b };
    output.remove(&"TachyonHoseFlow".into());
    a.insert(ak.into(), Tag::IntArray(vec![x, y, z, i32::from(ib)]));
    b.insert(bk.into(), Tag::IntArray(vec![-x, -y, -z, i32::from(ia)]));
    true
}

/// Validate both records before removing either. This also works after a
/// manifold has been removed, when a new connection would be refused.
pub(in crate::server) fn disconnect(
    (a, pa, ia): (&mut Compound, Pos, u8),
    (b, pb, ib): (&mut Compound, Pos, u8),
) -> bool {
    let (Some(ak), Some(bk)) = (key(ia), key(ib)) else {
        return false;
    };
    if link(a, pa, ia) != Some((pb, ib)) || link(b, pb, ib) != Some((pa, ia)) {
        return false;
    }
    a.remove(&ak.into());
    b.remove(&bk.into());
    true
}

/// AircraftEngineBlockEntity.pipedRadiators walks upstream from the manifold.
/// Supply a reader scoped to the engine's grid, returning None for unloaded
/// positions. Never fall back to the world under a moving vessel.
pub(in crate::server) fn piped(
    engine: Pos,
    data: &Compound,
    mut read: impl FnMut(Pos) -> Option<(Kind, Compound)>,
) -> Option<Pos> {
    if !accepts(data, Kind::Engine, MANIFOLD) {
        return None;
    }
    let mut from = (engine, MANIFOLD);
    let mut next = link(data, engine, MANIFOLD)?;
    for _ in 0..MAX_LINKS {
        let (pos, port) = next;
        let (kind, peer) = read(pos)?;
        if !accepts(&peer, kind, port) || link(&peer, pos, port) != Some(from) {
            return None;
        }
        match kind {
            Kind::Radiator => return Some(pos),
            Kind::Hook => {
                // The incoming link always lands on the hook's output.
                from = (pos, INPUT);
                next = link(&peer, pos, INPUT)?;
            }
            Kind::Engine => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::{Engine, Hook, Radiator};

    fn engine() -> Compound {
        Compound::from([("EngineManifold".into(), Tag::Byte(1))])
    }

    #[test]
    fn landing_rotates_reciprocal_offsets_without_translating_them() {
        let mut e = engine();
        let mut h = Compound::new();
        let mut r = Compound::new();
        assert!(connect(
            (&mut e, [0; 3], Engine, 7),
            (&mut h, [2, 1, 0], Hook, 1),
        ));
        assert!(connect(
            (&mut h, [2, 1, 0], Hook, 0),
            (&mut r, [2, 1, 3], Radiator, 1),
        ));
        let malformed = Tag::IntArray(vec![i32::MIN, 0, 0, 1]);
        r.insert("TachyonHose0".into(), malformed.clone());
        let landing = Transform {
            offset: [10, 20, 30],
            axis: create_kinetics::Axis::Y,
            quarters: 1,
        };
        for data in [&mut e, &mut h, &mut r] {
            rotate(data, &landing);
        }
        assert_eq!(r.get(&"TachyonHose0".into()), Some(&malformed));
        assert_eq!(
            piped([10, 20, 30], &e, |p| match p {
                [10, 21, 28] => Some((Hook, h.clone())),
                [13, 21, 28] => Some((Radiator, r.clone())),
                _ => None,
            }),
            Some([13, 21, 28])
        );
    }

    #[test]
    fn translated_chain_keeps_both_hook_ports_independent() {
        let mut e = engine();
        let mut h = Compound::new();
        let mut r = Compound::new();
        assert!(connect(
            (&mut e, [9, 4, -8], Engine, 7),
            (&mut h, [6, 5, -8], Hook, 1),
        ));
        assert!(connect(
            (&mut r, [6, 5, 8], Radiator, 1),
            (&mut h, [6, 5, -8], Hook, 0),
        ));
        let hook = [-3, 1, 0];
        let rad = [-3, 1, 16];
        assert_eq!(
            piped([0; 3], &e, |p| match p {
                p if p == hook => Some((Hook, h.clone())),
                p if p == rad => Some((Radiator, r.clone())),
                _ => None,
            }),
            Some(rad)
        );
        assert!(disconnect((&mut h, hook, 0), (&mut r, rad, 1)));
        assert!(r.is_empty());
        assert_eq!(link(&h, hook, 1), Some(([0; 3], 7)));
        assert_eq!(piped([0; 3], &e, |_| Some((Hook, h.clone()))), None);
    }

    #[test]
    fn requires_manifold_opposite_directions_and_distinct_in_range_hosts() {
        let mut e = Compound::new();
        let mut peer = Compound::new();
        let pos = [1, 0, 0];
        assert!(!connect(
            (&mut e, [0; 3], Engine, 7),
            (&mut peer, pos, Radiator, 1)
        ));
        e = engine();
        for (p, k, port) in [
            (pos, Hook, 0),
            (pos, Radiator, 0),
            ([0; 3], Hook, 1),
            ([32, 1, 0], Radiator, 1),
            ([i32::MIN, 0, 0], Hook, 1),
        ] {
            assert!(!connect(
                (&mut e, [0; 3], Engine, 7),
                (&mut peer, p, k, port)
            ));
        }
        assert_eq!(e, engine());
        assert!(peer.is_empty());
        let rad = [32, 0, 0];
        assert!(connect(
            (&mut e, [0; 3], Engine, 7),
            (&mut peer, rad, Radiator, 1)
        ));
        assert_eq!(
            piped([0; 3], &e, |_| Some((Radiator, peer.clone()))),
            Some(rad)
        );
        e.remove(&"EngineManifold".into());
        assert_eq!(piped([0; 3], &e, |_| Some((Radiator, peer.clone()))), None);
        assert!(disconnect((&mut e, [0; 3], 7), (&mut peer, rad, 1)));
    }

    #[test]
    fn malformed_or_occupied_slots_cannot_be_replaced() {
        let mut e = engine();
        for tag in [
            Tag::Int(1),
            Tag::IntArray(vec![1, 0, 0]),
            Tag::IntArray(vec![1, 0, 0, 263]),
            Tag::IntArray(vec![i32::MIN, 0, 0, 7]),
            Tag::IntArray(vec![1, 0, 0, 7]),
        ] {
            let mut r = Compound::from([("TachyonHose1".into(), tag)]);
            let before = r.clone();
            let p = [i32::MAX, 0, 0];
            assert_eq!(link(&r, p, 1), None);
            assert!(!connect(
                (&mut e, [i32::MAX - 1, 0, 0], Engine, 7),
                (&mut r, p, Radiator, 1)
            ));
            assert_eq!(r, before);
            assert_eq!(e, engine());
        }
    }

    #[test]
    fn stale_backlink_prevents_traversal_and_partial_disconnect() {
        let mut e = engine();
        let mut r = Compound::new();
        let p = [0, 1, 0];
        assert!(connect(
            (&mut e, [0; 3], Engine, 7),
            (&mut r, p, Radiator, 1)
        ));
        r.insert("TachyonHose1".into(), Tag::IntArray(vec![0, -1, 0, 0]));
        let before = (e.clone(), r.clone());
        assert_eq!(piped([0; 3], &e, |_| Some((Radiator, r.clone()))), None);
        assert!(!disconnect((&mut e, [0; 3], 7), (&mut r, p, 1)));
        assert_eq!((e, r), before);
    }

    #[test]
    fn sixteenth_link_can_reach_a_radiator_but_never_reads_a_seventeenth() {
        let mut e = engine();
        e.insert("TachyonHose7".into(), Tag::IntArray(vec![1, 0, 0, 1]));
        for end in [16, 17] {
            let result = piped([0; 3], &e, |[x, _, _]| {
                assert!(x <= 16);
                let back = if x == 1 { 7 } else { 0 };
                let mut peer =
                    Compound::from([("TachyonHose1".into(), Tag::IntArray(vec![-1, 0, 0, back]))]);
                if x == end {
                    return Some((Radiator, peer));
                }
                peer.insert("TachyonHose0".into(), Tag::IntArray(vec![1, 0, 0, 1]));
                Some((Hook, peer))
            });
            assert_eq!(result, (end == 16).then_some([16, 0, 0]));
        }
    }
}
