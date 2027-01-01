//! Sample Aviate's environment in level coordinates. A vessel's radiator
//! connections live entirely in its own grid, even while passing a hangar.
use super::*;
use aeronautics_physics::math::{quat_rotate, v_cross};
use std::collections::VecDeque;

const RADIATOR: &str = "create_aviate:radiator";
const WING: &str = "create_aviate:wing_radiator";

fn translate(p: Pos, d: Pos, steps: i32) -> Pos {
    [0, 1, 2].map(|i| p[i].saturating_add(d[i] * steps))
}

fn connected(
    origin: Pos,
    face: Dir,
    blocks: i32,
    piped: Option<Pos>,
    mut radiator: impl FnMut(Pos) -> bool,
) -> u8 {
    // Direction.values() order matters when the queue reaches the visit limit.
    let neighbors = |pos| {
        [
            Dir::Down,
            Dir::Up,
            Dir::North,
            Dir::South,
            Dir::West,
            Dir::East,
        ]
        .map(|d| translate(pos, d.normal(), 1))
    };
    let mut seen = HashSet::new();
    let mut queue = VecDeque::new();
    queue.extend(piped);
    for i in 0..blocks.clamp(1, 3) {
        let cell = translate(origin, face.opposite().normal(), i);
        seen.insert(cell);
        queue.extend(neighbors(cell));
    }
    let limit = seen.len() + 24;
    let mut count = 0;
    while seen.len() < limit {
        let Some(p) = queue.pop_front() else { break };
        if seen.insert(p) && radiator(p) {
            count += 1;
            queue.extend(neighbors(p));
        }
    }
    count
}

fn ambient(base: f32, y: f64) -> f32 {
    20. + (base - 0.8) * 25. - (y - 64.).max(0.) as f32 * 0.1
}

fn sample(
    host: &dyn ServerHost,
    level: Option<LevelRef>,
    pos: Vec3,
    local: Pos,
    data: &Compound,
    count: impl FnOnce(i32) -> u8,
) -> cooling::Inputs {
    let liquid = number(data, "EngineManifold") == Some(1);
    // Stagger the 40-tick scan across machines. Missing samples are filled
    // immediately, including after removing and reinstalling a manifold.
    let phase = local.into_iter().fold(0_i64, |n, x| n * 31 + i64::from(x));
    let refresh = level
        .and_then(|l| l.game_time(host))
        .is_none_or(|t| t.wrapping_add(phase).rem_euclid(40) == 0);
    let cached = match data.get(&"TachyonAmbient".into()) {
        Some(Tag::Float(bits)) if !refresh && f32::from_bits(*bits).is_finite() => {
            Some(f32::from_bits(*bits))
        }
        _ => None,
    };
    let ambient = cached.unwrap_or_else(|| {
        let p = pos.map(|v| v.floor() as i32);
        let base = level
            .and_then(|l| {
                if !l.is_loaded(host, p) {
                    return None;
                }
                let biome = l.biome_at(host, p)?;
                l.biome_properties(host, &biome).map(|b| b.temperature)
            })
            .filter(|v| v.is_finite())
            .unwrap_or(0.8);
        ambient(base, pos[1])
    });
    let radiators = if !liquid {
        0
    } else {
        number(data, "EngineRadiators")
            .filter(|_| !refresh && cached.is_some())
            .and_then(|n| u8::try_from(n).ok())
            .unwrap_or_else(|| count(number(data, "EngineBlocks").unwrap_or(1)))
    };
    cooling::Inputs {
        ambient,
        radiators,
        ..Default::default()
    }
}

pub(super) fn ground(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    face: Dir,
    data: &Compound,
) -> cooling::Inputs {
    sample(
        host,
        Some(level),
        pos.map(|i| f64::from(i) + 0.5),
        pos,
        data,
        |blocks| {
            let block = |p| {
                level
                    .is_loaded(host, p)
                    .then(|| level.block_state(host, p))
                    .flatten()
            };
            let radiator = host.block_key(RADIATOR);
            let piped = hose::piped(pos, data, |p| {
                let state = host.block_state_string(block(p)?)?;
                let kind = hose::kind(state.split('[').next()?)?;
                Some((kind, host.block_entity(level, p)?.data(host)?))
            });
            let mut n = connected(pos, face, blocks, piped, |p| {
                block(p)
                    .map(|s| s.block())
                    .is_some_and(|b| Some(b) == radiator)
            });
            let wing = host.block_key(WING);
            let reinforced = [
                "reinforced_wing",
                "symmetric_wing",
                "copycat_reinforced_wing",
                "copycat_symmetric_wing",
            ]
            .map(|id| host.block_key(&format!("create_aviate:{id}")));
            if wing.is_none() && reinforced.iter().all(Option::is_none) {
                return n;
            }
            for dz in -12..=12 {
                for dy in -4..=4 {
                    for dx in -12..=12 {
                        let p = translate(pos, [dx, dy, dz], 1);
                        let Some(b) = block(p).map(|s| s.block()) else {
                            continue;
                        };
                        if Some(b) == wing
                            || (reinforced.contains(&Some(b))
                                && host
                                    .block_entity(level, p)
                                    .and_then(|e| e.data(host))
                                    .and_then(|d| number(&d, "WingRadiatorEdge"))
                                    .is_some_and(|edge| edge >= 0))
                        {
                            n = n.saturating_add(1);
                        }
                    }
                }
            }
            n
        },
    )
}

/// Built lazily once per vessel tick, shared by all manifolds due for a scan.
#[derive(Default)]
pub(in crate::server) struct CoolingGrid {
    radiators: HashSet<Pos>,
    wings: Vec<Pos>,
}
impl CoolingGrid {
    fn capture(body: &RigidContraption) -> Self {
        let mut grid = Self::default();
        for b in &body.blocks {
            if b.id == RADIATOR {
                grid.radiators.insert(b.local);
            } else if b.id == WING || b.machine.as_deref().is_some_and(|m| m.wing_radiator) {
                grid.wings.push(b.local);
            }
        }
        grid
    }
}

pub(super) fn vessel(
    host: &dyn ServerHost,
    level: Option<LevelRef>,
    grid: &mut Option<CoolingGrid>,
    hoses: &HashMap<Pos, (hose::Kind, CargoBlock)>,
    body: &RigidContraption,
    cell: &BlockCell,
    data: &Compound,
) -> cooling::Inputs {
    let local = cell.local.map(|i| f64::from(i) + 0.5);
    let mut input = sample(
        host,
        level,
        body.local_to_world(local),
        cell.local,
        data,
        |blocks| {
            let grid = grid.get_or_insert_with(|| CoolingGrid::capture(body));
            let wings = grid
                .wings
                .iter()
                .filter(|p| {
                    [12, 4, 12]
                        .into_iter()
                        .enumerate()
                        .all(|(i, r)| p[i].abs_diff(cell.local[i]) <= r)
                })
                .count()
                .min(255) as u8;
            let face = Dir::from_name(cell.facing.as_str()).unwrap_or(Dir::North);
            let piped = hose::piped(cell.local, data, |p| {
                let (kind, cargo) = hoses.get(&p)?;
                Some((*kind, cargo.data().ok()??))
            });
            wings.saturating_add(connected(cell.local, face, blocks, piped, |p| {
                grid.radiators.contains(&p)
            }))
        },
    );
    let arm = v_sub(local, body.mass.center_of_mass);
    let spin = quat_rotate(body.orientation, v_cross(body.angular_velocity, arm));
    input.speed = v_len(v_add(body.velocity, spin));
    input
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connected_counts_each_loaded_radiator_once_and_stops_at_air() {
        let grid = [[0, 0, 1], [1, 0, 1], [1, 0, 0], [3, 0, 0], [-1, 1, 0]];
        assert_eq!(
            connected([0; 3], Dir::East, 1, None, |p| grid.contains(&p)),
            3
        );
        assert_eq!(
            connected([0; 3], Dir::East, 2, None, |p| grid.contains(&p)),
            4
        );
    }
    #[test]
    fn twenty_four_distinct_probes_exclude_the_engine_itself() {
        let mut visited = HashSet::new();
        assert_eq!(
            connected([0; 3], Dir::South, 2, None, |p| {
                assert!(visited.insert(p));
                true
            }),
            24
        );
        assert!(!visited.contains(&[0; 3]));
        assert!(!visited.contains(&[0, 0, -1]));
    }
    #[test]
    fn biome_temperature_drops_only_above_sea_level() {
        assert_eq!(ambient(0.8, -32.), 20.);
        assert_eq!(ambient(0., 164.), -10.);
    }
}
