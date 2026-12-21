//! Hot-air balloon layer-graph detection, gas types, atmospheric buoyancy, and levitite lift.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::catalog::{self, BlockRole};
use crate::mass::BlockCell;
use crate::math::{Pos, Quat, Vec3, air_density, quat_rotate_inv, v_add, v_cross, v_scale};

const MAX_CAVITY_CELLS: usize = 512;
const HORIZONTAL_RADIUS: i32 = 6;
const VERTICAL_REACH: i32 = 12;

/// Lifting medium contained inside an enclosed/domed envelope pocket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LiftingGasType {
    #[default]
    HotAir,
    Steam,
    LevititeVapor,
}

impl LiftingGasType {
    /// Relative buoyant efficiency factor per unit temperature/fill.
    pub fn lift_multiplier(self) -> f64 {
        match self {
            Self::HotAir => 1.0,
            Self::Steam => 1.25,
            Self::LevititeVapor => 1.5,
        }
    }
}

fn default_gas_fill() -> f64 {
    0.8
}

/// An enclosed/domed hot-air or steam envelope pocket tracked per Y-layer (`BalloonLayerGraph`).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BalloonPocket {
    pub volume: u32,
    pub center_local: Vec3,
    pub burner_pos: Pos,
    pub burner_heat: u8,
    #[serde(default)]
    pub gas_type: LiftingGasType,
    #[serde(default = "default_gas_fill")]
    pub gas_fill: f64,
    #[serde(default)]
    pub layer_volumes: Vec<(i32, u32)>,
}

/// Net buoyant force (world space) and torque (local body space around CoM).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BuoyancySummary {
    pub hot_air_lift_n: f64,
    pub levitite_lift_n: f64,
    pub force_world: Vec3,
    pub torque_local: Vec3,
}

/// Scans the contraption's block grid for domed envelope pockets above burners, building a per-Y `BalloonLayerGraph`.
pub fn detect_balloons(blocks: &[BlockCell]) -> Vec<BalloonPocket> {
    if blocks.is_empty() {
        return Vec::new();
    }
    let by_pos: HashMap<Pos, &BlockCell> = blocks.iter().map(|b| (b.local, b)).collect();
    let max_y = blocks.iter().map(|b| b.local[1]).max().unwrap_or(0);

    let has_envelope_overhead = |p: Pos| -> bool {
        for y in (p[1] + 1)..=max_y {
            if let Some(cell) = by_pos.get(&[p[0], y, p[2]]) {
                return catalog::classify(&cell.id).role == BlockRole::Envelope;
            }
        }
        false
    };

    let mut pockets = Vec::new();
    let mut global_claimed: HashSet<Pos> = HashSet::new();

    for cell in blocks {
        let heat_role = catalog::classify(&cell.id).role;
        if !matches!(heat_role, BlockRole::Burner | BlockRole::SteamVent) {
            continue;
        }
        let bpos = cell.local;
        let seed = [bpos[0], bpos[1] + 1, bpos[2]];
        if by_pos.contains_key(&seed)
            || !has_envelope_overhead(seed)
            || global_claimed.contains(&seed)
        {
            continue;
        }

        let mut visited: HashSet<Pos> = HashSet::new();
        let mut queue: VecDeque<Pos> = VecDeque::new();
        let mut by_layer: BTreeMap<i32, u32> = BTreeMap::new();
        visited.insert(seed);
        queue.push_back(seed);
        let mut sum = [0.0_f64; 3];

        while let Some(pos) = queue.pop_front() {
            global_claimed.insert(pos);
            *by_layer.entry(pos[1]).or_insert(0) += 1;
            sum[0] += f64::from(pos[0]) + 0.5;
            sum[1] += f64::from(pos[1]) + 0.5;
            sum[2] += f64::from(pos[2]) + 0.5;
            if visited.len() >= MAX_CAVITY_CELLS {
                break;
            }
            for delta in [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ] {
                let np = [pos[0] + delta[0], pos[1] + delta[1], pos[2] + delta[2]];
                if np[1] <= bpos[1]
                    || np[1] > bpos[1] + VERTICAL_REACH
                    || (np[0] - bpos[0]).abs() > HORIZONTAL_RADIUS
                    || (np[2] - bpos[2]).abs() > HORIZONTAL_RADIUS
                {
                    continue;
                }
                if visited.contains(&np) || by_pos.contains_key(&np) {
                    continue;
                }
                if has_envelope_overhead(np) {
                    visited.insert(np);
                    queue.push_back(np);
                }
            }
        }

        if !visited.is_empty() {
            let count = visited.len() as f64;
            let has_adjacent_levitite = visited.iter().any(|p| {
                [
                    [1, 0, 0],
                    [-1, 0, 0],
                    [0, 1, 0],
                    [0, -1, 0],
                    [0, 0, 1],
                    [0, 0, -1],
                ]
                .iter()
                .any(|d| {
                    by_pos
                        .get(&[p[0] + d[0], p[1] + d[1], p[2] + d[2]])
                        .is_some_and(|c| catalog::classify(&c.id).role == BlockRole::Levitite)
                })
            });
            let gas_type = if heat_role == BlockRole::SteamVent {
                LiftingGasType::Steam
            } else if has_adjacent_levitite {
                LiftingGasType::LevititeVapor
            } else {
                LiftingGasType::HotAir
            };
            let initial_heat = if heat_role == BlockRole::SteamVent {
                if cell.powered { 12 } else { 4 }
            } else {
                cell.heat.max(4)
            };
            let gas_fill = if cell.heat > 0 || cell.powered {
                0.85
            } else {
                0.35
            };
            pockets.push(BalloonPocket {
                volume: visited.len() as u32,
                center_local: [sum[0] / count, sum[1] / count, sum[2] / count],
                burner_pos: bpos,
                burner_heat: initial_heat,
                gas_type,
                gas_fill,
                layer_volumes: by_layer.into_iter().collect(),
            });
        }
    }

    pockets
}

/// Advances trapped pocket gas saturation smoothly toward burner/trim demand over `dt`.
pub fn step_balloon_gas(
    pockets: &mut [BalloonPocket],
    burner_override: Option<u8>,
    vertical_input: f32,
    dt: f64,
) {
    let v_ctrl = f64::from(vertical_input.clamp(-1.0, 1.0));
    let dt = dt.clamp(0.0, 0.25);
    for pocket in pockets {
        let base_heat = f64::from(burner_override.unwrap_or(pocket.burner_heat).min(15));
        let demand = ((base_heat + v_ctrl * 6.0) / 15.0).clamp(0.0, 1.0);
        let fill = pocket.gas_fill.clamp(0.0, 1.0);
        let rate = if demand >= fill { 0.85 } else { 0.22 };
        let step = (demand - fill).signum() * rate * dt;
        pocket.gas_fill = if (demand - fill).abs() <= step.abs() {
            demand
        } else {
            (fill + step).clamp(0.0, 1.0)
        };
    }
}

/// Evaluates world buoyancy force and righting torque for hot-air pockets and levitite blocks.
pub fn solve_buoyancy(
    world_y: f64,
    orientation: Quat,
    center_of_mass: Vec3,
    blocks: &[BlockCell],
    pockets: &[BalloonPocket],
    burner_override: Option<u8>,
    vertical_input: f32,
) -> BuoyancySummary {
    let rho = air_density(world_y);
    let up_local = quat_rotate_inv(orientation, [0.0, 1.0, 0.0]);
    let v_ctrl = f64::from(vertical_input.clamp(-1.0, 1.0));

    let mut hot_air_lift_n = 0.0_f64;
    let mut torque_local = [0.0_f64; 3];

    for pocket in pockets {
        let base_heat = f64::from(burner_override.unwrap_or(pocket.burner_heat).min(15));
        let effective_heat = (base_heat + v_ctrl * 6.0).clamp(0.0, 18.0);
        let fill_factor = 0.45 + 0.55 * pocket.gas_fill.clamp(0.0, 1.0);
        // Each trapped hot-air cell at standard heat lifts ~52 kg at sea level.
        let lift = f64::from(pocket.volume)
            * (160.0 + effective_heat * 62.0)
            * rho
            * fill_factor
            * pocket.gas_type.lift_multiplier();
        hot_air_lift_n += lift;

        let r = [
            pocket.center_local[0] - center_of_mass[0],
            pocket.center_local[1] - center_of_mass[1],
            pocket.center_local[2] - center_of_mass[2],
        ];
        torque_local = v_add(torque_local, v_cross(r, v_scale(up_local, lift)));
    }

    let mut levitite_lift_n = 0.0_f64;
    for cell in blocks {
        let info = catalog::classify(&cell.id);
        if info.buoyant_lift_n > 0.0 {
            // Levitite also supports gentle pilot vertical trim when piloted directly.
            let boost = (1.0 + v_ctrl * 0.35).clamp(0.4, 1.5);
            let lift = info.buoyant_lift_n * boost * (0.4 + 0.6 * rho);
            levitite_lift_n += lift;
            let r = [
                f64::from(cell.local[0]) + 0.5 - center_of_mass[0],
                f64::from(cell.local[1]) + 0.5 - center_of_mass[1],
                f64::from(cell.local[2]) + 0.5 - center_of_mass[2],
            ];
            torque_local = v_add(torque_local, v_cross(r, v_scale(up_local, lift)));
        }
    }

    let total = hot_air_lift_n + levitite_lift_n;
    BuoyancySummary {
        hot_air_lift_n,
        levitite_lift_n,
        force_world: [0.0, total, 0.0],
        torque_local,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Facing;

    #[test]
    fn layer_graph_tracks_y_layers_and_gas_warm_cool_cycle() {
        let blocks = {
            let mut b = vec![BlockCell {
                heat: 12,
                ..BlockCell::new([0, 0, 0], "aeronautics:adjustable_burner", Facing::North)
            }];
            for y in 1_i32..=3 {
                for x in -1_i32..=1 {
                    for z in -1_i32..=1 {
                        if x.abs() == 1 || z.abs() == 1 || y == 3 {
                            b.push(BlockCell::new(
                                [x, y, z],
                                "aeronautics:white_envelope",
                                Facing::North,
                            ));
                        }
                    }
                }
            }
            b
        };
        let mut pockets = detect_balloons(&blocks);
        assert_eq!(pockets.len(), 1);
        assert_eq!(pockets[0].volume, 2);
        assert_eq!(pockets[0].gas_type, LiftingGasType::HotAir);
        assert_eq!(pockets[0].layer_volumes, vec![(1, 1), (2, 1)]);

        let initial = pockets[0].gas_fill;
        for _ in 0..20 {
            step_balloon_gas(&mut pockets, Some(0), 0.0, 0.05);
        }
        assert!(pockets[0].gas_fill < initial - 0.15);

        let cooled = pockets[0].gas_fill;
        for _ in 0..20 {
            step_balloon_gas(&mut pockets, Some(15), 0.5, 0.05);
        }
        assert!(pockets[0].gas_fill > cooled + 0.35);
    }
}
