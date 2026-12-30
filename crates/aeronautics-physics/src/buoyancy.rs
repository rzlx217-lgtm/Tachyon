//! Hot-air balloon layer-graph detection, gas types, atmospheric buoyancy, and levitite lift.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::catalog::{self, BlockRole};
use crate::mass::BlockCell;
use crate::math::{
    GRAVITY, Pos, Quat, Vec3, air_density, quat_rotate_inv, v_add, v_cross, v_dot, v_scale, v_sub,
};

// Tachyon uses kg. One base lift unit is calibrated to an ordinary hull block.
const LIFT_UNIT_KG: f64 = 80.0;
pub(crate) const MAX_CAVITY_CELLS: usize = 512;
const HORIZONTAL_RADIUS: i32 = 6;
pub(crate) const VERTICAL_REACH: i32 = 12;
const BALLAST_FULL_MASS_UNITS: f64 = 75.0;
/// Default maximum cubic metres from AeroBlockConfigs.steamVentMaxHotAir.
pub const STEAM_VENT_CAPACITY: i32 = 5000;
/// Default maximum cubic metres from AeroBlockConfigs.hotAirBurnerMaxHotAir.
pub const BURNER_CAPACITY: i32 = 500;

/// Lifting medium contained inside an enclosed/domed envelope pocket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LiftingGasType {
    #[default]
    HotAir,
    Steam,
    LevititeVapor,
}

impl LiftingGasType {
    /// Lift per filled cell. Steam and hot air have the same default strength.
    pub fn lift_multiplier(self) -> f64 {
        match self {
            Self::HotAir | Self::Steam => 1.5,
            Self::LevititeVapor => 2.25,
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
    /// Gas emitters feeding the same trapped volume, including the primary
    /// one. Older saves without this list rebuild it from the hull on load.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<Pos>,
    pub burner_heat: u8,
    #[serde(default)]
    pub gas_type: LiftingGasType,
    #[serde(default = "default_gas_fill")]
    pub gas_fill: f64,
    #[serde(default)]
    pub layer_volumes: Vec<(i32, u32)>,
    /// Mean outer product of cell offsets about the pocket center. Older
    /// saves retain their center of lift until the next structure refresh.
    #[serde(default)]
    pub covariance: [Vec3; 3],
}

impl BalloonPocket {
    pub(crate) fn fed_by(&self, pos: Pos) -> bool {
        self.burner_pos == pos || self.providers.contains(&pos)
    }

    fn supply(&self, volumes: &BTreeMap<Pos, f64>) -> Option<f64> {
        if self.providers.is_empty() {
            return volumes.get(&self.burner_pos).copied();
        }
        self.providers
            .iter()
            .filter_map(|p| volumes.get(p).copied())
            .reduce(|a, b| a + b)
    }
}

/// Net buoyant force (world space) and torque (local body space around CoM).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BuoyancySummary {
    pub hot_air_lift_n: f64,
    pub levitite_lift_n: f64,
    /// Signed vertical force of stored ballast water, negative when filled.
    pub ballast_force_n: f64,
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
                return crate::gust::airtight(&cell.id);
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
        let mut center = [0.; 3];
        let mut covariance = [[0.; 3]; 3];
        let mut count = 0_u32;

        while let Some(pos) = queue.pop_front() {
            global_claimed.insert(pos);
            *by_layer.entry(pos[1]).or_insert(0) += 1;
            // Welford's update keeps second moments independent of grid origin.
            count += 1;
            let point = pos.map(|n| f64::from(n) + 0.5);
            let offset = v_sub(point, center);
            center = v_add(center, v_scale(offset, 1. / f64::from(count)));
            for (row, component) in covariance.iter_mut().zip(offset) {
                *row = v_add(*row, v_scale(v_sub(point, center), component));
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
                // Finish processing all queued cells at the cap. Every cell
                // counted in the volume must also contribute to the moments.
                if visited.len() >= MAX_CAVITY_CELLS {
                    break;
                }
                if visited.contains(&np) || global_claimed.contains(&np) || by_pos.contains_key(&np)
                {
                    continue;
                }
                if has_envelope_overhead(np) {
                    visited.insert(np);
                    queue.push_back(np);
                }
            }
        }

        if !visited.is_empty() {
            let count = f64::from(count);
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
            let mut providers = Vec::new();
            // Steam and ordinary hot air have the same default lift and
            // response times. Collect their targets before capping the sum.
            let mut has_burner = false;
            for &[x, y, z] in &visited {
                let Some(below) = y.checked_sub(1) else {
                    continue;
                };
                let p = [x, below, z];
                if let Some(c) = by_pos.get(&p) {
                    let role = catalog::classify(&c.id).role;
                    if matches!(role, BlockRole::SteamVent | BlockRole::Burner) {
                        providers.push(p);
                        has_burner |= role == BlockRole::Burner;
                    }
                }
            }
            providers.sort_unstable();
            let gas_type = if !has_burner {
                LiftingGasType::Steam
            } else if has_adjacent_levitite {
                LiftingGasType::LevititeVapor
            } else {
                LiftingGasType::HotAir
            };
            // A vent's lamp alone says nothing about the boiler or stored gas.
            let initial_heat = providers
                .iter()
                .filter_map(|p| by_pos.get(p))
                .filter(|b| catalog::classify(&b.id).role == BlockRole::Burner)
                .map(|b| b.heat.min(15))
                .max()
                .unwrap_or(0);
            // Assembly may capture an already hot envelope. A cold burner
            // starts empty and cannot produce lift until supplied.
            let gas_fill = f64::from(initial_heat) / 15.0;
            pockets.push(BalloonPocket {
                volume: visited.len() as u32,
                center_local: center,
                covariance: covariance.map(|row| v_scale(row, 1. / count)),
                burner_pos: bpos,
                providers,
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
    step_supplied_gas(
        pockets,
        burner_override,
        vertical_input,
        dt,
        &BTreeMap::new(),
    );
}

pub(crate) fn step_supplied_gas(
    pockets: &mut [BalloonPocket],
    burner_override: Option<u8>,
    vertical_input: f32,
    dt: f64,
    volumes: &BTreeMap<Pos, f64>,
) {
    if !dt.is_finite() || dt <= 0.0 || !vertical_input.is_finite() {
        return;
    }
    let trim = f64::from(vertical_input.clamp(-1.0, 1.0)) * 6.0;
    for pocket in pockets {
        let target = if let Some(volume) = pocket.supply(volumes) {
            (volume / f64::from(pocket.volume.max(1))).clamp(0., 1.)
        } else if pocket.gas_type == LiftingGasType::Steam {
            f64::from(pocket.burner_heat.min(15)) / 15.0
        } else {
            let heat = burner_override.unwrap_or(pocket.burner_heat);
            ((f64::from(heat.min(15)) + trim) / 15.0).clamp(0.0, 1.0)
        };
        let mut fill = pocket.gas_fill.clamp(0.0, 1.0);
        // ServerBalloon.updateGasAmounts, in fractions of capacity. Both
        // directions take 180 ticks, with faster response near the target.
        let mut ticks = dt.min(0.25) * 20.0;
        while ticks > 0.0 {
            let error = target - fill;
            let relative = error / 0.05;
            let gain = 1.0 + 5.0 / (1.0 + 3.0 * relative * relative);
            fill += error / 180.0 * gain * ticks.min(1.0);
            ticks -= 1.0;
        }
        pocket.gas_fill = fill;
    }
}

/// Evaluates world buoyancy force and righting torque for hot-air pockets and levitite blocks.
pub fn solve_buoyancy(
    world_y: f64,
    orientation: Quat,
    center_of_mass: Vec3,
    blocks: &[BlockCell],
    pockets: &[BalloonPocket],
    _burner_override: Option<u8>,
    vertical_input: f32,
) -> BuoyancySummary {
    let rho = air_density(world_y);
    let up_local = quat_rotate_inv(orientation, [0.0, 1.0, 0.0]);
    let v_ctrl = f64::from(vertical_input.clamp(-1.0, 1.0));

    let mut hot_air_lift_n = 0.0_f64;
    let mut torque_local = [0.0_f64; 3];

    for pocket in pockets {
        // The burner changes the target, never the force directly. Apply
        // pressure once at the envelope center, not at the hull's CoM.
        let filled = f64::from(pocket.volume) * pocket.gas_fill.clamp(0., 1.);
        let force = filled * pocket.gas_type.lift_multiplier() * LIFT_UNIT_KG * GRAVITY;
        let r = v_sub(pocket.center_local, center_of_mass);
        let altitude = world_y + v_dot(r, up_local);
        let pressure = air_density(altitude);
        hot_air_lift_n += force * pressure;

        // Pressure depends only on world Y. Rotate its forward difference
        // into the body frame before weighting all three local moments.
        let slope = (air_density(altitude + 0.1) - pressure) / 0.1;
        let gradient = v_scale(up_local, slope);
        let shift = pocket.covariance.map(|row| v_dot(row, gradient));
        let weighted_arm = v_add(v_scale(r, pressure), shift);
        torque_local = v_add(
            torque_local,
            v_cross(weighted_arm, v_scale(up_local, force)),
        );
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

    let mut ballast_force_n = 0.0_f64;
    for cell in blocks {
        if cell.id != "create_submarine:ballast_tank" {
            continue;
        }
        let fill = cell
            .machine
            .as_ref()
            .map_or(0.0, |machine| machine.ballast_fill)
            .clamp(0.0, 1.0);
        let force = -BALLAST_FULL_MASS_UNITS * LIFT_UNIT_KG * GRAVITY * fill;
        ballast_force_n += force;
        let r = [0, 1, 2].map(|i| f64::from(cell.local[i]) + 0.5 - center_of_mass[i]);
        torque_local = v_add(torque_local, v_cross(r, v_scale(up_local, force)));
    }

    let total = hot_air_lift_n + levitite_lift_n + ballast_force_n;
    BuoyancySummary {
        hot_air_lift_n,
        levitite_lift_n,
        ballast_force_n,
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

        pockets[0].gas_fill = 0.05;
        step_balloon_gas(&mut pockets, Some(0), 0.0, 0.05);
        // At 5% error the gain is 2.25. A single tick removes 1/80.
        assert!((pockets[0].gas_fill - 0.049375).abs() < 1e-12);
        let mut ticks = pockets.clone();
        for _ in 0..5 {
            step_balloon_gas(&mut ticks, Some(15), 0., 0.05);
        }
        step_balloon_gas(&mut pockets, Some(15), 0., 0.25);
        assert_eq!(pockets, ticks);
        assert!(pockets[0].gas_fill > 0.075 && pockets[0].gas_fill < 0.076);
    }

    #[test]
    fn sloped_pocket_applies_more_lift_on_the_lower_side_even_when_centered() {
        let mut burner = BlockCell::new([0; 3], "aeronautics:adjustable_burner", Facing::Up);
        burner.heat = 15;
        let blocks = [
            burner,
            BlockCell::new([0, 2, 0], "aeronautics:white_envelope", Facing::North),
            BlockCell::new([1, 3, 0], "aeronautics:white_envelope", Facing::North),
        ];
        let mut pockets = detect_balloons(&blocks);
        let center = pockets[0].center_local;
        let solve = |pockets: &[BalloonPocket]| {
            solve_buoyancy(
                64.,
                crate::IDENTITY_QUAT,
                center,
                &blocks,
                pockets,
                Some(0),
                0.,
            )
        };
        let full = solve(&pockets);
        assert!((full.hot_air_lift_n - 3531.6).abs() < 1e-8);
        // Cells (0,1), (1,1), (1,2) have xy covariance 1/9. The
        // lower left cell sees the greatest pressure, producing negative Z.
        assert!((full.torque_local[2] + 1.78323).abs() < 0.001);
        pockets[0].gas_type = LiftingGasType::Steam;
        pockets[0].gas_fill = 0.5;
        assert_eq!(solve(&pockets).hot_air_lift_n, full.hot_air_lift_n * 0.5);
        pockets[0].gas_fill = 0.;
        assert_eq!(solve(&pockets), BuoyancySummary::default());
    }

    #[test]
    fn ballast_water_adds_downward_force_with_torque_in_the_vessel_frame() {
        let mut tank = BlockCell::new([1, 0, 0], "create_submarine:ballast_tank", Facing::North);
        let solve = |tank: &BlockCell, orientation| {
            solve_buoyancy(
                64.0,
                orientation,
                [0.5; 3],
                std::slice::from_ref(tank),
                &[],
                None,
                0.0,
            )
        };
        let expected = -75.0 * LIFT_UNIT_KG * GRAVITY;
        assert_eq!(
            solve(&tank, crate::IDENTITY_QUAT),
            BuoyancySummary::default()
        );
        tank.machine = Some(Box::new(crate::mass::Machine::default()));
        for fill in [0.0_f64, 0.5, 1.0, 1.5] {
            tank.machine.as_mut().unwrap().ballast_fill = fill;
            let force = expected * fill.min(1.0);
            let summary = solve(&tank, crate::IDENTITY_QUAT);
            assert_eq!(summary.ballast_force_n, force);
            assert_eq!(summary.force_world, [0.0, force, 0.0]);
            assert_eq!(summary.torque_local, [0.0, 0.0, force]);
        }
        // After a quarter roll the tank sits above/below the centre of mass.
        let rolled = solve(
            &tank,
            crate::math::quat_from_euler(0., 0., std::f64::consts::FRAC_PI_2),
        );
        assert_eq!(rolled.force_world, [0.0, expected, 0.0]);
        assert!(rolled.torque_local.iter().all(|n| n.abs() < 1e-9));
    }

    #[test]
    fn steam_providers_sum_once_in_any_order_and_survive_a_split_and_merge() {
        let vent = |x| BlockCell::new([x, 0, 0], "aeronautics:steam_vent", Facing::Up);
        let roof = |x| BlockCell::new([x, 2, 0], "aeronautics:white_envelope", Facing::Up);
        let mut ship = crate::RigidContraption::from_blocks(
            1,
            [0.; 3],
            vec![vent(0), vent(2), roof(0), roof(1), roof(2)],
        );
        let left = [0; 3];
        let right = [2, 0, 0];
        let supply = BTreeMap::from([(left, 0.25), (right, 0.5), ([9, 0, 0], 5000.)]);
        assert_eq!(ship.balloons.len(), 1);
        assert_eq!(ship.balloons[0].providers, [left, right]);
        assert_eq!(ship.balloons[0].supply(&supply), Some(0.75));
        ship.balloons[0].gas_fill = 0.25;
        step_supplied_gas(&mut ship.balloons, Some(15), 1., 0.05, &supply);
        assert_eq!(ship.balloons[0].gas_fill, 0.25);
        ship.blocks.reverse();
        ship.refresh_structure();
        assert_eq!(ship.balloons[0].burner_pos, right);
        assert_eq!(ship.balloons[0].gas_fill, 0.25);
        ship.blocks
            .push(BlockCell::new([1, 1, 0], "minecraft:stone", Facing::North));
        ship.refresh_structure();
        assert_eq!(ship.balloons.len(), 2);
        for p in &ship.balloons {
            assert_eq!(p.volume, 1);
            assert_eq!(p.gas_fill, 0.375);
            assert_eq!(p.supply(&supply), Some(supply[&p.burner_pos]));
        }
        ship.blocks.pop();
        ship.refresh_structure();
        assert_eq!(ship.balloons.len(), 1);
        assert_eq!(ship.balloons[0].gas_fill, 0.25);
        ship.blocks.retain(|c| c.local != right);
        ship.refresh_structure();
        assert_eq!(ship.balloons[0].burner_pos, left);
        assert_eq!(ship.balloons[0].gas_fill, 0.25);
        assert_eq!(ship.balloons[0].supply(&supply), Some(0.25));
    }

    #[test]
    fn legacy_pocket_reconnects_vents_without_resetting_fill() {
        let mut ship = crate::RigidContraption::from_blocks(
            1,
            [0.; 3],
            vec![
                BlockCell::new([0; 3], "aeronautics:steam_vent", Facing::Up),
                BlockCell::new([1, 0, 0], "aeronautics:steam_vent", Facing::Up),
                BlockCell::new([0, 2, 0], "aeronautics:white_envelope", Facing::Up),
                BlockCell::new([1, 2, 0], "aeronautics:white_envelope", Facing::Up),
            ],
        );
        ship.balloons[0].providers.clear();
        ship.balloons[0].gas_fill = 0.125;
        ship.surface_indices.clear();
        ship.ensure_caches();
        assert_eq!(ship.balloons[0].providers, [[0; 3], [1, 0, 0]]);
        assert_eq!(ship.balloons[0].gas_fill, 0.125);
    }

    #[test]
    fn capped_pocket_has_consistent_volume_layers_and_center() {
        let mut blocks = vec![BlockCell::new(
            [0; 3],
            "aeronautics:adjustable_burner",
            Facing::Up,
        )];
        for x in -6..=6 {
            for z in -6..=6 {
                blocks.push(BlockCell::new(
                    [x, 12, z],
                    "aeronautics:white_envelope",
                    Facing::North,
                ));
            }
        }
        let p = detect_balloons(&blocks).pop().unwrap();
        assert_eq!(p.volume, 512);
        assert_eq!(
            p.layer_volumes.iter().map(|(_, n)| n).sum::<u32>(),
            p.volume
        );
        let mean_y = p
            .layer_volumes
            .iter()
            .map(|(y, n)| (f64::from(*y) + 0.5) * f64::from(*n))
            .sum::<f64>()
            / 512.;
        assert!((mean_y - p.center_local[1]).abs() < 1e-10);
    }
}
