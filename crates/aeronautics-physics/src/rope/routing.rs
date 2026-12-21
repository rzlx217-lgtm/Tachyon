//! Shortest taut spans around static collision boxes. The free coordinate
//! along a supporting edge can slide. Only the socket spans carry load.
use crate::math::{Vec3, v_add, v_dot, v_len, v_len_sq, v_scale, v_sub};

pub const MAX_GUIDES: usize = 8;
const CLEARANCE: f64 = 2. / 16.;

pub fn distance(mut a: Vec3, guides: &[Vec3], b: Vec3) -> f64 {
    let mut length = 0.;
    for &p in guides {
        length += v_len(v_sub(p, a));
        a = p;
    }
    length + v_len(v_sub(b, a))
}

/// Leave the holder's own cell before probing world collision. The actual
/// socket, including its inset, is still used for lengths and torque.
pub fn outside_cell(from: Vec3, to: Vec3, cell: [i32; 3]) -> Vec3 {
    let delta = v_sub(to, from);
    let mut exit: f64 = 1.;
    for i in 0..3 {
        let min = f64::from(cell[i]);
        if from[i] < min || from[i] > min + 1. {
            return from;
        }
        if delta[i] != 0. {
            let boundary = if delta[i] > 0. { min + 1. } else { min };
            exit = exit.min((boundary - from[i]) / delta[i]);
        }
    }
    v_add(from, v_scale(delta, (exit + 1e-6).min(1.)))
}

// Select the one edge shared by the entry and exit sides, or the two
// successive edges of a face when the line crosses opposite sides.
fn detour(a: Vec3, b: Vec3, bounds: [f64; 6], old: &[Vec3]) -> Option<(Vec3, Vec3)> {
    let lo = [0, 1, 2].map(|i| bounds[i] - CLEARANCE);
    let hi = [0, 1, 2].map(|i| bounds[i + 3] + CLEARANCE);
    let edge = |p: Vec3, i: usize| {
        if p[i] <= lo[i] {
            Some(lo[i])
        } else if p[i] >= hi[i] {
            Some(hi[i])
        } else {
            None
        }
    };
    let mut best = None;
    let mut cost = f64::INFINITY;
    let mut wrapped = false;
    for i in 0..3 {
        let Some(near) = edge(a, i) else { continue };
        for j in [1, 0, 2] {
            if i == j {
                continue;
            }
            let k = 3 - i - j;
            for side in [hi[j], lo[j]] {
                let far = if edge(b, j) == Some(side) {
                    near
                } else if let Some(far) = edge(b, i).filter(|&x| x != near) {
                    far
                } else {
                    continue;
                };
                let mut p = [0.; 3];
                p[i] = near;
                p[j] = side;
                let mut q = p;
                q[i] = far;
                // Unfold the faces into a plane. The taut line advances
                // along the edge in proportion to distance across the plane.
                let left = (a[i] - near).hypot(a[j] - side);
                let right = (b[i] - far).hypot(b[j] - side);
                let span = left + (near - far).abs() + right;
                if span < 1e-9 {
                    continue;
                }
                let at = |t: f64| {
                    let x = a[k] + (b[k] - a[k]) * (t / span);
                    ((x * 64.).round() / 64.).clamp(lo[k], hi[k])
                };
                p[k] = at(left);
                q[k] = if far == near { p[k] } else { at(span - right) };
                // Prefer the existing side under tiny motions near the
                // midplane instead of flipping from one face to another.
                let retained = old.iter().any(|r| v_len_sq(v_sub(*r, p)) < 0.0625);
                let score = distance(a, &[p, q], b) - if retained { 0.125 } else { 0. };
                // Once draped across a face, moving both ends down must
                // not teleport the rope through the block to its underside.
                let on_face = near != far
                    && old.windows(2).any(|pair| {
                        pair[0][i] == near
                            && pair[1][i] == far
                            && pair[0][j] == side
                            && pair[1][j] == side
                    });
                if (on_face && !wrapped) || (on_face == wrapped && score < cost - 1e-9) {
                    wrapped = on_face;
                    cost = score;
                    best = Some((p, q));
                }
            }
        }
    }
    best
}

/// Recheck the direct span first, so removing a support or lifting the
/// load clear releases the bend immediately. Never publish a partial path
/// if a dense obstruction exhausts the bounded collision queries.
pub fn route(
    a: Vec3,
    b: Vec3,
    old: &[Vec3],
    mut hit: impl FnMut(Vec3, Vec3) -> Option<[f64; 6]>,
) -> Vec<Vec3> {
    let mut guides = Vec::new();
    let mut from = a;
    let mut i = 0;
    while i <= guides.len() {
        let to = guides.get(i).copied().unwrap_or(b);
        let obstacle = hit(from, to).or_else(|| {
            // After both ends descend below a beam the direct ray misses.
            // Test the area swept by straightening the previous wrap. A
            // removed beam, or a line lifted clear of it, gives no contact.
            if !guides.is_empty() || old.len() < 2 {
                return None;
            }
            let axis = v_sub(b, a);
            old.windows(2).find_map(|pair| {
                let middle = v_scale(v_add(pair[0], pair[1]), 0.5);
                let t = v_dot(v_sub(middle, a), axis) / v_len_sq(axis).max(1e-12);
                if !(0.0..1.0).contains(&t) {
                    return None;
                }
                let bounds = hit(middle, v_add(a, v_scale(axis, t)))?;
                // Only retain a contact on this face, never snag a new
                // obstacle that merely appeared between the two paths.
                (0..3)
                    .any(|i| {
                        pair[0][i] == pair[1][i]
                            && (middle[i] == bounds[i] - CLEARANCE
                                || middle[i] == bounds[i + 3] + CLEARANCE)
                    })
                    .then_some(bounds)
            })
        });
        if let Some(bounds) = obstacle {
            let Some((p, q)) = detour(from, to, bounds, old) else {
                return Vec::new();
            };
            if guides.len() + 1 + usize::from(p != q) > MAX_GUIDES
                || v_len_sq(v_sub(from, p)) < 1e-10
                || v_len_sq(v_sub(to, q)) < 1e-10
            {
                return Vec::new();
            }
            guides.insert(i, p);
            if q != p {
                guides.insert(i + 1, q);
            }
        } else {
            from = to;
            i += 1;
        }
    }
    // Adjacent blocks on the same flat support need only the outer edges.
    let mut index = 1;
    while index + 1 < guides.len() {
        let left = v_sub(guides[index], guides[index - 1]);
        let right = v_sub(guides[index + 1], guides[index]);
        if v_dot(left, right) >= v_len(left) * v_len(right) - 1e-10 {
            guides.remove(index);
        } else {
            index += 1;
        }
    }
    guides
}

#[cfg(test)]
mod tests {
    use super::*;

    // Segment/slab intersection independent of the routing algorithm.
    fn cast(a: Vec3, b: Vec3, boxes: &[[f64; 6]]) -> Option<[f64; 6]> {
        boxes
            .iter()
            .filter_map(|bounds| {
                let (mut enter, mut exit) = (0_f64, 1_f64);
                for i in 0..3 {
                    let d = b[i] - a[i];
                    if d == 0. {
                        if a[i] < bounds[i] || a[i] > bounds[i + 3] {
                            return None;
                        }
                    } else {
                        let t = (bounds[i] - a[i]) / d;
                        let u = (bounds[i + 3] - a[i]) / d;
                        enter = enter.max(t.min(u));
                        exit = exit.min(t.max(u));
                    }
                }
                (enter < exit).then_some((enter, *bounds))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    }

    #[test]
    fn a_draped_rope_stays_on_top_when_both_loads_drop_below_the_beam() {
        let cast = |a, b| cast(a, b, &[[0., 0., 0., 1., 1., 1.]]);
        let ends = |y, old: &[Vec3]| route([-1., y, 0.5], [2., y, 0.5], old, cast);
        let mut path = ends(0.7, &[]);
        for y in [0.3, -0.1, -1., -4.] {
            path = ends(y, &path);
            assert_eq!(path, [[-0.125, 1.125, 0.5], [1.125, 1.125, 0.5]]);
        }
        assert!(ends(2., &path).is_empty());
    }

    #[test]
    fn adjacent_boxes_and_diagonal_corners_leave_all_spans_outside_solid_blocks() {
        let boxes = [[0., 0., 0., 1., 1., 1.], [1., 0., 0., 2., 1., 1.]];
        let check = |a, b| {
            let path = route(a, b, &[], |p, q| cast(p, q, &boxes));
            let mut start = a;
            for &end in path.iter().chain([&b]) {
                assert!(
                    cast(start, end, &boxes).is_none(),
                    "{start:?} to {end:?} via {path:?}"
                );
                start = end;
            }
            path
        };
        assert_eq!(
            check([-1., 0.6, 0.5], [3., 0.6, 0.5]),
            [[-0.125, 1.125, 0.5], [2.125, 1.125, 0.5]]
        );
        assert_eq!(check([-1., 0.5, 0.7], [0.75, 0.5, 1.2]).len(), 1);
    }

    #[test]
    fn rope_slides_over_a_slab_and_releases_when_the_span_clears() {
        let a = [-2., 0.4, 0.25];
        let b = [3., 0.4, 0.75];
        let hit = |p: Vec3, q: Vec3| {
            (p[0] < 0. && q[0] > 1. && p[1] < 0.5).then_some([0., 0., 0., 1., 0.5, 1.])
        };
        let path = route(a, b, &[], hit);
        assert_eq!(path.len(), 2);
        assert_eq!((path[0][0], path[1][0]), (-0.125, 1.125));
        assert_eq!((path[0][1], path[1][1]), (0.625, 0.625));
        assert!(path[0][2] < path[1][2] && (path[0][2] + path[1][2] - 1.).abs() < 1e-9);
        assert!(distance(a, &path, b) > v_len(v_sub(b, a)));
        assert!(route(a, b, &path, |_, _| None).is_empty());
    }

    #[test]
    fn moving_hulls_are_pulled_along_their_own_spans_with_equal_tension() {
        use crate::{
            BlockCell, Facing, RigidContraption,
            rope::{CableStep, Point, guided_tension},
        };
        let boat = |id, x| {
            RigidContraption::from_blocks(
                id,
                [x, 0., 0.],
                vec![BlockCell::new([0; 3], "minecraft:stone", Facing::Up)],
            )
        };
        let mut a = boat(1, 0.);
        let b = boat(2, 4.);
        let guides = [[0.5, 3.5, 0.5], [4.5, 3.5, 0.5]];
        let pulls = |a: &RigidContraption, length| {
            guided_tension(
                [
                    Point::new(Some(a), [0.5; 3]),
                    Point::new(Some(&b), [0.5; 3]),
                ],
                Some(guides),
                length - 4.,
                0.,
                0.05,
                &mut CableStep::new(0.05),
            )
        };
        let [left, right] = pulls(&a, 9.5);
        // 0.5 blocks of stretch, recovered at 20% in one tick, shared equally.
        assert_eq!(left.linear, [0., a.mass.total_mass, 0.]);
        assert_eq!(right.linear, left.linear);
        a.velocity[1] = 2.;
        assert_eq!(pulls(&a, 9.5)[0].linear, [0.; 3]);
        assert_eq!(pulls(&a, 11.)[1].linear, [0.; 3]);
    }
}
