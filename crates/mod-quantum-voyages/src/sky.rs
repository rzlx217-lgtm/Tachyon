//! Camera-centred, unlit sky tiles. The star positions and shaded planet rows
//! are computed once, then shifted with the eye before terrain is drawn.
use crate::travel::Route;
use mod_api::{ClientHost, RenderLevelStage, RenderLevelStageEvent, WorldDepth, WorldQuad};
use std::sync::OnceLock;

type Point = [f64; 3];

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
    let mut out = Vec::new();
    let background = if route == Route::Moon {
        0xff05091b
    } else {
        0xff100820
    };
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
    // Spread stars around a sphere including the void under floating asteroids.
    let mut s = 0x9280_6147_u32;
    let mut unit = || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(s) / f64::from(u32::MAX)
    };
    for _ in 0..840 {
        let y = unit() * 2. - 1.;
        let (sin, cos) = (unit() * std::f64::consts::TAU).sin_cos();
        let r = (1. - y * y).sqrt();
        let point = |a: f64, b: f64| {
            let ring = 28. * r - y * b;
            [ring * cos - a * sin, 28. * y + b * r, ring * sin + a * cos]
        };
        let size = 0.026 + unit().powi(4) * 0.064;
        let mut star = |w: f64, h: f64, color| {
            out.push(tile(
                [point(-w, h), point(-w, -h), point(w, -h), point(w, h)],
                color,
            ));
        };
        let tint = [0xff95bcff, 0xffe4f7ff, 0xffffd9bf, 0xff808cc4];
        star(size, size, tint[(unit() * 3.99) as usize]);
        if size > 0.081 {
            star(size * 0.35, size * 3., 0x88bdefff);
            star(size * 3., size * 0.35, 0x88bdefff);
        }
    }
    // The disc hangs 23 degrees above the southern horizon. Coalesce runs of
    // matching pixels so terrain effects still have most of the view's budget.
    let (sin, cos) = 23_f64.to_radians().sin_cos();
    let point = |x: i32, y: i32| {
        let v = f64::from(y) * 0.21;
        [
            -f64::from(x) * 0.21,
            24. * sin + v * cos,
            24. * cos - v * sin,
        ]
    };
    for y in -22..22 {
        let mut x = -36;
        while x < 36 {
            let color = pixel(route, x, y);
            let start = x;
            x += 1;
            while x < 36 && pixel(route, x, y) == color {
                x += 1;
            }
            if let Some(color) = color {
                out.push(tile(
                    [
                        point(start, y + 1),
                        point(start, y),
                        point(x, y),
                        point(x, y + 1),
                    ],
                    color,
                ));
            }
        }
    }
    out
}

fn pixel(route: Route, x: i32, y: i32) -> Option<u32> {
    let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
    let radius = x.hypot(y);
    let latitude = y - 0.26 * x;
    let moon = route == Route::Moon;
    if !moon && (latitude < 0. || radius > 16.) {
        // Two broken bands in front of the lower hemisphere and behind the upper one.
        let ring = x.hypot(latitude * 4.) as i32;
        match ring {
            21..=23 => return Some(0xffb56cad),
            25..=28 => return Some(0xffffd698),
            29..=30 => return Some(0xffdd888c),
            33 => return Some(0xff834d97),
            _ => {}
        }
    }
    let size = if moon { 19. } else { 16. };
    if radius > size + 2. {
        return None;
    }
    if radius > size {
        return Some(if moon { 0x5657c6ff } else { 0x60a95ae8 });
    }
    let depth = (size * size - radius * radius).sqrt();
    let light = 0.48 * depth + 0.36 * y - 0.8 * x;
    let shade = usize::from(light > -2.) + usize::from(light > 6.) + usize::from(light > 14.);
    let palette = if moon {
        let land = (x * 0.38 + (y * 0.45).cos()).sin() + (y * 0.3 + x * 0.2).cos();
        let clouds = (y * 1.6 + 1.3 * (x * 0.45).sin()).cos() + (x * 0.35).sin();
        if radius > size - 1. || y.abs() > 16. || clouds > 1.41 {
            [0x353c78, 0x85b9ea, 0xc6eeff, 0xf1ffff]
        } else if land > 0.6 {
            [0x0c274a, 0x167178, 0x41b894, 0xa6dfa0]
        } else {
            [0x101a40, 0x154185, 0x1271c9, 0x24bded]
        }
    } else {
        let band = latitude + 0.8 * (x * 0.4).cos() - (depth * 0.4).cos();
        match (band + 35.) as i32 % 10 {
            0..=1 => [0x38264c, 0x8554a3, 0xd578ac, 0xffba9e],
            2..=5 => [0x4a274f, 0xb04f7a, 0xff956b, 0xffcd81],
            6..=7 => [0x452f60, 0xbb7598, 0xffcf98, 0xffecbd],
            _ => [0x271e48, 0x583973, 0xb55576, 0xf48a80],
        }
    };
    Some(0xff000000 | palette[shade])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_skies_fit_half_a_view_and_the_planet_has_a_lit_and_dark_side() {
        for route in [Route::Moon, Route::Belt] {
            let sky = build(route);
            assert!(sky.len() <= 2048, "{} tiles", sky.len());
            assert!(
                sky.iter()
                    .all(|q| q.corners.iter().flatten().all(|p| p.is_finite()))
            );
            assert_ne!(pixel(route, -12, 6), pixel(route, 12, 6));
            assert!(pixel(route, 35, 20).is_none());
        }
        assert!(pixel(Route::Belt, 26, 6).is_some());
        assert!(pixel(Route::Moon, 26, 6).is_none());
    }
}
