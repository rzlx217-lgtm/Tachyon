//! Square tube carrying the two sides of the installed Simulated spring sprite.
use super::*;
use std::f64::consts::FRAC_PI_2;

#[derive(Clone, Copy)]
pub(super) struct Material {
    pub sprite: &'static str,
    pipeline: &'static str,
    width: f64,
    texels: f64,
}

impl Material {
    pub fn for_size(size: Size) -> Self {
        let (name, sprite, width, texels) = match size {
            Size::Small => (
                "tachyon_aeronautics:small_spring",
                "simulated:block/spring/small_spring",
                6.,
                16.,
            ),
            Size::Medium => (
                "tachyon_aeronautics:spring",
                "simulated:block/spring/spring",
                8.,
                16.,
            ),
            Size::Large => (
                "tachyon_aeronautics:large_spring",
                "simulated:block/spring/large_spring",
                10.,
                32.,
            ),
        };
        Self {
            sprite,
            pipeline: name,
            width,
            texels,
        }
    }

    pub fn id(self) -> Identifier {
        Identifier::parse(self.pipeline).expect("spring pipeline")
    }
}

pub(super) fn stress(distance: f64, shown: f64, desired: f64, tick: f64) -> u32 {
    let snap = aeronautics_physics::spring::snap_limit(desired);
    let threshold = (shown - 0.75) * 0.3 + snap * 0.7;
    let amount = if distance > threshold && snap > threshold {
        let pulse = 0.625 + 0.375 * (tick / 3.).sin();
        ((distance - threshold) / (snap - threshold)).min(1.) * 0.3 * pulse
    } else {
        0.
    };
    0x00eb3230 | (((amount * 255.) as u32) << 24)
}

#[derive(Clone, Copy)]
struct Frame {
    point: Vec3,
    axis: Vec3,
    up: Vec3,
    arc: f64,
}

impl Frame {
    // Shortest rotation between the two tangents. For a hairpin the old
    // radial vector is already perpendicular to the new axis.
    fn transport(self, point: Vec3, axis: Vec3) -> Self {
        let axis = if v_len_sq(axis) < 0.5 {
            self.axis
        } else {
            axis
        };
        let cosine = v_dot(self.axis, axis);
        let up = if cosine > -0.999999 {
            v_sub(
                self.up,
                v_scale(v_add(self.axis, axis), v_dot(self.up, axis) / (1. + cosine)),
            )
        } else {
            self.up
        };
        Self {
            point,
            axis,
            up: v_norm(v_sub(up, v_scale(axis, v_dot(axis, up)))),
            arc: self.arc + v_len(v_sub(point, self.point)),
        }
    }

    fn corners(self, angle: f64, radius: f64) -> [Vec3; 4] {
        let (sin, cos) = angle.sin_cos();
        let up = v_scale(
            v_add(
                v_scale(self.up, cos),
                v_scale(v_cross(self.axis, self.up), sin),
            ),
            radius,
        );
        let left = v_cross(up, self.axis);
        [
            v_sub(left, up),
            v_scale(v_add(left, up), -1.),
            v_sub(up, left),
            v_add(left, up),
        ]
        .map(|p| v_add(self.point, p))
    }
}

pub(super) fn build(
    out: &mut Vec<PipelineQuad>,
    [a, b]: [Mount; 2],
    material: Material,
    length: f64,
    camera: Vec3,
    color: u32,
) {
    let (p, q) = (a.eye(), b.eye());
    let distance = v_len(v_sub(p, q));
    if !(1e-5..=64.).contains(&distance) || !(1.0..=9.).contains(&length) {
        return;
    }
    let arm = distance / 5. + 0.25;
    let c = v_add(p, v_scale(a.normal, arm));
    let d = v_add(q, v_scale(b.normal, arm));
    let steps = (distance.ceil() as usize).clamp(5, 8);
    let mut frames = [Frame {
        point: p,
        axis: a.normal,
        up: a.right,
        arc: 0.,
    }; 9];
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let lerp = |x, y| v_add(x, v_scale(v_sub(y, x), t));
        let mid = lerp(c, d);
        let u = lerp(lerp(p, c), mid);
        let v = lerp(mid, lerp(d, q));
        frames[i] = frames[i - 1].transport(lerp(u, v), v_norm(v_sub(v, u)));
    }
    let end = frames[steps];
    // Each mount is symmetric under quarter turns. Spread only the remaining
    // roll error along the cable so the square ends sit flush on both plates.
    let roll = v_dot(v_cross(end.up, b.right), end.axis).atan2(v_dot(end.up, b.right));
    let twist = roll - (roll / FRAC_PI_2).round() * FRAC_PI_2;
    let radius = material.width / 32.;
    let width = (material.width / material.texels) as f32;
    let repeat = (length - 0.75) * 16. / (end.arc * material.texels);
    let mut start = frames[0].corners(0., radius);
    let mut v0 = 0.;
    for i in 1..=steps {
        let finish = frames[i].corners(twist * i as f64 / steps as f64, radius);
        let v1 = (frames[i].arc * repeat) as f32;
        for j in 0..4 {
            let k = (j + 1) % 4;
            let corners = [start[j], finish[j], finish[k], start[k]];
            // PipelineQuad is already two-sided. Select the inner half of the
            // sprite for surfaces seen through the front winding, only once.
            let center = v_scale(v_add(frames[i - 1].point, frames[i].point), 0.5);
            let surface = v_scale(
                v_add(v_add(start[j], start[k]), v_add(finish[j], finish[k])),
                0.25,
            );
            let inside = v_dot(v_sub(surface, center), v_sub(camera, surface)) < 0.;
            let uv = if inside {
                [
                    [2. * width, -v0],
                    [2. * width, -v1],
                    [width, -v1],
                    [width, -v0],
                ]
            } else {
                [[0., v0], [0., v1], [width, v1], [width, v0]]
            };
            out.push(PipelineQuad::new(corners, uv, color));
        }
        start = finish;
        v0 = v1;
    }
    // Transparent holes expose the opposite wall. Draw far surfaces first.
    let depth = |quad: &PipelineQuad| {
        v_len_sq(v_sub(
            v_scale(v_add(quad.corners[0], quad.corners[2]), 0.5),
            camera,
        ))
    };
    out.sort_by(|a, b| depth(b).total_cmp(&depth(a)));
}
