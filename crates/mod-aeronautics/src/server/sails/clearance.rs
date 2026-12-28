//! Check the new canvas at its current phase, not an entire swept disc.
//! Terrain lookups are bounded by the single placed block's rotated shape.
use super::*;
use crate::solid::{RotorTransform, rotor_point};
use aeronautics_physics::math::{quat_mul, quat_rotate, v_cross, v_dot};

const AXES: [Vec3; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
const EPS: f64 = 1e-6;

#[derive(Clone, Copy)]
struct Solid {
    center: Vec3,
    axes: [Vec3; 3],
    half: Vec3,
}

impl Solid {
    fn terrain(pos: Pos, shape: [f64; 6]) -> Self {
        Self {
            center: [0, 1, 2].map(|i| f64::from(pos[i]) + (shape[i] + shape[i + 3]) * 0.5),
            axes: AXES,
            half: [0, 1, 2].map(|i| (shape[i + 3] - shape[i]) * 0.5),
        }
    }

    fn world(mut self, body: &RigidContraption, rotor: Option<RotorTransform>) -> Self {
        self.center = body.local_to_world(rotor_point(rotor, self.center));
        let q = rotor.map_or(body.orientation, |(_, axis, angle)| {
            quat_mul(
                body.orientation,
                aeronautics_physics::aero::rotor_rotation(axis.map(f64::from), angle),
            )
        });
        self.axes = AXES.map(|axis| quat_rotate(q, axis));
        self
    }

    fn extent(&self, axis: Vec3) -> f64 {
        (0..3)
            .map(|i| self.half[i] * v_dot(axis, self.axes[i]).abs())
            .sum()
    }

    // All face normals and edge cross products. Surface contact is allowed,
    // including adjacent boxes on a tilted hull and coplanar canvas seams.
    fn overlaps(&self, other: Self) -> bool {
        let delta = v_sub(self.center, other.center);
        let separates = |axis: Vec3| {
            let length = v_len(axis);
            length > EPS
                && v_dot(delta, axis).abs() + EPS * length >= self.extent(axis) + other.extent(axis)
        };
        !self.axes.into_iter().chain(other.axes).any(separates)
            && !self
                .axes
                .into_iter()
                .any(|a| other.axes.into_iter().any(|b| separates(v_cross(a, b))))
    }
}

fn solids<'a>(
    cell: &'a BlockCell,
    body: &'a RigidContraption,
    rotor: Option<RotorTransform>,
) -> impl Iterator<Item = Solid> + 'a {
    // A dock's physical head is not a cargo block. Include the current stroke
    // here, before rotating the other vessel's boxes into world space.
    let piston = cell
        .dock
        .and_then(|d| crate::net::dock_bounds(cell.facing, d.step));
    let boxes = if piston.is_some() {
        &[][..]
    } else {
        cell.shape.as_deref().unwrap_or(&[[0., 0., 0., 1., 1., 1.]])
    };
    boxes
        .iter()
        .copied()
        .chain(piston)
        .map(move |b| Solid::terrain(cell.local, b.map(f64::from)).world(body, rotor))
}

fn candidate_rotor(body: &RigidContraption, cell: &BlockCell) -> Option<RotorTransform> {
    // A new sail can start a rotor on a bare plate or adjacent chassis. The
    // clicked block need not belong to the resulting set of moving cells.
    let grid = body
        .blocks
        .iter()
        .chain(std::iter::once(cell))
        .enumerate()
        .map(|(i, b)| (i, b.local, b.id.as_str(), b.facing));
    let (index, _) = aeronautics_physics::aero::sail_rotors(grid)
        .into_iter()
        .find(|(_, members)| members.contains(&body.blocks.len()))?;
    let socket = &body.blocks[index];
    let angle = body
        .rotor_angles
        .binary_search_by_key(&socket.local, |&(p, _)| p)
        .map_or(body.propeller_angle, |i| body.rotor_angles[i].1);
    Some(crate::solid::rotor_transform(
        socket.local,
        socket.facing.unit(),
        angle,
        body.gyro_axis(socket.local),
    ))
}

fn terrain(
    shapes: &[Solid],
    build: std::ops::Range<i32>,
    mut query: impl FnMut(Pos) -> Result<Vec<[f64; 6]>, Text>,
) -> Result<(), Text> {
    if shapes.is_empty() {
        return Ok(());
    }
    let mut lo = [i32::MAX; 3];
    let mut hi = [i32::MIN; 3];
    for shape in shapes {
        for i in 0..3 {
            let extent = shape.extent(AXES[i]);
            lo[i] = lo[i].min((shape.center[i] - extent + EPS).floor() as i32);
            hi[i] = hi[i].max((shape.center[i] + extent - EPS).floor() as i32);
        }
    }
    if !build.contains(&lo[1]) || !build.contains(&hi[1]) {
        return Err(error("unloaded"));
    }
    // A unit box spans at most three cells per axis, plus one below for
    // fences and walls. Reject malformed shapes before iterating the grid.
    if (0..3).any(|i| lo[i].abs_diff(hi[i]) > 2) {
        return Err(error("state"));
    }
    for x in lo[0]..=hi[0] {
        for z in lo[2]..=hi[2] {
            for y in lo[1].saturating_sub(1).max(build.start)..=hi[1] {
                let pos = [x, y, z];
                for b in query(pos)? {
                    if (0..3).all(|i| b[i] < b[i + 3])
                        && shapes.iter().any(|s| s.overlaps(Solid::terrain(pos, b)))
                    {
                        return Err(error("occupied"));
                    }
                }
            }
        }
    }
    Ok(())
}

pub(in crate::server) fn check<'a>(
    host: &dyn ServerHost,
    level: LevelRef,
    body: &RigidContraption,
    cell: &mut BlockCell,
    state: BlockState,
    others: impl Iterator<Item = &'a RigidContraption>,
) -> Result<Vec3, Text> {
    let rotor = candidate_rotor(body, cell);
    let point = body.local_to_world(rotor_point(rotor, cell.local.map(|n| f64::from(n) + 0.5)));
    let target = point.map(|v| v.floor() as i32);
    let (bottom, height) = level.height(host).ok_or_else(|| error("unloaded"))?;
    let build = bottom..bottom.saturating_add(height);
    let obstacle = |p: Pos| {
        if !build.contains(&p[1]) || !level.is_loaded(host, p) {
            return Err(error("unloaded"));
        }
        let block = level
            .block_state(host, p)
            .ok_or_else(|| error("unloaded"))?;
        let replaceable = host
            .block_states()
            .replaceable(block)
            .ok_or_else(|| error("unloaded"))?;
        Ok((!replaceable).then_some(block))
    };
    if obstacle(target)?.is_some() {
        return Err(error("occupied"));
    }
    let boxes = |s, p| {
        level
            .block_shape(host, s, p, mod_api::BlockShapeKind::Collision)
            .ok_or_else(|| error("unloaded"))
    };
    let shape: Vec<_> = boxes(state, target)?
        .into_iter()
        .filter(|b| (0..3).all(|i| b[i] < b[i + 3]))
        .map(|b| b.map(|n| n as f32))
        .collect();
    if shape != [[0., 0., 0., 1., 1., 1.]] {
        cell.shape = Some(shape);
    }
    let placed: Vec<_> = solids(cell, body, rotor).collect();
    terrain(&placed, build.clone(), |p| {
        if p == target {
            return Ok(Vec::new());
        }
        obstacle(p)?.map_or_else(|| Ok(Vec::new()), |state| boxes(state, p))
    })?;
    for other in others {
        let rotors = crate::interact::body_rotors(other);
        for (i, block) in other.blocks.iter().enumerate() {
            if solids(block, other, rotors.get(&i).copied())
                .any(|b| placed.iter().any(|s| s.overlaps(b)))
            {
                return Err(error("occupied"));
            }
        }
    }
    Ok(point)
}

#[cfg(test)]
mod tests {
    use super::*;
    const FULL: [f64; 6] = [0., 0., 0., 1., 1., 1.];

    #[test]
    fn angled_canvas_queries_real_edges_not_the_whole_rotor_disc() {
        let mut body = RigidContraption::from_blocks(
            1,
            [0., 64., 0.],
            vec![
                BlockCell::new([0; 3], "aeronautics:propeller_bearing", Facing::Up),
                BlockCell::new([0, 1, 0], "simulated:white_symmetric_sail", Facing::Up),
            ],
        );
        body.rotor_angles
            .push(([0; 3], std::f32::consts::FRAC_PI_4));
        let mut cell = BlockCell::new([1, 1, 0], "simulated:white_symmetric_sail", Facing::Up);
        cell.shape = Some(vec![[0., 0.375, 0., 1., 0.625, 1.]]);
        let rotor = candidate_rotor(&body, &cell).unwrap();
        let placed: Vec<_> = solids(&cell, &body, Some(rotor)).collect();
        assert_eq!(placed[0].center.map(|n| n.floor() as i32), [1, 65, -1]);
        let check = |pos, b| {
            terrain(&placed, -64..320, |p| {
                Ok(if p == pos { vec![b] } else { vec![] })
            })
        };
        assert!(check([1, 65, 0], FULL).is_err());
        assert!(check([1, 65, 0], [0., 0., 0., 1., 0.25, 1.]).is_ok());
        assert!(check([1, 64, 0], FULL).is_ok());
        assert!(check([1, 64, 0], [0., 0., 0., 1., 1.5, 1.]).is_err());
        assert!(check([-1, 65, 0], FULL).is_ok());
        assert!(terrain(&placed, -64..320, |_| Err(error("unloaded"))).is_err());
    }

    #[test]
    fn rotated_shapes_reject_empty_bounding_corners_and_cap_world_queries() {
        let mut cube = Solid::terrain([0, 0, 0], FULL);
        let q =
            aeronautics_physics::aero::rotor_rotation([0., 1., 0.], std::f32::consts::FRAC_PI_4);
        cube.axes = AXES.map(|a| quat_rotate(q, a));
        let mut calls = 0;
        terrain(&[cube], -64..320, |p| {
            calls += 1;
            Ok(if p == [1, 0, 1] { vec![FULL] } else { vec![] })
        })
        .unwrap();
        assert!((1..=36).contains(&calls));
        assert!(terrain(&[cube], 1..320, |_| unreachable!()).is_err());
        cube.half[0] = 999.;
        assert!(terrain(&[cube], -64..320, |_| unreachable!()).is_err());
    }
}
