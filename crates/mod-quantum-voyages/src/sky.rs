//! Camera-centred, unlit sky tiles. The star positions and shaded planet rows
//! are computed once, then shifted with the eye before terrain is drawn.
use crate::travel::Route;
use mod_api::{
    ClientHost, Identifier, PipelineBlend, PipelineQuad, RenderLevelStage, RenderLevelStageEvent,
    RenderPipeline, WorldDepth, WorldQuad,
};
use std::sync::OnceLock;

type Point = [f64; 3];

// The mesh is only used when a resource pack cannot load the per-fragment
// pipeline. Keep enough angular detail for that compatibility path to avoid
// large square continents while staying below the shared quad budget after
// far-side culling.
const GLOBE_ROWS: usize = 48;
const GLOBE_COLS: usize = 96;

pub(super) fn draw(host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
    if event.stage != RenderLevelStage::AfterSky {
        return;
    }
    static MOON: OnceLock<Vec<WorldQuad>> = OnceLock::new();
    static BELT: OnceLock<Vec<WorldQuad>> = OnceLock::new();
    let Some(route) = Route::level(host.dimension()) else {
        return;
    };
    let scene = match route {
        Route::Moon => &MOON,
        Route::Belt => &BELT,
    }
    .get_or_init(|| build(route));
    paint(event, scene, 1.);
}

/// A spherical Earth in a local horizon frame. Cache the geodetic mesh, not
/// camera coordinates. The ground track rolls beneath the cabin as it orbits.
fn globe() -> Vec<WorldQuad> {
    use std::f64::consts::{PI, TAU};
    let mut mesh = Vec::new();
    let point = |i: f64, j: f64| {
        let (sin, cos) = (TAU * i / GLOBE_COLS as f64).sin_cos();
        let (y, r) = (PI * (j / GLOBE_ROWS as f64 - 0.5)).sin_cos();
        [sin * r, y, cos * r]
    };
    for j in 0..GLOBE_ROWS {
        for i in 0..GLOBE_COLS {
            let (i, j) = (i as f64, j as f64);
            let [x, y, z] = point(i + 0.5, j + 0.5);
            mesh.push(tile(
                [
                    point(i, j),
                    point(i + 1., j),
                    point(i + 1., j + 1.),
                    point(i, j + 1.),
                ],
                shade(Route::Moon, x, y, z),
            ));
        }
    }
    mesh
}

fn facing(q: &WorldQuad, s: f64, c: f64, ratio: f64) -> bool {
    q.corners.iter().any(|[a, _, d]| d * c - a * s >= ratio)
}

fn earth_id() -> &'static Identifier {
    static ID: OnceLock<Identifier> = OnceLock::new();
    ID.get_or_init(|| Identifier::parse("create_quantum:orbital_earth").unwrap())
}

pub(super) fn earth_pipeline() -> RenderPipeline {
    RenderPipeline::new(
        earth_id().clone(),
        earth_id().clone(),
        PipelineBlend::Translucent,
        WorldDepth::Tested,
    )
    .optional()
}

/// Plane through the centre of a unit sphere. Its bounds follow the tangent
/// rays, with a little room for antialiasing. UV carries the local frame.
fn earth_plane(
    eye: Point,
    distance: f64,
    tilt: f64,
    longitude: f64,
    coverage: f32,
) -> PipelineQuad {
    let (v, h) = tilt.sin_cos();
    let half = 1.08 * distance / (distance * distance - 1.).sqrt();
    let point = |x: f64, y: f64| {
        [
            eye[0] + x,
            eye[1] + distance * v + y * h,
            eye[2] - distance * h + y * v,
        ]
    };
    PipelineQuad::new(
        [
            point(-half, half),
            point(-half, -half),
            point(half, -half),
            point(half, half),
        ],
        [[tilt as f32, longitude as f32]; 4],
        opacity(0xffff_ffff, coverage),
    )
}

pub fn orbital_sky(
    host: &dyn ClientHost,
    event: &mut RenderLevelStageEvent<'_>,
    position: Point,
    radius: f64,
    coverage: f32,
    climb: f64,
) {
    if event.stage != RenderLevelStage::AfterSky {
        return;
    }
    static SKY: OnceLock<Vec<WorldQuad>> = OnceLock::new();
    static PLANET: OnceLock<Vec<WorldQuad>> = OnceLock::new();
    let [x, y, z] = position;
    let distance = x.hypot(y).hypot(z);
    if !distance.is_finite() || !radius.is_finite() || radius <= 0. || distance <= radius {
        return;
    }
    let longitude = z.atan2(x);
    // The horizon starts below the observer and drops away as the
    // orbital frame rotates to the initial parking attitude.
    let tilt = -1.53 + 1.07 * climb - y / distance;
    // The simulation compresses hundreds of kilometres into a short climb.
    // Magnify only the apparent height, continuously through orbit insertion,
    // so the planet fits inside a typical vertical field of view at parking.
    let distance = radius + 5. * (distance - radius);
    let stars = SKY.get_or_init(starfield);
    paint(event, stars, coverage);
    let eye = event.view.camera;
    if let Ok(pipeline) = host.render_assets().render_pipeline(earth_id()) {
        let plane = earth_plane(eye, distance / radius, tilt, longitude, coverage);
        if event.draw.pipeline_quads(pipeline, &[plane]).is_ok() {
            return;
        }
    }
    // Older content bundles and unsupported GPUs keep the mesh fallback.
    let (s, c) = longitude.sin_cos();
    let (v, h) = tilt.sin_cos();
    let scale = 14. * radius / distance;
    let planet = PLANET.get_or_init(globe);
    // World primitives have no depth writes. Cull the far side explicitly,
    // keeping a one-cell margin along the limb of the sphere.
    let visible = |q: &WorldQuad| facing(q, s, c, radius / distance);
    let usage = event.draw.usage();
    let remaining = usage.quad_capacity.saturating_sub(usage.quads);
    let mut batch = [planet[0]; 64];
    let mut n = 0;
    let transform = |[a, b, d]: Point| {
        let u = scale * (a * c + d * s);
        let depth = 14. - scale * (d * c - a * s);
        [
            eye[0] + u,
            eye[1] + depth * v + b * scale * h,
            eye[2] + b * scale * v - depth * h,
        ]
    };
    for q in planet
        .iter()
        .filter(|q| visible(q))
        .take(remaining as usize)
    {
        batch[n] = *q;
        batch[n].color = opacity(q.color, coverage);
        batch[n].corners = q.corners.map(transform);
        n += 1;
        if n == batch.len() {
            if event.draw.quads(&batch).is_err() {
                return;
            }
            n = 0;
        }
    }
    if n > 0 {
        let _ = event.draw.quads(&batch[..n]);
    }
}

fn opacity(color: u32, coverage: f32) -> u32 {
    let alpha = ((color >> 24) as f32 * coverage.clamp(0., 1.)).round() as u32;
    (color & 0x00ff_ffff) | (alpha << 24)
}

fn paint(event: &mut RenderLevelStageEvent<'_>, scene: &[WorldQuad], coverage: f32) {
    let usage = event.draw.usage();
    if usage.quad_capacity.saturating_sub(usage.quads) < scene.len() as u32 {
        return;
    }
    // Never retain a view or a stream of camera positions. Submit in bounded batches.
    let eye = event.view.camera;
    let mut batch = [scene[0]; 64];
    for tiles in scene.chunks(batch.len()) {
        for (out, tile) in batch.iter_mut().zip(tiles) {
            *out = *tile;
            out.color = opacity(tile.color, coverage);
            for corner in &mut out.corners {
                for i in 0..3 {
                    corner[i] += eye[i];
                }
            }
        }
        if event.draw.quads(&batch[..tiles.len()]).is_err() {
            break;
        }
    }
}

fn tile(corners: [Point; 4], color: u32) -> WorldQuad {
    WorldQuad::new(corners, color, WorldDepth::Tested)
}

fn build(route: Route) -> Vec<WorldQuad> {
    let mut out = starfield();
    planet(route, &mut out);
    out
}

fn starfield() -> Vec<WorldQuad> {
    let mut out = Vec::new();
    let background = 0xff020407;
    for side in [-32., 32.] {
        for axis in 0..3 {
            let corners = [[-32., 32.], [-32., -32.], [32., -32.], [32., 32.]].map(|[a, b]| {
                let mut p = [side, a, b];
                p.rotate_left(axis);
                p
            });
            out.push(tile(corners, background));
        }
    }
    // Sparse, neutral pinpoints. A few are bright enough to have a faint halo.
    let mut s = 0x9280_6147_u32;
    let mut unit = || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(s) / f64::from(u32::MAX)
    };
    for _ in 0..570 {
        let y = unit() * 2. - 1.;
        let (sin, cos) = (unit() * std::f64::consts::TAU).sin_cos();
        let r = (1. - y * y).sqrt();
        let point = |a: f64, b: f64| {
            let ring = 28. * r - y * b;
            [ring * cos - a * sin, 28. * y + b * r, ring * sin + a * cos]
        };
        let bright = unit().powi(3);
        let mut star = |w: f64, color| {
            out.push(tile(
                [point(-w, w), point(-w, -w), point(w, -w), point(w, w)],
                color,
            ));
        };
        if bright > 0.88 {
            star(0.115, 0x24667b8c);
        }
        star(
            0.022 + bright * 0.034,
            rgb([207., 218., 225.], 0.32 + 0.68 * bright),
        );
    }
    out
}

fn rgb(base: [f64; 3], light: f64) -> u32 {
    let [r, g, b] = base.map(|c| (c * light).round().clamp(0., 255.) as u32);
    0xff000000 | (r << 16) | (g << 8) | b
}

fn mix(a: [f64; 3], b: [f64; 3], factor: f64) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * factor.clamp(0., 1.))
}

/// Sample a hemisphere, using the surface normal for both illumination and
/// the thinner atmosphere at the limb. All of this runs once per destination.
fn surface(route: Route, x: f64, y: f64) -> u32 {
    let z = (1. - x * x - y * y).max(0.).sqrt();
    shade(route, x, y, z)
}
fn shade(route: Route, x: f64, y: f64, z: f64) -> u32 {
    let light = (-0.84 * x + 0.41 * y + 0.33 * z).max(0.).sqrt();
    let earth = route == Route::Moon;
    let base = if earth {
        let lon = x.atan2(z);
        let lat = y.asin();
        let continents = (lon * 5. + lat.sin()).sin()
            + (lat * 8. - lon * 2.).cos()
            + 0.45 * (lat * 16. + lon * 13.).cos()
            + 0.21 * (lon * 32. - lat * 24.).sin();
        let sea = [32., 73., 106.];
        let land = [108., 116., 100.];
        let world = mix(sea, land, (continents - 0.39) * 2.2);
        let jet = lat * 30. + (lon * 5. + lat * 2.).sin() * 2.;
        let cloud =
            jet.sin() + 0.65 * (jet * 2. + lon * 14.).cos() + 0.41 * (lat * 49. - lon * 20.).sin();
        let ice = (y.abs() - 0.82) * 8.;
        let water = mix(world, [222., 226., 223.], ice.max((cloud - 0.12) * 0.64));
        mix(water, [143., 183., 213.], (1. - z.abs()).powi(3) * 1.4)
    } else {
        let latitude = y * 38. + (x * 4.).sin() * 0.55 + z * 1.6;
        let bands =
            latitude.sin() * 0.17 + (latitude * 0.48).cos() * 0.30 + (latitude * 2.3).sin() * 0.06;
        let cloud = mix([132., 117., 99.], [222., 213., 193.], 0.57 + bands);
        let ring_shadow = (y + 0.29 * z).abs() < 0.064;
        if ring_shadow {
            cloud.map(|v| v * 0.63)
        } else {
            cloud
        }
    };
    let night = if earth {
        [6., 11., 17.]
    } else {
        [12., 12., 14.]
    };
    rgb(mix(night, base, light), 1.)
}

fn planet(route: Route, out: &mut Vec<WorldQuad>) {
    use std::f64::consts::PI;
    let earth = route == Route::Moon;
    let (sin, cos) = 26_f64.to_radians().sin_cos();
    let (tilt, level) = (if earth { -12_f64 } else { 16_f64 })
        .to_radians()
        .sin_cos();
    let scale = if earth { 4.45 } else { 3.65 };
    let point = |[x, y]: [f64; 2]| {
        let u = scale * (x * level - y * tilt);
        let v = scale * (x * tilt + y * level);
        [-u, 24. * sin + v * cos, 24. * cos - v * sin]
    };
    let ring = |out: &mut Vec<WorldQuad>, front: bool| {
        let radial = |angle: f64, d: f64| point([d * angle.cos(), d * angle.sin() * 0.225]);
        for i in 0..24 {
            let a = PI * ((i as f64) / 24. + f64::from(u8::from(front)));
            let b = a + PI / 24.;
            // The far half disappears behind the disc. The dark side of
            // the planet casts a second shadow on the dust.
            let intensity = if a.cos() > 0.54 { 0.34 } else { 0.88 };
            for (lo, hi, k) in [
                (1.2, 1.35, 0.32),
                (1.35, 1.48, 0.68),
                (1.48, 1.57, 0.86),
                (1.57, 1.67, 0.64),
                (1.71, 1.85, 0.78),
                (1.86, 1.9, 0.51),
                (1.94, 1.95, 0.63),
            ] {
                out.push(tile(
                    [radial(a, lo), radial(a, hi), radial(b, hi), radial(b, lo)],
                    rgb([212., 201., 182.], intensity * k),
                ));
            }
        }
    };
    if earth {
        for i in 0..80 {
            let angle = PI * i as f64 / 40.;
            let next = angle + PI / 40.;
            let rim = |a: f64, r: f64| point([r * a.cos(), r * a.sin()]);
            let intensity = (0.24 - 0.80 * angle.cos() + 0.38 * angle.sin()).clamp(0.03, 1.);
            for (lo, hi, k) in [(0.995, 1.013, 1.0), (1.013, 1.03, 0.33), (1.03, 1.06, 0.10)] {
                out.push(tile(
                    [rim(angle, lo), rim(angle, hi), rim(next, hi), rim(next, lo)],
                    rgb([126., 179., 221.], intensity * k),
                ));
            }
        }
    } else {
        ring(out, false);
    }
    // Curved strips meet exactly, including across the terminator and poles.
    let (rows, cols) = if earth { (42, 27) } else { (46, 22) };
    let p = |i: f64, j: f64| {
        let lat = (j / rows as f64 - 0.5) * PI;
        let lon = (i / cols as f64 - 0.5) * PI;
        [lon.sin() * lat.cos(), lat.sin()]
    };
    for j in 0..rows {
        let j = j as f64;
        for i in 0..cols {
            let i = i as f64;
            let [x, y] = p(i + 0.5, j + 0.5);
            out.push(tile(
                [p(i, j + 1.), p(i, j), p(i + 1., j), p(i + 1., j + 1.)].map(point),
                surface(route, x, y),
            ));
        }
    }
    if !earth {
        ring(out, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_exposes_the_near_cap_and_reveals_more_surface_as_the_rocket_recedes() {
        let earth = globe();
        let near = earth
            .iter()
            .filter(|q| facing(q, 0., 1., 1000. / 1200.))
            .count();
        let far = earth
            .iter()
            .filter(|q| facing(q, 0., 1., 1000. / 2100.))
            .count();
        assert!(near > 0 && near < far && far < earth.len() / 2);
        assert!(
            earth
                .iter()
                .all(|q| !facing(q, 0., 1., 0.8) || !facing(q, 0., -1., 0.8))
        );
        assert!(starfield().len() + far < 2048);
    }
    #[test]
    fn both_skies_fit_half_a_view_and_the_planet_has_a_lit_and_dark_side() {
        for route in [Route::Moon, Route::Belt] {
            let sky = build(route);
            assert!(sky.len() <= 2048, "{} tiles", sky.len());
            assert!(
                sky.iter()
                    .all(|q| q.corners.iter().flatten().all(|p| p.is_finite()))
            );
            let light = surface(route, -0.8, 0.4);
            let dark = surface(route, 0.8, 0.4);
            for channel in [0, 8, 16] {
                assert!(((light >> channel) & 255) > 3 * ((dark >> channel) & 255));
            }
        }
        let mut rings = vec![];
        planet(Route::Belt, &mut rings);
        assert!(
            rings
                .iter()
                .flat_map(|q| q.corners)
                .any(|p| p[0].abs() > 6.5)
        );
    }
}
