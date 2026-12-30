//! One-shot hot-air leaks. An opening vents only the gas above its fill line.
//! Solids inside the pocket occupy volume but do not supply an airtight skin.
use crate::{
    BlockCell, Facing, Pos, Quat, Vec3, VesselDrive,
    math::{quat_rotate, v_add, v_cross, v_scale, v_sub},
};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sample {
    Air,
    Skin,
    Heater(f64),
    /// A stationary emitter supplies a target volume rather than a fraction.
    Volume(f64),
    Solid,
}

pub fn airtight(block: &str) -> bool {
    crate::is_envelope(block) || (block.starts_with("minecraft:") && block.ends_with("_wool"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gust {
    pub origin: Pos,
    pub outward: Facing,
    ticks: f64,
}

impl Gust {
    pub fn center(&self) -> Vec3 {
        self.origin.map(|x| f64::from(x) + 0.5)
    }

    pub fn first_tick(&self) -> bool {
        self.ticks > 0. && self.ticks <= 1.
    }
}

const FACES: [Facing; 6] = [
    Facing::Up,
    Facing::Down,
    Facing::North,
    Facing::South,
    Facing::West,
    Facing::East,
];

fn offset(pos: Pos, facing: Facing, d: i32) -> Pos {
    let step = facing.unit();
    [0, 1, 2].map(|i| pos[i].saturating_add(step[i] as i32 * d))
}

/// Reconstruct the pocket just before removal without loading any chunks.
/// Each adjacent gas cell can vent only through the opposite, open face.
/// Returns the source and vents for callers which track gas across a rebuild.
pub fn breach(open: Pos, mut read: impl FnMut(Pos) -> Option<Sample>) -> Option<(Pos, Vec<Gust>)> {
    use Sample::*;
    if read(open)? != Air {
        return None;
    }
    let mut cache = HashMap::from([(open, Some(Skin))]);
    let mut get = |p: Pos| *cache.entry(p).or_insert_with(|| read(p));
    let mut examined = HashSet::new();
    for face in FACES {
        let inside = offset(open, face, -1);
        if examined.contains(&inside) || get(inside)? != Air || get(offset(open, face, 1))? == Skin
        {
            continue;
        }
        let mut cells = HashSet::from([inside]);
        let mut pending = VecDeque::from([inside]);
        let mut source = None;
        let mut min = inside[1];
        let mut max = inside[1];
        let mut sealed = true;
        // Exterior columns have no ceiling. Reject them before flooding out
        // into the world. The limits are those of the vessel pocket detector.
        let mut ceilings = HashMap::new();
        while let Some(p) = pending.pop_front() {
            if cells.len() > crate::buoyancy::MAX_CAVITY_CELLS {
                sealed = false;
                break;
            }
            let roof = *ceilings.entry((p[0], p[2])).or_insert_with(|| {
                (1..=crate::buoyancy::VERTICAL_REACH)
                    .find_map(|dy| {
                        let q = offset(p, Facing::Up, dy);
                        match get(q) {
                            Some(Air) => None,
                            Some(Skin) => Some(Some(q[1])),
                            _ => Some(None),
                        }
                    })
                    .flatten()
            });
            if roof.is_none_or(|y| y <= p[1]) {
                sealed = false;
                break;
            }
            min = min.min(p[1]);
            max = max.max(p[1]);
            for d in FACES {
                let q = offset(p, d, 1);
                match get(q)? {
                    Heater(fill) if d == Facing::Down && fill > 0. => {
                        source.get_or_insert((q, Heater(fill)));
                    }
                    Volume(volume) if d == Facing::Down && volume > 0. => {
                        let (_, value) = source.get_or_insert((q, Volume(0.)));
                        if let Volume(total) = value {
                            *total += volume;
                        }
                    }
                    Air if d == Facing::Down => {
                        // The bottom of a balloon can be open. Descend only
                        // inside an enclosed column or onto another heater.
                        if get(offset(q, Facing::Down, 1))? == Air
                            && !FACES
                                .iter()
                                .any(|&f| f.unit()[1] == 0. && get(offset(q, f, 1)) == Some(Skin))
                        {
                            continue;
                        }
                        if cells.insert(q) {
                            pending.push_back(q);
                        }
                    }
                    Air if cells.insert(q) => pending.push_back(q),
                    _ => {}
                }
            }
        }
        examined.extend(cells.iter().copied());
        let Some((heater, supply)) = source.filter(|_| sealed) else {
            continue;
        };
        let fill = match supply {
            Volume(volume) => volume / cells.len() as f64,
            Heater(fill) => fill,
            _ => continue,
        };
        let height = f64::from(max - min + 1);
        let depth = (f64::from(open[1] - min) + 0.5) / height;
        if depth <= 1. - fill.clamp(0., 1.) {
            continue;
        }
        let mut amount = cells.len() as f64 * fill.clamp(0., 1.);
        let mut jets = Vec::new();
        for direction in FACES {
            let origin = offset(open, direction, 1);
            if cells.contains(&offset(open, direction, -1))
                && !cells.contains(&origin)
                && get(origin)? == Air
                && amount >= 1.
            {
                jets.push(Gust {
                    origin,
                    outward: direction,
                    ticks: 0.,
                });
                amount -= 1.;
            }
        }
        if !jets.is_empty() {
            return Some((heater, jets));
        }
    }
    None
}

pub(crate) fn skin(blocks: &[BlockCell]) -> Vec<Pos> {
    blocks
        .iter()
        .filter(|c| airtight(&c.id))
        .map(|c| c.local)
        .collect()
}

/// Only loss of airtight cells can emit a gust. Recolouring, loading, moving
/// a whole body, and refreshing unrelated machine state preserve the pocket.
pub(crate) fn refresh(body: &mut crate::RigidContraption) {
    let skin = skin(&body.blocks);
    let old = std::mem::replace(&mut body.envelope_skin, skin);
    if old.is_empty() || body.balloons.is_empty() || old == body.envelope_skin {
        return;
    }
    let blocks: HashMap<_, _> = body
        .blocks
        .iter()
        .map(|b| (b.local, b.id.as_str()))
        .collect();
    for hole in old.into_iter().filter(|p| !blocks.contains_key(p)) {
        let Some((source, jets)) = breach(hole, |p| {
            Some(match blocks.get(&p) {
                None => Sample::Air,
                Some(id) if airtight(id) => Sample::Skin,
                Some(_) => body
                    .balloons
                    .iter()
                    .find(|b| b.fed_by(p))
                    .map_or(Sample::Solid, |b| Sample::Heater(b.gas_fill)),
            })
        }) else {
            continue;
        };
        if let Some(pocket) = body
            .balloons
            .iter_mut()
            .find(|b| b.fed_by(source) && b.volume != 0)
        {
            let cost = jets.len() as f64 / f64::from(pocket.volume);
            if pocket.gas_fill >= cost {
                pocket.gas_fill -= cost;
                body.gusts.extend(jets);
            }
        }
    }
}

pub(crate) fn apply(
    jets: &mut Vec<Gust>,
    center: Vec3,
    orientation: Quat,
    dt: f64,
    drive: &mut VesselDrive,
) {
    // Server ticks 1 through 6 apply impulse before tickCount > 5 discards
    // the entity. Scale fractional physics steps to avoid double impulses.
    jets.retain_mut(|jet| {
        let step = (dt * 20.).min(6. - jet.ticks);
        let impulse = v_scale(jet.outward.unit(), -3. * step);
        drive.impulse_linear = v_add(drive.impulse_linear, quat_rotate(orientation, impulse));
        drive.impulse_angular = v_add(
            drive.impulse_angular,
            v_cross(v_sub(jet.center(), center), impulse),
        );
        jet.ticks += step;
        jet.ticks < 6.
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{quat_from_euler, v_len};

    fn vessel() -> crate::RigidContraption {
        let mut cells = vec![BlockCell::new(
            [0; 3],
            "aeronautics:adjustable_burner",
            Facing::Up,
        )];
        cells[0].heat = 15;
        for y in 1..=2 {
            for p in [[1, y, 0], [-1, y, 0], [0, y, 1], [0, y, -1]] {
                cells.push(BlockCell::new(p, "aeronautics:white_envelope", Facing::Up));
            }
        }
        cells.push(BlockCell::new(
            [0, 3, 0],
            "aeronautics:white_envelope",
            Facing::Up,
        ));
        crate::RigidContraption::from_blocks(1, [0.; 3], cells)
    }

    #[test]
    fn vent_respects_fill_height_cost_and_rebuilds() {
        let mut v = vessel();
        v.balloons[0].gas_fill = 0.75;
        v.blocks[1].id = "aeronautics:orange_envelope".into();
        v.refresh_structure();
        assert!(v.gusts.is_empty());
        let mut low = v.clone();
        low.blocks.retain(|c| c.local != [1, 1, 0]);
        low.refresh_structure();
        assert!(low.gusts.is_empty());
        v.blocks.retain(|c| c.local != [1, 2, 0]);
        v.refresh_structure();
        assert_eq!(v.gusts.len(), 1);
        assert_eq!(v.gusts[0].center(), [2.5, 2.5, 0.5]);
        assert_eq!(v.gusts[0].outward, Facing::East);
        assert_eq!(v.balloons[0].gas_fill, 0.25);
        v.refresh_structure();
        assert_eq!(v.gusts.len(), 1);
    }

    #[test]
    fn steam_is_measured_in_cubic_metres_before_a_puncture() {
        let cells = vessel().blocks;
        let open = [1, 2, 0];
        let scan = |volume| {
            breach(open, |p| {
                Some(if p == [0; 3] {
                    Sample::Volume(volume)
                } else if p != open && cells.iter().any(|c| c.local == p) {
                    Sample::Skin
                } else {
                    Sample::Air
                })
            })
        };
        // The cavity is two cells high. A jet consumes one full cell of gas.
        assert!(scan(0.).is_none());
        assert!(scan(0.9).is_none());
        assert!(scan(1.).is_some());
        assert!(scan(5000.).is_some());
    }

    #[test]
    fn missing_chunk_cannot_complete_a_pocket_or_supply_a_jet() {
        let open = [1, 2, 0];
        let mut cells = vessel().blocks;
        cells.retain(|cell| cell.local != open);
        let scan = |missing| {
            breach(open, |p| {
                if p == missing {
                    return None;
                }
                Some(if p == [0; 3] {
                    Sample::Heater(1.)
                } else if cells.iter().any(|c| c.local == p) {
                    Sample::Skin
                } else {
                    Sample::Air
                })
            })
        };
        assert!(scan([100; 3]).is_some());
        for missing in [[0, 2, 1], [0, 3, 0], [2, 2, 0], open] {
            assert!(scan(missing).is_none(), "{missing:?}");
        }
    }

    #[test]
    fn off_center_jet_rotates_with_hull_and_ends_at_six_ticks() {
        let mut v = vessel();
        v.blocks.pop();
        v.refresh_structure();
        assert_eq!(v.gusts.len(), 1);
        let q = quat_from_euler(0., 0., std::f64::consts::FRAC_PI_2);
        let mut drive = VesselDrive::default();
        for tick in 1..=12 {
            apply(&mut v.gusts, [1.5, 0.5, 0.5], q, 0.025, &mut drive);
            assert_eq!(v.gusts.first().is_some_and(Gust::first_tick), tick <= 2);
        }
        assert!(v.gusts.is_empty());
        assert!(v_len(v_sub(drive.impulse_linear, [18., 0., 0.])) < 1e-8);
        assert_eq!(drive.impulse_angular, [0., 0., 18.]);
    }
}
