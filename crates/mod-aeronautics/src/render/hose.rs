//! Settled Aviate hoses. The same curve drives both the ribbed models and
//! the line fallback. Its down direction belongs to the endpoints' grid.
use crate::{hose_visual, solid};
use aeronautics_physics::math::{
    quat_rotate, v_add, v_cross, v_dot, v_len, v_len_sq, v_norm, v_scale, v_sub,
};
use aeronautics_physics::{Facing, Quat, Vec3};
use mod_api::{
    ClientHost, LightCoords, LightLayer, ModelInstance, SubmitCustomGeometryEvent, WorldDepth,
    WorldLine,
};
use std::sync::PoisonError;
mod preview;

// render.rs registers and resolves this whole list on each model bake.
pub(super) const MODELS: [&str; 3] = [
    "create_aviate:block/hose/segment",
    "create_aviate:block/hose/segment_black",
    "create_aviate:block/hose/segment_flow",
];

// HoseGeometry.transformLocal rotates around the center of the hook. A
// virtual wire hook faces outwards, a hose_hook's facing names its support.
fn hook(face: Facing, port: u8, support: bool) -> Vec3 {
    let y = if support { 0.280625 } else { -0.280625 };
    let z = if port == 0 { -0.15625 } else { 0.15625 };
    let offset = match face {
        Facing::Up => [0., y, if support { -z } else { z }],
        Facing::Down => [0., -y, if support { z } else { -z }],
        Facing::North => [z, 0., -y],
        Facing::South => [z, 0., y],
        Facing::East => [y, 0., z],
        Facing::West => [-y, 0., z],
    };
    v_add([0.5; 3], offset)
}

fn anchor(end: &hose_visual::Endpoint) -> Option<Vec3> {
    use Facing::*;
    let face = end.facing;
    let offset = match end.id.strip_prefix("create_aviate:")? {
        "wire_hook" => hook(face, end.port, false),
        "hose_hook" => hook(face, end.port, true),
        // RadiatorBlock.portAnchor is authored facing south.
        "radiator" => match face {
            South => [0.784375, 0.15625, 0.6125],
            North => [0.215625, 0.15625, 0.3875],
            East => [0.6125, 0.15625, 0.215625],
            West => [0.3875, 0.15625, 0.784375],
            Up | Down => return None,
        },
        engine => {
            // EngineModelTable.COOLANT for the fixed meshes selected by
            // aviate_port/assets.rs. Port 7 differs from the fuel inlet.
            let (y, z) = match engine {
                "inline_engine" => (0.21875, 0.96875),
                "boxer_engine" => (0.5625, 0.96875),
                "a_bank_engine" | "v_bank_engine" => (0.5625, 1.015625),
                "radial_engine" | "rotary_engine" => (0.25, 0.8125),
                "large_radial_engine" => (0.78125, 0.765625),
                _ => return None,
            };
            match face {
                North => [0.5, y, z],
                South => [0.5, y, 1. - z],
                East => [1. - z, y, 0.5],
                West => [z, y, 0.5],
                Up => [0.5, 1. - z, y],
                Down => [0.5, z, 1. - y],
            }
        }
    };
    Some(v_add(end.pos.map(f64::from), offset))
}

struct Curve {
    start: Vec3,
    delta: Vec3,
    sag: Vec3,
    side: Vec3,
    segments: usize,
    flowing: Option<u8>,
}

impl Curve {
    fn new(start: Vec3, end: Vec3) -> Option<Self> {
        let delta = v_sub(end, start);
        let length = v_len(delta);
        // A 32-block link may extend past 32 between the two actual ports.
        if !(0.0001..=34.).contains(&length) {
            return None;
        }
        // One normal to the sag plane keeps the same roll along the hose.
        let side = if delta[0] == 0. && delta[2] == 0. {
            [0., 0., 1.]
        } else {
            v_norm([-delta[2], 0., delta[0]])
        };
        Some(Self {
            start,
            delta,
            side,
            sag: [0., -(length * 0.12).min(2.), 0.],
            segments: (length * 8.).ceil().clamp(2., 256.) as usize,
            flowing: None,
        })
    }

    fn place(&mut self, origin: Vec3, orientation: Quat, center: Vec3) {
        self.start = solid::to_world(origin, orientation, center, self.start);
        self.delta = quat_rotate(orientation, self.delta);
        self.sag = quat_rotate(orientation, self.sag);
        self.side = quat_rotate(orientation, self.side);
    }

    fn point(&self, t: f64) -> Vec3 {
        v_add(
            self.start,
            v_add(v_scale(self.delta, t), v_scale(self.sag, 4. * t * (1. - t))),
        )
    }

    // Distance to the entire chord, padded for sag and hose thickness.
    // The draw context performs per-instance frustum rejection.
    fn distance_sq(&self, camera: Vec3) -> Option<f64> {
        let eye = v_sub(camera, self.start);
        let t = (v_dot(eye, self.delta) / v_len_sq(self.delta)).clamp(0., 1.);
        let d = v_len_sq(v_sub(eye, v_scale(self.delta, t)));
        (d <= (128.1 + v_len(self.sag)).powi(2)).then_some(d)
    }

    fn pieces(&self, count: usize) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        (1..=count).scan(self.start, move |a, i| {
            let b = self.point(i as f64 / count as f64);
            Some((std::mem::replace(a, b), b))
        })
    }

    // HoseConnectorRenderer.flowGlow has a 1.6-block period and travels
    // 0.065 blocks/tick. The opaque model draws the bright core of each
    // pulse. Clip it at both ports and wrap sooner on short connections.
    fn pulses(&self, time: f64, mut emit: impl FnMut(Vec3, Vec3)) {
        if self.flowing.is_none() {
            return;
        }
        let length = v_len(self.delta);
        let period = length.min(1.6);
        let half = period * 0.1;
        let mut center = (time * 0.065).rem_euclid(period) - period;
        while center - half < length {
            let lo = (center - half).max(0.);
            let hi = (center + half).min(length);
            if hi - lo > 0.0001 {
                emit(self.point(lo / length), self.point(hi / length));
            }
            center += period;
        }
    }

    fn lines(&self, out: &mut Vec<WorldLine>, limit: usize) {
        // Resample the whole curve when short of lines. Never lose the far end.
        let count = self.segments.min(16).min(limit.saturating_sub(out.len()));
        out.extend(
            self.pieces(count)
                .map(|(a, b)| WorldLine::new(a, b, 0xff38383b, 3., WorldDepth::Tested)),
        );
    }
}

/// The beta tints each pulse with the average colour of the fluid's still
/// texture. These are those averages, water and the antifreezes by their tint.
fn glow(fluid: u8) -> u32 {
    match fluid {
        1 => 0xff3f76e4,
        2 => 0xff58e678,
        3 => 0xff44e9e7,
        4 => 0xff7f7b7a,
        5 => 0xfffdf08f,
        _ => 0xffb4f4ff,
    }
}

// The model spans 0..2/16 along +X. Its end-face centers are (0,1,1)
// and (2,1,1) in pixels. Only the longitudinal axis stretches.
fn segment(a: Vec3, b: Vec3, side: Vec3, light: LightCoords) -> ModelInstance {
    let x = v_scale(v_sub(b, a), 8.);
    let y = v_norm(v_cross(side, x));
    let mut copy = ModelInstance::at(a, u32::MAX);
    copy.light = light;
    for (i, row) in copy.transform.chunks_exact_mut(4).enumerate() {
        row.copy_from_slice(&[
            x[i] as f32,
            y[i] as f32,
            side[i] as f32,
            (-(y[i] + side[i]) / 16.) as f32,
        ]);
    }
    copy
}

fn visible(
    span: &hose_visual::Span,
    vessels: &[solid::RenderVessel],
    camera: Vec3,
) -> Option<(f64, Curve)> {
    let mut curve = Curve::new(anchor(&span.ends[0])?, anchor(&span.ends[1])?)?;
    // hose_visual always supplies the output first.
    curve.flowing = span.flowing;
    if let Some(index) = span.vessel {
        let v = vessels.get(index)?;
        curve.place(
            solid::render_origin(v.id, v.position),
            v.orientation,
            v.center_of_mass,
        );
    }
    Some((curve.distance_sq(camera)?, curve))
}

// Reserve only whole curves in nearest-first order. If both materials fail,
// the same order also gives the nearest links first use of the line budget.
fn model_count(curves: &[(f64, Curve)], mut room: usize) -> usize {
    for (i, (_, curve)) in curves.iter().enumerate() {
        if curve.segments > room {
            return i;
        }
        room -= curve.segments;
    }
    curves.len()
}

fn submit_stripes(mut submit: impl FnMut(usize, usize) -> bool) -> bool {
    match (submit(0, 0), submit(1, 1)) {
        (true, true) => true,
        (true, false) => submit(0, 1),
        (false, true) => submit(1, 0),
        (false, false) => false,
    }
}

pub(super) fn draw(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
    vessels: &[solid::RenderVessel],
) {
    let spans = hose_visual::spans(host, vessels);
    preview::draw(host, event, vessels, &spans);
    if spans.is_empty() {
        return;
    }
    let models = {
        let map = super::MODELS.lock().unwrap_or_else(PoisonError::into_inner);
        MODELS.map(|id| map.get(id).copied())
    };
    let usage = event.draw.usage();
    let room = if models[..2].iter().any(Option::is_some) {
        usage
            .instances_capacity
            .saturating_sub(usage.instances_used) as usize
    } else {
        0
    };
    let limit = usage.line_capacity.saturating_sub(usage.lines) as usize;
    if room < 2 && limit == 0 {
        return;
    }
    let mut curves: Vec<_> = spans
        .iter()
        .filter_map(|s| visible(s, vessels, event.view.camera))
        .collect();
    curves.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let level = host.level(host.dimension());
    let mut batches = [Vec::new(), Vec::new()];
    let mut modeled = model_count(&curves, room);
    for (_, curve) in &curves[..modeled] {
        let mut sample = None;
        for (i, (a, b)) in curve.pieces(curve.segments).enumerate() {
            let pos = v_scale(v_add(a, b), 0.5).map(|n| n.floor() as i32);
            let light = match sample {
                Some((last, light)) if last == pos => light,
                _ => {
                    let read = |layer| {
                        level
                            .and_then(|l| l.brightness(host, layer, pos))
                            .map(|v| v.clamp(0, 15) as u8)
                    };
                    let light = read(LightLayer::Block)
                        .zip(read(LightLayer::Sky))
                        .and_then(|(b, s)| LightCoords::new(b, s))
                        .unwrap_or(LightCoords::FULL_BRIGHT);
                    sample = Some((pos, light));
                    light
                }
            };
            batches[i % 2].push(segment(a, b, curve.side, light));
        }
    }
    // Each submission is atomic. A missing or refused stripe can use the
    // other material without redrawing any already accepted segments.
    if modeled > 0
        && !submit_stripes(|model, stripe| {
            models[model]
                .is_some_and(|m| event.draw.draw_model_instances(m, &batches[stripe]).is_ok())
        })
    {
        modeled = 0;
    }
    let mut lines = Vec::new();
    let mut drawn = modeled;
    for (_, curve) in &curves[modeled..] {
        if lines.len() == limit {
            break;
        }
        curve.lines(&mut lines, limit);
        drawn += 1;
    }
    if !lines.is_empty() && event.draw.lines(&lines).is_err() {
        drawn = modeled;
    }
    if curves[..drawn]
        .iter()
        .any(|(_, curve)| curve.flowing.is_some())
    {
        draw_flow(event, &curves[..drawn], modeled, models[2]);
    }
}

fn draw_flow(
    event: &mut SubmitCustomGeometryEvent<'_>,
    curves: &[(f64, Curve)],
    modeled: usize,
    model: Option<mod_api::ModelRef>,
) {
    // Only spend what remains after all hose bodies have been submitted.
    let usage = event.draw.usage();
    let limit = usage.line_capacity.saturating_sub(usage.lines) as usize;
    let room = usage
        .instances_capacity
        .saturating_sub(usage.instances_used) as usize;
    let time = event.view.game_time as f64 + f64::from(event.view.partial_tick);
    let mut copies = Vec::new();
    let mut lines = Vec::new();
    let mut fallback = Vec::new();
    for (i, (_, curve)) in curves.iter().enumerate() {
        let colour = glow(curve.flowing.unwrap_or_default());
        curve.pulses(time, |a, b| {
            let use_model = i < modeled && model.is_some() && copies.len() < room;
            if use_model {
                let mut copy = segment(a, b, curve.side, LightCoords::FULL_BRIGHT);
                copy.tint = colour;
                copies.push(copy);
            }
            let out = if use_model { &mut fallback } else { &mut lines };
            if out.len() >= limit {
                return;
            }
            // A centerline is hidden inside an opaque hose. Lift the fallback
            // just above its camera-facing surface, keeping world depth tests.
            let lift = if i < modeled {
                let axis = v_norm(v_sub(b, a));
                let eye = v_sub(event.view.camera, a);
                v_scale(v_norm(v_sub(eye, v_scale(axis, v_dot(eye, axis)))), 0.1)
            } else {
                [0.; 3]
            };
            out.push(WorldLine::new(
                v_add(a, lift),
                v_add(b, lift),
                colour,
                4.,
                WorldDepth::Tested,
            ));
        });
    }
    if let Some(model) = model
        && !copies.is_empty()
        && event.draw.draw_model_instances(model, &copies).is_err()
    {
        fallback.extend(lines.into_iter().take(limit - fallback.len()));
        lines = fallback;
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) {
        assert!(v_len_sq(v_sub(a, b)) < 1e-12, "{a:?} != {b:?}");
    }

    #[test]
    fn ports_follow_their_hosts_and_missing_vessels_never_draw_on_ground() {
        let mut span = hose_visual::Span {
            ends: [
                hose_visual::Endpoint {
                    pos: [1, 2, 3],
                    facing: Facing::East,
                    id: "create_aviate:radiator".into(),
                    port: 1,
                },
                hose_visual::Endpoint {
                    pos: [6, 2, 3],
                    facing: Facing::West,
                    id: "create_aviate:inline_engine".into(),
                    port: 7,
                },
            ],
            vessel: None,
            flowing: None,
        };
        let (_, curve) = visible(&span, &[], [0.; 3]).unwrap();
        near(curve.start, [1.6125, 2.15625, 3.215625]);
        near(curve.point(1.), [6.96875, 2.21875, 3.5]);
        curve.pulses(4., |_, _| panic!("inactive span drew flow"));
        span.flowing = Some(1);
        let (_, active) = visible(&span, &[], [0.; 3]).unwrap();
        let mut bands = Vec::new();
        active.pulses(4., |a, b| bands.push((a, b)));
        assert!(!bands.is_empty());
        assert!(bands.iter().all(|(a, b)| a[0] < b[0]));
        span.vessel = Some(0);
        assert!(visible(&span, &[], [0.; 3]).is_none());
        near(hook(Facing::Up, 0, false), [0.5, 0.219375, 0.34375]);
        near(hook(Facing::Down, 1, true), [0.5, 0.219375, 0.65625]);
    }

    #[test]
    fn active_pulses_follow_the_sag_from_output_to_input_and_stop_when_idle() {
        let mut curve = Curve::new([4., 0., 0.], [0., 0., 0.]).unwrap();
        curve.pulses(8., |_, _| panic!("idle hose drew a pulse"));
        curve.flowing = Some(0);
        let first = |time| {
            let mut pulses = Vec::new();
            curve.pulses(time, |a, b| pulses.push((a, b)));
            assert_eq!(pulses.len(), 3);
            pulses[0]
        };
        let (a, b) = first(8.);
        near(a, [3.64, -0.157248, 0.]);
        near(b, [3.32, -0.270912, 0.]);
        let (later, _) = first(8.5);
        assert!((a[0] - later[0] - 0.0325).abs() < 1e-9);
    }

    #[test]
    fn short_hose_wraps_at_the_ports_without_drawing_past_them() {
        let mut curve = Curve::new([0.; 3], [0., 0.5, 0.]).unwrap();
        curve.flowing = Some(0);
        let mut pulses = Vec::new();
        curve.pulses(0., |a, b| pulses.push((a, b)));
        assert_eq!(pulses.len(), 2);
        near(pulses[0].0, curve.start);
        near(pulses[1].1, [0., 0.5, 0.]);
        assert!(pulses.iter().all(|(a, b)| a[1] < b[1]));
    }

    #[test]
    fn sag_and_attachment_points_rotate_around_the_vessel_center() {
        let mut curve = Curve::new([1., 2., 3.], [9., 2., 3.]).unwrap();
        assert_eq!(curve.segments, 64);
        near(curve.point(0.5), [5., 1.04, 3.]);
        let q = std::f64::consts::FRAC_1_SQRT_2;
        curve.place([10., 20., 30.], [q, 0., 0., q], [1., 2., 3.]);
        near(curve.start, [11., 22., 33.]);
        near(curve.point(0.5), [11.96, 26., 33.]);
        near(curve.point(1.), [11., 30., 33.]);
    }

    #[test]
    fn vertical_segment_faces_meet_at_the_sampled_points() {
        let curve = Curve::new([0.; 3], [0., -4., 0.]).unwrap();
        for (a, b) in curve.pieces(curve.segments) {
            let copy = segment(a, b, curve.side, LightCoords::FULL_BRIGHT);
            let face = |x: f64| {
                std::array::from_fn(|i| {
                    let row = &copy.transform[4 * i..4 * i + 4];
                    copy.origin[i]
                        + x * f64::from(row[0])
                        + f64::from(row[1] + row[2]) / 16.
                        + f64::from(row[3])
                })
            };
            near(face(0.), a);
            near(face(0.125), b);
            assert!(copy.transform.iter().all(|n| n.is_finite()));
        }
    }

    #[test]
    fn range_includes_a_sagging_middle_with_both_ends_outside() {
        let curve = Curve::new([-16., 130., 0.], [16., 130., 0.]).unwrap();
        assert!(curve.distance_sq([0.; 3]).is_some());
        assert!(curve.distance_sq([0., -1., 0.]).is_none());
        assert_eq!(curve.segments, 256);
        near(curve.point(0.5), [0., 128., 0.]);
    }

    #[test]
    fn remaining_budget_resamples_whole_hoses_instead_of_truncating() {
        let curves = [
            (0., Curve::new([0.; 3], [1., 0., 0.]).unwrap()),
            (1., Curve::new([1., 0., 0.], [9., 0., 0.]).unwrap()),
        ];
        assert_eq!(model_count(&curves, 71), 1);
        assert_eq!(model_count(&curves, 72), 2);
        let mut lines = Vec::new();
        curves[1].1.lines(&mut lines, 2);
        assert_eq!(lines.len(), 2);
        near(lines[0].from, [1., 0., 0.]);
        near(lines[0].to, [5., -0.96, 0.]);
        near(lines[1].to, [9., 0., 0.]);
        assert_eq!(lines[1].depth, WorldDepth::Tested);
    }

    #[test]
    fn one_available_material_covers_both_stripes_once() {
        for available in [0, 1] {
            let mut accepted = [0; 2];
            assert!(submit_stripes(|model, stripe| {
                if model != available {
                    return false;
                }
                accepted[stripe] += 1;
                true
            }));
            assert_eq!(accepted, [1, 1]);
        }
        assert!(!submit_stripes(|_, _| false));
    }
}
