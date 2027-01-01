//! One positional sound per burning vehicle and a depth-tested, interpolated
//! exhaust column for each operating nozzle. No extra per-tick network data.
use super::{LoopKey, Voice};
use crate::solid::{burning_rockets, to_world};
use aeronautics_physics::math::{Quat, Vec3, quat_rotate, v_add, v_len, v_scale, v_sub};
use mod_api::{RenderLevelStageEvent, WorldDepth, WorldQuad};
use std::sync::Arc;

const ROAR: &str = "create_quantum:rocket_burn";
const SIDES: usize = 8;
const BANDS: usize = 9;
const QUADS: usize = SIDES * BANDS;

/// An upper stage stays cold until the engine deck below separates.
pub(crate) fn nozzles(blocks: &[crate::net::RenderBlock]) -> Arc<[Vec3]> {
    let engines = blocks.iter().filter(|b| {
        mod_quantum_voyages::rocket::blueprint::engine(&b.block_id)
            || b.block_id == mod_quantum_voyages::rocket::blueprint::BELL
    });
    let Some(base) = engines.clone().map(|b| b.local[1]).min() else {
        return Arc::default();
    };
    engines
        .filter(|b| b.local[1] == base)
        .map(|b| {
            let [x, y, z] = b.local.map(f64::from);
            [x + 0.5, y + 0.015, z + 0.5]
        })
        .collect()
}

pub(crate) struct Cluster {
    pub id: u64,
    pub local: bool,
    pub vacuum: bool,
    pub pos: Vec3,
    pub ori: Quat,
    pub com: Vec3,
    pub jets: Arc<[Vec3]>,
    pub power: f64,
}

impl Cluster {
    fn at(&self, local: Vec3) -> Vec3 {
        to_world(self.pos, self.ori, self.com, local)
    }

    fn voice(&self, ears: Vec3) -> Option<(LoopKey, Voice)> {
        // A pilot feels vibration through the hull. A remote observer hears
        // only sound conducted by the atmosphere.
        if self.jets.is_empty() || (self.vacuum && !self.local) {
            return None;
        }
        let centre = v_scale(
            self.jets.iter().copied().fold([0.; 3], v_add),
            1. / self.jets.len() as f64,
        );
        let at = if self.local { [0.; 3] } else { self.at(centre) };
        if !self.local && v_len(v_sub(at, ears)) > 80. {
            return None;
        }
        let pump = self.power.min(1.6) as f32;
        let count = (self.jets.len() as f32).sqrt().min(3.);
        let volume = (0.18 + pump * 0.34 + 0.06 * count) * if self.vacuum { 0.42 } else { 1. };
        Some((
            LoopKey::Rocket(self.id, self.local),
            Voice {
                event: ROAR,
                at,
                volume,
                pitch: if self.vacuum {
                    0.77
                } else if self.local {
                    0.89
                } else {
                    1.
                },
            },
        ))
    }
}

pub(super) fn voices(dim: &str, ears: Vec3) -> Vec<(LoopKey, Voice)> {
    let mut out: Vec<_> = burning_rockets(dim, 1.)
        .iter()
        .filter_map(|v| v.voice(ears))
        .collect();
    out.sort_by(|(a, v), (b, w)| {
        matches!(b, LoopKey::Rocket(_, true))
            .cmp(&matches!(a, LoopKey::Rocket(_, true)))
            .then_with(|| v_len(v_sub(v.at, ears)).total_cmp(&v_len(v_sub(w.at, ears))))
            .then(a.cmp(b))
    });
    out
}

/// Each row is a frustum along the exhaust axis. The translucent outer
/// envelope expands in a vacuum. The white core narrows at each shock cell.
fn plume(group: &Cluster, mouth: Vec3, time: f64, out: &mut Vec<WorldQuad>) {
    let xz: [Vec3; SIDES] = std::array::from_fn(|i| {
        let (s, c) = (i as f64 * std::f64::consts::TAU / SIDES as f64).sin_cos();
        quat_rotate(group.ori, [c, 0., s])
    });
    let flicker = 1. + 0.035 * (time * 1.7).sin() + 0.024 * (time * 2.83).cos();
    let length = (1.4 + group.power * 3.4) * flicker;
    let axis = quat_rotate(group.ori, [0., -length, 0.]);
    let expansion = if group.vacuum { 1.9 } else { 1. };
    let ring = |t: f64, radius: f64| {
        let origin = v_add(mouth, v_scale(axis, t));
        xz.map(|dir| v_add(origin, v_scale(dir, radius)))
    };
    let bands: [(f64, f64, f64, f64, u32); BANDS] = [
        (0., 0.40, 0.26, 0.64 * expansion, 0x25dbe9ff),
        (0.26, 0.64 * expansion, 0.66, 0.79 * expansion, 0x13f0d0a0),
        (0.66, 0.79 * expansion, 1., 0.38 * expansion, 0x08e8b886),
        (0., 0.34, 0.17, 0.25, 0xbafffff5),
        (0.17, 0.25, 0.29, 0.36, 0x88fff5db),
        (0.29, 0.36, 0.44, 0.17, 0x71fff1ca),
        (0.44, 0.17, 0.56, 0.30, 0x49ffdfaa),
        (0.56, 0.30, 0.73, 0.12, 0x32ffcd8c),
        (0.73, 0.12, 0.93, 0.035, 0x22ffcf92),
    ];
    for (t0, r0, t1, r1, col) in bands {
        let (a, b) = (ring(t0, r0), ring(t1, r1));
        for i in 0..SIDES {
            let j = (i + 1) % SIDES;
            out.push(WorldQuad::new(
                [a[i], b[i], b[j], a[j]],
                col,
                WorldDepth::Tested,
            ));
        }
    }
}

pub(crate) fn draw(dim: &str, event: &mut RenderLevelStageEvent<'_>) {
    let view = &event.view;
    let tick = f64::from(view.partial_tick);
    let mut groups = burning_rockets(dim, tick);
    if groups.is_empty() {
        return;
    }
    let usage = event.draw.usage();
    let limit = (usage.quad_capacity.saturating_sub(usage.quads) as usize).min(QUADS * 64);
    if limit < QUADS {
        return;
    }
    let dist = |g: &Cluster| v_len(v_sub(g.pos, view.camera));
    groups.sort_by(|a, b| dist(a).total_cmp(&dist(b)).then(a.id.cmp(&b.id)));
    let mut mesh = Vec::with_capacity(QUADS);
    let mut used = 0;
    let t = view.game_time.rem_euclid(4096) as f64 + tick;
    for group in groups {
        if dist(&group) > 224. {
            break;
        }
        for (i, &local) in group.jets.iter().enumerate() {
            if used + QUADS > limit {
                return;
            }
            let mouth = group.at(local);
            if v_len(v_sub(mouth, view.camera)) > 176. {
                continue;
            }
            mesh.clear();
            plume(&group, mouth, t + i as f64 * 1.81, &mut mesh);
            if event.draw.quads(&mesh).is_err() {
                return;
            }
            used += mesh.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aeronautics_physics::{BlockCell, Facing, quat_from_euler};
    use mod_quantum_voyages::rocket::ENGINE;

    #[test]
    fn active_deck_rotates_with_the_hull_and_only_the_pilot_hears_it_in_space() {
        let rows = [[-1, -12, 0], [1, -12, 0], [0, -4, 0]];
        let cells = rows.map(|p| BlockCell::new(p, ENGINE, Facing::Down));
        let jets = nozzles(&crate::net::render_blocks_from(&cells));
        assert_eq!(jets.len(), 2);
        let mut group = Cluster {
            id: 7,
            local: false,
            vacuum: false,
            pos: [9., 70., 8.],
            com: [0.5, -6., 0.5],
            ori: quat_from_euler(0.3, 0., 0.5),
            jets,
            power: 1.,
        };
        let mouth = group.at(group.jets[0]);
        let mut mesh = vec![];
        plume(&group, mouth, 18.2, &mut mesh);
        assert_eq!(mesh.len(), QUADS);
        let axis = quat_rotate(group.ori, [0., -1., 0.]);
        for tile in &mesh {
            for p in tile.corners {
                let d = aeronautics_physics::math::v_dot(v_sub(p, mouth), axis);
                assert!((-0.0001..5.3).contains(&d));
            }
        }
        assert!(group.voice(mouth).is_some());
        assert!(group.voice([0., 320., 0.]).is_none());
        group.vacuum = true;
        assert!(group.voice(mouth).is_none());
        group.local = true;
        let voice = group.voice(mouth).unwrap().1;
        group.power = 0.22;
        let coast = group.voice(mouth).unwrap().1;
        assert!(voice.can_reuse(coast) && coast.volume < voice.volume);
    }
}
