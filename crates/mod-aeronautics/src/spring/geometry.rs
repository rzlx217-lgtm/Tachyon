//! Bend a helical winding along the two outward mounting normals. The close-up
//! path uses a world-width metal strip. Distant coils share the line budget.
use super::*;
use std::f64::consts::TAU;

pub(super) enum Ink {
    Preview(u32),
    Metal(u32),
}

pub(super) struct Mesh {
    camera: Vec3,
    line_limit: usize,
    quad_limit: usize,
    pub(super) lines: Vec<WorldLine>,
    pub(super) quads: Vec<WorldQuad>,
}

pub(super) fn perpendicular(axis: Vec3) -> Vec3 {
    let reference = if axis[1].abs() > 0.95 {
        [1., 0., 0.]
    } else {
        [0., 1., 0.]
    };
    v_norm(v_cross(reference, axis))
}

fn lerp(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    v_add(a, v_scale(v_sub(b, a), t))
}

fn winding([a, b]: [Mount; 2], radius: f64, turns: f64, steps: usize) -> Vec<Vec3> {
    let (p, q) = (a.eye(), b.eye());
    let arm = (v_len(v_sub(p, q)) / 5. + 0.25).min(2.5);
    let c = v_add(p, v_scale(a.normal, arm));
    let d = v_add(q, v_scale(b.normal, arm));
    let mut points = Vec::with_capacity(steps + 1);
    points.push(p);
    let mut right = a.right;
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        let mid = lerp(c, d, t);
        let u = lerp(lerp(p, c, t), mid, t);
        let v = lerp(mid, lerp(d, q, t), t);
        let tangent = v_norm(v_sub(v, u));
        // Transport the radial frame through vertical tangents without a roll jump.
        right = v_norm(v_sub(right, v_scale(tangent, v_dot(tangent, right))));
        if v_len_sq(right) < 0.5 {
            right = perpendicular(tangent);
        }
        let (sin, cos) = (TAU * turns * t).sin_cos();
        let radial = v_add(v_scale(right, cos), v_scale(v_cross(tangent, right), sin));
        let taper = (turns * t.min(1. - t) * 2.).min(1.);
        points.push(v_add(lerp(u, v, t), v_scale(radial, radius * taper)));
    }
    points.push(q);
    points
}

impl Mesh {
    pub(super) fn new(camera: Vec3, line_limit: usize, quad_limit: usize) -> Self {
        Self {
            camera,
            line_limit,
            quad_limit,
            lines: Vec::new(),
            quads: Vec::new(),
        }
    }

    pub(super) fn line(&mut self, a: Vec3, b: Vec3, color: u32, width: f32) {
        if self.lines.len() < self.line_limit && v_len_sq(v_sub(b, a)) > 1e-12 {
            self.lines
                .push(WorldLine::new(a, b, color, width, WorldDepth::Tested));
        }
    }

    pub(super) fn marker(&mut self, mount: Mount, color: u32) {
        if self.line_limit - self.lines.len() < 8 {
            return;
        }
        let right = mount.right;
        let up = v_cross(mount.normal, right);
        let face = v_sub(mount.center, v_scale(mount.normal, 0.485));
        let corners = [[-1., -1.], [-1., 1.], [1., 1.], [1., -1.]]
            .map(|[x, y]| v_add(face, v_add(v_scale(right, x * 0.26), v_scale(up, y * 0.26))));
        for i in 0..4 {
            self.line(corners[i], corners[(i + 1) % 4], color, 2.5);
            self.line(corners[i], mount.eye(), color, 1.5);
        }
    }

    // Ordinary strips are queued until the end of the pass. A successful
    // immediate pipeline submission must leave capacity for those strips.
    pub(super) fn reserve_textured(&mut self, count: usize, submit: impl FnOnce() -> bool) -> bool {
        if self.quad_limit - self.quads.len() < count || !submit() {
            return false;
        }
        self.quad_limit -= count;
        true
    }

    pub(super) fn coil(&mut self, ends: [Mount; 2], size: Size, length: f64, style: Ink) {
        let [a, b] = ends;
        let distance = v_len(v_sub(b.eye(), a.eye()));
        let near = v_len_sq(v_sub(a.eye(), self.camera)).min(v_len_sq(v_sub(b.eye(), self.camera)));
        if !(1e-5..=64.).contains(&distance) || !near.is_finite() || near > 96. * 96. {
            return;
        }
        let radius = match size {
            Size::Small => 3. / 16.,
            Size::Medium => 4. / 16.,
            Size::Large => 5. / 16.,
        };
        let turns = (length * 2.).max(3.);
        let steps = (turns * if near < 24. * 24. { 12. } else { 6. }).ceil() as usize;
        let preview = matches!(style, Ink::Preview(_));
        let strip = !preview && near < 24. * 24. && self.quad_limit - self.quads.len() >= steps;
        let ink = match style {
            Ink::Preview(color) => color,
            Ink::Metal(stress) => {
                let alpha = stress >> 24;
                let blend = |shift: u32| {
                    let base = (0xb6c5ceu32 >> shift) & 255;
                    let red = (stress >> shift) & 255;
                    ((base * (255 - alpha) + red * alpha) / 255) << shift
                };
                0xff000000 | blend(16) | blend(8) | blend(0)
            }
        };
        let steps = if strip {
            steps
        } else {
            steps.min(self.line_limit - self.lines.len())
        };
        if (steps as f64) < 4. * turns {
            self.line(a.eye(), b.eye(), ink, 1.5);
            return;
        }
        let points = winding(ends, radius, turns, steps);
        if !strip {
            for pair in points.windows(2) {
                self.line(pair[0], pair[1], ink, if preview { 2.0 } else { 1.5 });
            }
            return;
        }
        let mut previous: Option<[Vec3; 2]> = None;
        let mut side = [0.; 3];
        for (i, &point) in points.iter().enumerate() {
            let tangent = v_norm(v_sub(
                points[(i + 1).min(steps)],
                points[i.saturating_sub(1)],
            ));
            let mut across = v_norm(v_cross(tangent, v_sub(self.camera, point)));
            if v_len_sq(across) < 0.5 {
                across = perpendicular(tangent);
            }
            if v_dot(side, across) < 0. {
                across = v_scale(across, -1.);
            }
            side = v_scale(across, radius * 0.16);
            let edge = [v_sub(point, side), v_add(point, side)];
            if let Some([left, right]) = previous {
                let light = 1.0 - 0.38 * tangent[1].abs();
                let channel =
                    |shift: u32| ((((ink >> shift) & 255) as f64 * light) as u32) << shift;
                let color = 0xff000000 | channel(16) | channel(8) | channel(0);
                self.quads.push(WorldQuad::new(
                    [left, right, edge[1], edge[0]],
                    color,
                    WorldDepth::Tested,
                ));
            }
            previous = Some(edge);
        }
    }
}
