//! The main pistons and four side linkages share one interpolated stroke.
use super::{block_property, centered_transform};
use crate::solid::{RenderVessel, to_world};
use aeronautics_physics::{
    Facing, IDENTITY_QUAT, Quat, Vec3,
    docking::{Address, CONNECTOR, extension},
    math::{quat_from_euler, quat_mul, quat_rotate, v_add, v_len_sq, v_sub},
};
use mod_api::{ClientHost, LightCoords, LightLayer, ModelInstance, Overlay};
use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;
use std::sync::{LazyLock, Mutex, PoisonError};

pub(super) const MAIN: [&str; 4] = [
    "simulated:block/docking_connector/tachyon_base",
    "simulated:block/docking_connector/tachyon_base_powered",
    "simulated:block/docking_connector/main_piston_1",
    "simulated:block/docking_connector/main_piston_2",
];

pub(super) const MODELS: [&str; 3] = [
    "simulated:block/docking_connector/side_piston_1",
    "simulated:block/docking_connector/side_piston_2",
    "simulated:block/docking_connector/foot",
];
type Instances = HashMap<&'static str, Vec<ModelInstance>>;
#[derive(Default, Clone, Copy)]
struct Clamp {
    previous: f32,
    current: f32,
    locked: bool,
}
impl Clamp {
    fn tick(&mut self) -> bool {
        self.previous = self.current;
        self.current = crate::net::advance_foot(self.current, self.locked);
        self.locked || self.previous > 0.
    }
    fn angle(self, partial: f32) -> f64 {
        let t = self.previous + (self.current - self.previous) * partial.clamp(0., 1.);
        FRAC_PI_2 * f64::from(if self.locked { t * t } else { t })
    }
}

#[derive(Default, Clone, Copy)]
struct Linkage {
    clamp: Clamp,
    travel: Option<Motion>,
}

#[derive(Clone, Copy)]
struct Motion {
    from: u8,
    to: u8,
    age: u8,
}

impl Motion {
    fn distance(self, partial: f32) -> f64 {
        let start = f32::from(self.from);
        extension(start + (f32::from(self.to) - start) * partial.clamp(0., 1.))
    }
}

impl Linkage {
    fn tick(&mut self) -> bool {
        if let Some(motion) = &mut self.travel {
            motion.age += 1;
            if motion.age == 2 {
                motion.from = motion.to;
            } else if motion.age > 2 {
                self.travel = None;
            }
        }
        self.clamp.tick() || self.travel.is_some()
    }
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Frame {
    angle: f64,
    extension: Option<f64>,
}

pub(crate) fn receive_motion(dim: String, steps: Vec<crate::net::DockMotion>) {
    let mut all = CLAMPS.lock().unwrap_or_else(PoisonError::into_inner);
    let grid = all.entry(dim).or_default();
    for (end, from, to) in steps {
        grid.entry(end).or_default().travel = Some(Motion { from, to, age: 0 });
    }
}

type Grid = HashMap<Address, Linkage>;
static CLAMPS: LazyLock<Mutex<HashMap<String, Grid>>> = LazyLock::new(Mutex::default);
pub(crate) fn receive(dim: String, ends: Vec<Address>, locked: bool, initial: bool) {
    let mut all = CLAMPS.lock().unwrap_or_else(PoisonError::into_inner);
    let grid = all.entry(dim).or_default();
    for end in ends {
        let clamp = &mut grid.entry(end).or_default().clamp;
        clamp.locked = locked;
        if initial {
            clamp.previous = 1.;
            clamp.current = 1.;
        }
    }
}
pub(crate) fn receive_feet(dim: String, feet: Vec<crate::net::DockFoot>) {
    let mut all = CLAMPS.lock().unwrap_or_else(PoisonError::into_inner);
    let grid = all.entry(dim).or_default();
    for (end, value, locked) in feet {
        grid.entry(end).or_default().clamp = Clamp {
            previous: value,
            current: value,
            locked,
        };
    }
}

pub(crate) fn clear() {
    CLAMPS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}
pub(crate) fn tick() {
    CLAMPS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|_, grid| {
            grid.retain(|_, linkage| linkage.tick());
            !grid.is_empty()
        });
}
/// Sample once for the block entity and vessel passes. Settled connectors use EXTENDED.
pub fn dock_distances(dim: &str, partial: f32) -> HashMap<Address, f32> {
    let all = CLAMPS.lock().unwrap_or_else(PoisonError::into_inner);
    all.get(dim)
        .into_iter()
        .flatten()
        .filter_map(|(&end, link)| Some((end, link.travel?.distance(partial) as f32)))
        .collect()
}

pub(super) fn frames(dim: &str, partial: f32) -> HashMap<Address, Frame> {
    let all = CLAMPS.lock().unwrap_or_else(PoisonError::into_inner);
    all.get(dim)
        .into_iter()
        .flatten()
        .map(|(&end, link)| {
            (
                end,
                Frame {
                    angle: link.clamp.angle(partial),
                    extension: link.travel.map(|m| m.distance(partial)),
                },
            )
        })
        .collect()
}

// The source models face up. Keep the whole frame in f64 until the model
// matrices are written, including when a banked hull faces straight down.
fn front(face: Facing) -> Quat {
    match face {
        Facing::Up => IDENTITY_QUAT,
        Facing::Down => quat_from_euler(0., std::f64::consts::PI, 0.),
        _ => quat_mul(
            super::horizontal_rotation(face),
            quat_from_euler(0., -FRAC_PI_2, 0.),
        ),
    }
}

pub(super) fn draw(
    host: &dyn ClientHost,
    vessels: &[RenderVessel],
    clamps: &HashMap<Address, Frame>,
    camera: Vec3,
    out: &mut Instances,
) {
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let mut submit =
        |center: Vec3, orientation: Quat, face: Facing, extended: bool, pose: Frame| {
            if v_len_sq(v_sub(center, camera)) > 256. * 256. {
                return;
            }
            let pos = center.map(|n| n.floor() as i32);
            let sample = |layer| level.brightness(host, layer, pos).unwrap_or(0).clamp(0, 15) as u8;
            let light = LightCoords::new(sample(LightLayer::Block), sample(LightLayer::Sky))
                .unwrap_or(LightCoords::FULL_BRIGHT);
            let frame = quat_mul(orientation, front(face));
            linkage(
                out,
                center,
                frame,
                pose.extension.unwrap_or(if extended { 1. } else { 0. }),
                pose.angle,
                light,
            );
        };
    for (&(grid, p), &pose) in clamps {
        if grid != 0
            || !level.is_loaded(host, p)
            || level.block(host, p).is_none_or(|b| b.id(host) != CONNECTOR)
        {
            continue;
        }
        if let Some(face) = level
            .block_property(host, p, "facing")
            .as_deref()
            .and_then(Facing::from_name)
        {
            let extended = level.block_property(host, p, "extended").as_deref() == Some("true");
            submit(
                p.map(|n| f64::from(n) + 0.5),
                IDENTITY_QUAT,
                face,
                extended,
                pose,
            );
        }
    }
    for vessel in vessels {
        for b in vessel.blocks.iter().filter(|b| b.block_id == CONNECTOR) {
            let center = to_world(
                vessel.position,
                vessel.orientation,
                vessel.center_of_mass,
                b.local.map(|n| f64::from(n) + 0.5),
            );
            let pose = clamps
                .get(&(vessel.id, b.local))
                .copied()
                .unwrap_or_default();
            submit(
                center,
                vessel.orientation,
                b.facing,
                block_property(b, "extended") == Some("true"),
                pose,
            );
        }
    }
}

fn linkage(
    out: &mut Instances,
    center: Vec3,
    frame: Quat,
    extension: f64,
    angle: f64,
    light: LightCoords,
) {
    // All three models are authored around their hinge at the local origin.
    // The lower pin follows the middle piston at half the plate's stroke.
    let pivot = [0., 7.5 / 16. + extension, -7.5 / 16.];
    let lower = [0., -6. / 16. + extension * 0.5, -6. / 16.];
    let foot = quat_from_euler(0., angle, 0.);
    let upper = v_add(pivot, quat_rotate(foot, [0., -2.5 / 16., 1.5 / 16.]));
    let delta = v_sub(upper, lower);
    let axis = quat_from_euler(0., delta[2].atan2(delta[1]), 0.);
    for side in 0..4 {
        let rotation = quat_mul(frame, quat_from_euler(f64::from(side) * FRAC_PI_2, 0., 0.));
        for (model, pos, q) in [
            (MODELS[0], lower, axis),
            (MODELS[1], upper, axis),
            (MODELS[2], pivot, foot),
        ] {
            let origin = v_add(center, quat_rotate(rotation, pos));
            let mut matrix = centered_transform(quat_mul(rotation, q), 1.);
            for i in [3, 7, 11] {
                matrix[i] = 0.;
            }
            out.entry(model).or_default().push(ModelInstance::new(
                origin,
                matrix,
                0xffff_ffff,
                light,
                Overlay::NONE,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn piston_motion_eases_between_server_steps_and_expires_without_opening_the_clamp() {
        let mut link = Linkage {
            clamp: Clamp {
                previous: 1.,
                current: 1.,
                locked: true,
            },
            travel: Some(Motion {
                from: 3,
                to: 2,
                age: 0,
            }),
        };
        assert!(link.tick());
        assert!((link.travel.unwrap().distance(0.5) - 0.15625).abs() < 1e-6);
        assert!(link.tick());
        assert!((link.travel.unwrap().distance(0.) - 0.104).abs() < 1e-6);
        assert!(link.tick());
        assert!(link.travel.is_none());
        assert_eq!(link.clamp.angle(0.), FRAC_PI_2);
    }

    #[test]
    fn partial_clamps_override_the_settled_snapshot_without_resetting_the_piston() {
        let dim = "test:partial_clamps";
        let a = (0, [4, 64, 8]);
        let b = (7, [0; 3]);
        receive(dim.into(), vec![a], true, true);
        receive_motion(dim.into(), vec![(b, 4, 4)]);
        receive_feet(dim.into(), vec![(a, 0.5, true), (b, 0.5, false)]);
        let sample = frames(dim, 0.25);
        assert!((sample[&a].angle.to_degrees() - 22.5).abs() < 1e-5);
        assert!((sample[&b].angle.to_degrees() - 45.).abs() < 1e-5);
        assert!((sample[&b].extension.unwrap() - 0.352).abs() < 1e-5);
        CLAMPS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(dim);
    }

    #[test]
    fn clamp_motion_interpolates_before_easing_and_can_reverse_mid_stroke() {
        let mut clamp = Clamp {
            locked: true,
            ..Default::default()
        };
        for _ in 0..4 {
            assert!(clamp.tick());
        }
        assert!((clamp.angle(0.5).to_degrees() - 24.80625).abs() < 1e-4);
        clamp.locked = false;
        assert!(clamp.tick());
        assert!((clamp.angle(0.5).to_degrees() - 47.25).abs() < 1e-4);
        for _ in 0..5 {
            clamp.tick();
        }
        assert_eq!(clamp.angle(1.), 0.);
        assert!(!clamp.tick());
    }

    #[test]
    fn locked_feet_follow_the_plate_and_point_toward_the_other_connector_after_banking() {
        let mut out = Instances::new();
        let light = LightCoords::new(4, 9).unwrap();
        let center = [4., 66., 3.];
        for face in [
            Facing::Up,
            Facing::North,
            Facing::West,
            Facing::East,
            Facing::South,
            Facing::Down,
        ] {
            out.clear();
            let bank = quat_from_euler(0., 0., FRAC_PI_2);
            linkage(
                &mut out,
                center,
                quat_mul(bank, front(face)),
                1.,
                FRAC_PI_2,
                light,
            );
            let up = quat_rotate(bank, face.unit());
            for side in 0..4 {
                let lower = out[MODELS[0]][side];
                let upper = out[MODELS[1]][side];
                let foot = out[MODELS[2]][side];
                assert_eq!(foot.light, light);
                let axis = |m: ModelInstance| [1, 5, 9].map(|i| f64::from(m.transform[i]));
                let separation = v_sub(upper.origin, lower.origin);
                let length = v_len_sq(separation).sqrt();
                assert!(
                    v_len_sq(v_sub(
                        aeronautics_physics::math::v_scale(axis(lower), length),
                        separation
                    )) < 1e-12
                );
                let height = aeronautics_physics::math::v_dot(v_sub(foot.origin, center), up);
                assert!(
                    (height - 1.46875).abs() < 1e-8,
                    "{face:?} {side} height {height}"
                );
                assert!((aeronautics_physics::math::v_dot(axis(foot), up)).abs() < 1e-6);
            }
        }
    }
}
