//! Borehead plates orbit with the cutting face. Each toothed wheel also spins
//! about its own tangential axle, with the position-dependent sign used by Offroad.
use super::{block_property, centered_transform};
use crate::net::{DriveReading, RenderBlock};
use crate::solid::{RenderVessel, to_world};
use aeronautics_physics::aero::{
    borehead::{BEARING, WHEEL, cutting_faces},
    rotor_rotation,
};
use aeronautics_physics::math::{quat_mul, quat_rotate, v_add, v_scale, v_sub};
use aeronautics_physics::{Facing, IDENTITY_QUAT, Pos, Quat, Vec3};
use mod_api::{LightCoords, ModelInstance, Overlay};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub(super) const TOP: &str = "create:block/bearing/top";
pub(super) const WHEEL_MODEL: &str = "offroad:block/rockcutting_wheel/wheel";
const X: Vec3 = [1., 0., 0.];
const Y: Vec3 = [0., 1., 0.];
const Z: Vec3 = [0., 0., 1.];

/// Minecraft's facing rotation also fixes the roll about the normal. The two
/// axis_along_first variants swap which side of the housing supports the axle.
fn front(face: Facing) -> Quat {
    match face {
        Facing::Up => IDENTITY_QUAT,
        Facing::Down => rotor_rotation(X, PI),
        Facing::South => rotor_rotation(X, FRAC_PI_2),
        Facing::North => quat_mul(rotor_rotation(X, FRAC_PI_2), rotor_rotation(Z, PI)),
        Facing::East => quat_mul(rotor_rotation(X, FRAC_PI_2), rotor_rotation(Z, -FRAC_PI_2)),
        Facing::West => quat_mul(rotor_rotation(X, FRAC_PI_2), rotor_rotation(Z, FRAC_PI_2)),
    }
}

fn wheel_mount(face: Facing, first: bool) -> Quat {
    let axis = if matches!(face, Facing::East | Facing::West) == first {
        Z
    } else {
        X
    };
    quat_mul(front(face), rotor_rotation(axis, FRAC_PI_2))
}

/// Tangential motion decides the rolling direction. Wheels exactly on an
/// axle use the other coordinate and the sign of the bearing's angle delta.
fn reverse(face: Facing, first: bool, [x, y, z]: Pos, positive: bool) -> bool {
    use Facing::*;
    match (face, first) {
        (Up | Down | East | West, true) => {
            if z != 0 {
                z < 0
            } else if matches!(face, East | West) {
                (y > 0) == positive
            } else {
                (x > 0) != positive
            }
        }
        (East | West, false) | (North | South, true) => {
            if y != 0 {
                (y > 0) != matches!(face, West | North)
            } else if matches!(face, North | South) {
                ((face == South) == (x > 0)) != positive
            } else {
                ((face == East) == (z > 0)) == positive
            }
        }
        (Up | Down | North | South, false) => {
            if x != 0 {
                (x > 0) != (face == Down)
            } else if matches!(face, Up | Down) {
                ((face == Up) == (z > 0)) != positive
            } else {
                (y > 0) == positive
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Spin {
    phase: f32,
    step: f32,
    remaining: f32,
}

impl Spin {
    fn tick(&mut self, drive: DriveReading, reverse: bool) {
        // RockCuttingWheelActor chases a target eight times the bearing's
        // angular step. When stalled it finishes the old chase, then rests.
        if !drive.stalled && drive.rpm != 0. {
            let step = drive.rpm * TAU / 1200. * 8.;
            self.remaining = if reverse { -step } else { step };
        }
        self.step = 0.3 * self.remaining;
        self.remaining -= self.step;
        self.phase = (self.phase + self.step).rem_euclid(TAU);
    }

    fn angle(&self, partial: f32) -> f32 {
        self.phase - self.step * (1. - partial)
    }
}

#[derive(Clone, Debug)]
struct Wheel {
    index: usize,
    head: Option<usize>,
    mount: Quat,
    reverse: [bool; 2],
    spin: Spin,
}

#[derive(Clone, Debug)]
pub(crate) struct Cutters {
    plates: Vec<(usize, bool)>,
    wheels: Vec<Wheel>,
}

fn reading(drives: &[DriveReading], i: usize) -> DriveReading {
    drives
        .binary_search_by_key(&(i as u16), |d| d.index)
        .map_or_else(|_| DriveReading::default(), |j| drives[j])
}

fn center(block: &RenderBlock) -> Vec3 {
    block.local.map(|coordinate| f64::from(coordinate) + 0.5)
}

impl Cutters {
    pub(crate) fn new(blocks: &[RenderBlock]) -> Option<Self> {
        if !blocks
            .iter()
            .any(|b| matches!(b.block_id.as_str(), BEARING | WHEEL))
        {
            return None;
        }
        let grid = blocks
            .iter()
            .enumerate()
            .map(|(i, b)| (i, b.local, b.block_id.as_str(), b.facing));
        let mut owner = vec![None; blocks.len()];
        for (head, members) in cutting_faces(grid) {
            owner[head] = Some(head);
            for index in members {
                owner[index] = Some(head);
            }
        }
        let mut plates = Vec::new();
        let mut wheels = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            let head = owner[index];
            if block.block_id == BEARING {
                plates.push((index, head.is_some()));
            } else if block.block_id == WHEEL {
                let first = block_property(block, "axis_along_first") == Some("true");
                let offset = head.map_or([0; 3], |i| {
                    [0, 1, 2].map(|k| block.local[k].saturating_sub(blocks[i].local[k]))
                });
                wheels.push(Wheel {
                    index,
                    head,
                    mount: wheel_mount(block.facing, first),
                    reverse: [false, true]
                        .map(|positive| reverse(block.facing, first, offset, positive)),
                    spin: Spin::default(),
                });
            }
        }
        Some(Self { plates, wheels })
    }

    pub(crate) fn tick(&mut self, drives: &[DriveReading]) {
        for wheel in &mut self.wheels {
            if let Some(head) = wheel.head {
                let drive = reading(drives, head);
                wheel
                    .spin
                    .tick(drive, wheel.reverse[usize::from(drive.rpm > 0.)]);
            }
        }
    }

    pub(super) fn draw(
        &self,
        vessel: &RenderVessel,
        partial: f32,
        batches: &mut HashMap<&'static str, Vec<ModelInstance>>,
        mut sample_light: impl FnMut(Pos) -> (u8, u8),
    ) {
        let turn = |i: usize| {
            rotor_rotation(
                vessel.blocks[i].facing.unit(),
                reading(&vessel.drives, i).rotation(partial),
            )
        };
        let mut emit = |id: &'static str, local: Vec3, rotation: Quat| {
            let origin = to_world(
                vessel.position,
                vessel.orientation,
                vessel.center_of_mass,
                local,
            );
            let rotation = quat_mul(vessel.orientation, rotation);
            let rows = model_transform(rotation, id == WHEEL_MODEL);
            let (block, sky) = sample_light(origin.map(|v| v.floor() as i32));
            let light = LightCoords::new(block, sky).unwrap_or(LightCoords::FULL_BRIGHT);
            batches.entry(id).or_default().push(ModelInstance::new(
                origin,
                rows,
                0xffff_ffff,
                light,
                Overlay::NONE,
            ));
        };
        for &(i, active) in &self.plates {
            let bearing = &vessel.blocks[i];
            let orientation = front(bearing.facing);
            emit(
                TOP,
                center(bearing),
                if active {
                    quat_mul(turn(i), orientation)
                } else {
                    orientation
                },
            );
        }
        for wheel in &self.wheels {
            let block = &vessel.blocks[wheel.index];
            let mut local = v_add(center(block), v_scale(block.facing.unit(), 10. / 16.));
            let mut orientation = wheel.mount;
            if let Some(i) = wheel.head {
                let pivot = center(&vessel.blocks[i]);
                let orbit = turn(i);
                local = v_add(pivot, quat_rotate(orbit, v_sub(local, pivot)));
                let spin = rotor_rotation(Y, wheel.spin.angle(partial));
                orientation = quat_mul(orbit, quat_mul(wheel.mount, spin));
            }
            emit(WHEEL_MODEL, local, orientation);
        }
    }
}

fn model_transform(rotation: Quat, wheel: bool) -> [f32; 12] {
    let mut rows = centered_transform(rotation, 1.);
    if wheel {
        // The imported wheel OBJ has its axle at Y=0. The bearing model is
        // centred at Y=0.5. Compensate in model space before rotating the hull.
        for (i, offset) in quat_rotate(rotation, [0., 0.5, 0.]).into_iter().enumerate() {
            rows[i * 4 + 3] += offset as f32;
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid;
    use aeronautics_physics::math::v_len;
    use aeronautics_physics::{BlockCell, RigidContraption, StepTelemetry, quat_from_euler};

    #[test]
    fn both_wheel_variants_align_on_all_faces_and_keep_the_obj_axle_centred() {
        use Facing::*;
        for (face, axles) in [
            (Up, [X, Z]),
            (Down, [X, Z]),
            (West, [Y, Z]),
            (East, [Y, Z]),
            (North, [X, Y]),
            (South, [X, Y]),
        ] {
            assert!(v_len(v_sub(quat_rotate(front(face), Y), face.unit())) < 1e-6);
            for (first, axle) in [false, true].into_iter().zip(axles) {
                let q = quat_mul(wheel_mount(face, first), rotor_rotation(Y, 1.1));
                assert!(v_len(v_sub(quat_rotate(q, Y).map(f64::abs), axle)) < 1e-6);
                for row in model_transform(q, true).chunks_exact(4) {
                    assert!((row[0] * 0.5 + row[2] * 0.5 + row[3]).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn cutter_roll_tracks_its_tangent_and_axis_ties_follow_signed_motion() {
        use Facing::*;
        for positive in [true, false] {
            assert!(reverse(South, false, [1, 0, 1], positive));
            assert!(!reverse(South, false, [-1, 0, 1], positive));
            assert!(reverse(Down, false, [-1, -1, 0], positive));
            assert!(reverse(West, false, [-1, -1, 0], positive));
            assert!(!reverse(East, false, [1, -1, 0], positive));
            assert!(reverse(Up, true, [0, 1, -1], positive));
            assert_eq!(reverse(North, true, [1, 0, -1], positive), positive);
            assert_eq!(reverse(Up, true, [1, 1, 0], positive), !positive);
            assert_eq!(reverse(East, true, [1, 1, 0], positive), positive);
        }
    }

    #[test]
    fn orbit_spin_and_world_light_follow_the_same_socket_without_moving_spares() {
        let _guard = solid::SOLID_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        solid::clear();
        let dim = "minecraft:overworld";
        let mut body = RigidContraption::from_blocks(
            57,
            [4., 65., 3.],
            vec![
                BlockCell::new([0; 3], BEARING, Facing::South),
                BlockCell::new([0, 0, 1], WHEEL, Facing::South),
                BlockCell::new([1, 0, 1], WHEEL, Facing::South),
                BlockCell::new([3, 0, 1], WHEEL, Facing::South),
                BlockCell::new([0, 0, -1], "minecraft:barrel", Facing::Up),
            ],
        );
        body.orientation = quat_from_euler(0.6, 0.1, -0.4);
        let mut snap = crate::net::snapshot_from(&body, dim, None, StepTelemetry::default());
        snap.blocks[1].state = Some(format!("{WHEEL}[axis_along_first=true,facing=south]"));
        solid::apply_snapshot(snap.clone());
        let drive = DriveReading {
            index: 0,
            rpm: 40.,
            angle: FRAC_PI_2 - 40. * TAU / 1200.,
            ..Default::default()
        };
        solid::set_drives(body.id, 1, vec![drive]);
        solid::client_tick();
        solid::apply_snapshot(snap.clone());
        let vessel = &solid::render_vessels(dim, 0.)[0];
        let cutters = solid::render_cutters(vessel).unwrap();
        assert_eq!(cutters.wheels[0].mount, wheel_mount(Facing::South, true));
        let step = -0.3 * 8. * drive.rpm * TAU / 1200.;
        assert!((cutters.wheels[1].spin.step - step).abs() < 1e-6);
        assert_eq!(cutters.wheels[2].spin.step, 0.);
        let mut batches = HashMap::new();
        let tip = body.local_to_world([0.5, 1.5, 2.125]);
        cutters.draw(vessel, 0., &mut batches, |pos| {
            if pos == tip.map(|v| v.floor() as i32) {
                (4, 7)
            } else {
                (1, 1)
            }
        });
        assert_eq!(batches[TOP].len(), 1);
        let wheels = &batches[WHEEL_MODEL];
        assert_eq!(wheels.len(), 3);
        assert!(v_len(v_sub(wheels[1].origin, tip)) < 1e-6);
        assert_eq!(wheels[1].light, LightCoords::new(4, 7).unwrap());
        assert!(
            v_len(v_sub(
                wheels[2].origin,
                body.local_to_world([3.5, 0.5, 2.125])
            )) < 1e-6
        );
        solid::set_drives(
            body.id,
            2,
            vec![DriveReading {
                stalled: true,
                ..drive
            }],
        );
        solid::client_tick();
        let stalled = solid::render_cutters(vessel).unwrap();
        assert!((stalled.wheels[1].spin.step - step * 0.7).abs() < 1e-6);
        snap.blocks.pop();
        solid::apply_snapshot(snap);
        assert!(solid::render_cutters(vessel).is_none());
        let fixed = solid::render_cutters(&solid::render_vessels(dim, 0.)[0]).unwrap();
        assert!(
            fixed
                .wheels
                .iter()
                .all(|w| w.head.is_none() && w.spin.phase == 0.)
        );
        assert_eq!(fixed.plates, vec![(0, false)]);
        solid::clear();
    }
}
