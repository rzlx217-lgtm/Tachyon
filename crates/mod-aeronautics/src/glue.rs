//! Honey Glue selection and nearby outlines. Only the server owns glue; the
//! client draws its last nearby selection and updates the second corner locally.
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::net::{ACTION_GLUE_VIEW, PAYLOAD_ID, PilotPacket};
use aeronautics_physics::{PilotInput, Pos};
use create_kinetics::rules::super_glue::GlueBox;
use mod_api::{
    ClientHost, EquipmentSlot, Host, Identifier, LevelRef, ParticleKey, ParticleOptions,
    PayloadBytes, PayloadId, PipelineBlend, PipelineQuad, PipelineTexture, PlayerRef,
    RenderPipeline, ServerHost, SubmitCustomGeometryEvent, WorldDepth, WorldLine, WorldQuad,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlueView {
    pub dimension: String,
    pub zones: Vec<[Pos; 2]>,
    pub first: Option<Pos>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart: Option<SmartView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<u64>,
}

pub(crate) const RADIUS: i8 = 15;
pub(crate) const MAX_MASS: u32 = 75_000;
pub(crate) const MAX_SELECTED: usize = 512;
pub(crate) const MAX_REJECTED: usize = 256;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmartView {
    pub seed: Pos,
    pub token: u64,
    pub released: bool,
    pub accepted: Vec<[i8; 3]>,
    pub rejected: Vec<[i8; 3]>,
    pub mass: u32,
    pub overflow: bool,
}

impl GlueView {
    pub fn valid(&self) -> bool {
        self.zones.len() <= 128
            && self
                .release
                .is_none_or(|token| token != 0 && self.smart.is_none())
            && self.smart.as_ref().is_none_or(|s| {
                self.first.is_none()
                    && self.zones.is_empty()
                    && s.token != 0
                    && s.mass <= MAX_MASS
                    && s.accepted.first() == Some(&[0; 3])
                    && s.accepted.len() <= MAX_SELECTED
                    && s.rejected.len() <= MAX_REJECTED
                    && s.accepted
                        .iter()
                        .flatten()
                        .all(|n| n.unsigned_abs() <= RADIUS as u8)
                    && s.rejected
                        .iter()
                        .flatten()
                        .all(|n| n.unsigned_abs() <= RADIUS as u8 + 1)
            })
    }
}

static VIEW: Mutex<Option<GlueView>> = Mutex::new(None);
static REFRESH: AtomicU8 = AtomicU8::new(0);
static DUST: OnceLock<ParticleKey> = OnceLock::new();

fn pipeline_id() -> &'static Identifier {
    static ID: OnceLock<Identifier> = OnceLock::new();
    ID.get_or_init(|| Identifier::parse("tachyon_aeronautics:honey_glue").unwrap())
}

pub(crate) fn pipeline() -> RenderPipeline {
    // The native mod also runs before the player downloads the Aeronautics bundle.
    let id = pipeline_id();
    let sprite = Identifier::parse("simulated:block/tachyon_honey_glue").unwrap();
    RenderPipeline::new(
        id.clone(),
        id.clone(),
        PipelineBlend::Translucent,
        WorldDepth::Tested,
    )
    .textured(PipelineTexture::Sprite(sprite))
    .optional()
}

pub fn register(r: &mut dyn mod_api::Registrar) {
    let _ = DUST.set(r.particle_key("minecraft:dust"));
}

pub fn effect(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    if let Some(&key) = DUST.get() {
        let dust = ParticleOptions::dust(key, [1., 0.7, 0.12], 0.8);
        level.send_particles(
            host,
            &dust,
            None,
            pos.map(|n| f64::from(n) + 0.5),
            [0.45; 3],
            0.02,
            14,
        );
    }
}

pub fn holding(host: &dyn Host, player: PlayerRef) -> bool {
    host.living(player.entity())
        .and_then(|p| p.equipment(host, EquipmentSlot::MainHand))
        .is_some_and(|s| s.item().id(host) == "simulated:honey_glue")
}

pub fn update(view: Option<GlueView>) {
    *VIEW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = view;
}

pub fn tick(host: &mut dyn ClientHost) {
    if !host.local_player().is_some_and(|p| holding(host, p)) {
        if REFRESH.swap(0, Ordering::Relaxed) != 0 {
            update(None);
        }
        return;
    }
    // An ordinary repeat while the initial Use press is still held must never confirm.
    if matches!(host.mapping("key.use"), Ok(Some(m)) if !m.down) {
        let release = {
            let mut guard = VIEW
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard
                .as_mut()
                .filter(|v| v.dimension == host.dimension())
                .and_then(|v| {
                    v.release.take().or_else(|| {
                        let smart = v.smart.as_mut().filter(|s| !s.released)?;
                        smart.released = true;
                        Some(smart.token)
                    })
                })
        };
        if let Some(token) = release {
            let packet = PilotPacket {
                vessel_id: token,
                input: PilotInput::default(),
                action: crate::net::ACTION_GLUE_RELEASE,
            };
            let _ = host.send_payload_to_server(
                &PayloadId(PAYLOAD_ID.to_owned()),
                PayloadBytes(packet.encode()),
            );
        }
    }
    let remaining = REFRESH.load(Ordering::Relaxed);
    if remaining <= 1 {
        let packet = PilotPacket {
            vessel_id: 0,
            input: PilotInput::default(),
            action: ACTION_GLUE_VIEW,
        };
        let _ = host.send_payload_to_server(
            &PayloadId(PAYLOAD_ID.to_owned()),
            PayloadBytes(packet.encode()),
        );
        REFRESH.store(12, Ordering::Relaxed);
    } else {
        REFRESH.store(remaining - 1, Ordering::Relaxed);
    }
}

fn draw_zone(
    zone: GlueBox,
    preview: bool,
    lines: &mut Vec<WorldLine>,
    faces: &mut Vec<PipelineQuad>,
) {
    let (color, tint) = if preview {
        (0xE8FFD257, 0xADFFE287)
    } else {
        (0xD9FFAA24, 0xFFFFAC25)
    };
    // Keep the outline just outside the textured skin. Each face repeats the
    // imported alpha mask once per block, even for a 32 x 32 x 32 selection.
    let lo = zone.min.map(|n| f64::from(n) - 0.006);
    let hi = zone.max.map(|n| f64::from(n) + 1.006);
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        let width = (f64::from(zone.max[a]) - f64::from(zone.min[a]) + 1.) as f32;
        let height = (f64::from(zone.max[b]) - f64::from(zone.min[b]) + 1.) as f32;
        for side in [lo[axis] + 0.003, hi[axis] - 0.003] {
            let corner = |u, v| {
                let mut p = [0.; 3];
                p[axis] = side;
                p[a] = u;
                p[b] = v;
                p
            };
            faces.push(PipelineQuad::new(
                [
                    corner(lo[a], hi[b]),
                    corner(lo[a], lo[b]),
                    corner(hi[a], lo[b]),
                    corner(hi[a], hi[b]),
                ],
                [[0., 0.], [0., height], [width, height], [width, 0.]],
                tint,
            ));
        }
        for x in [lo[a], hi[a]] {
            for y in [lo[b], hi[b]] {
                let mut start = lo;
                start[a] = x;
                start[b] = y;
                let mut end = start;
                end[axis] = hi[axis];
                lines.push(WorldLine::new(start, end, color, 2., WorldDepth::Tested));
            }
        }
    }
}

pub(crate) fn status(dim: &str) -> Option<(usize, u32, bool)> {
    let guard = VIEW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let s = guard
        .as_ref()
        .filter(|v| v.dimension == dim)?
        .smart
        .as_ref()?;
    Some((s.accepted.len(), s.mass, s.overflow))
}

fn smart_geometry(view: &SmartView) -> (Vec<WorldLine>, Vec<WorldQuad>) {
    let mut lines = Vec::with_capacity(24);
    let mut quads = Vec::with_capacity(6 * (view.accepted.len() + view.rejected.len()));
    // Drop interior faces so a large hull does not exhaust the draw budget.
    let selected: std::collections::HashSet<_> = view.accepted.iter().copied().collect();
    let center = view.seed.map(|n| f64::from(n) + 0.5);
    for axis in 0..3 {
        let (j, k) = ((axis + 1) % 3, (axis + 2) % 3);
        let point = |origin: [f64; 3], x: f64, y: f64, z: f64| {
            let mut p = origin;
            p[axis] += x;
            p[j] += y;
            p[k] += z;
            p
        };
        for (radius, color) in [(f64::from(RADIUS) + 0.5, 0xDFFFBD44), (0.512, 0xFFF5FFFF)] {
            for u in [-radius, radius] {
                for v in [-radius, radius] {
                    lines.push(WorldLine::new(
                        point(center, -radius, u, v),
                        point(center, radius, u, v),
                        color,
                        1.8,
                        WorldDepth::ThroughWalls,
                    ));
                }
            }
        }
        for (cells, color) in [(&view.rejected, 0x90FF4A5E), (&view.accepted, 0x7923EBC7)] {
            for offset in cells {
                let origin = [0, 1, 2].map(|i| center[i] + f64::from(offset[i]));
                for d in [-0.506, 0.506] {
                    let mut neighbor = *offset;
                    neighbor[axis] += if d > 0. { 1 } else { -1 };
                    if selected.contains(&neighbor) && selected.contains(offset) {
                        continue;
                    }
                    quads.push(WorldQuad::new(
                        [
                            point(origin, d, -0.498, -d),
                            point(origin, d, 0.498, -d),
                            point(origin, d, 0.498, d),
                            point(origin, d, -0.498, d),
                        ],
                        color,
                        WorldDepth::Tested,
                    ));
                }
            }
        }
    }
    (lines, quads)
}

pub fn draw(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let guard = VIEW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(view) = guard.as_ref().filter(|v| v.dimension == host.dimension()) else {
        return;
    };
    if let Some(smart) = &view.smart {
        let (mut lines, mut quads) = smart_geometry(smart);
        drop(guard);
        let usage = event.draw.usage();
        lines.truncate(usage.line_capacity.saturating_sub(usage.lines) as usize);
        quads.truncate(usage.quad_capacity.saturating_sub(usage.quads) as usize);
        let _ = event.draw.lines(&lines);
        let _ = event.draw.quads(&quads);
        return;
    }
    if view.zones.is_empty() && view.first.is_none() {
        return;
    }
    let mut lines = Vec::with_capacity(12 * (1 + view.zones.len()));
    let mut faces = Vec::with_capacity(6 * (1 + view.zones.len()));
    if let Some(first) = view.first {
        let end = match host.crosshair_target() {
            Some(mod_api::CrosshairTarget::Block { pos, .. }) => [pos.x, pos.y, pos.z],
            _ => first,
        };
        draw_zone(GlueBox::span(first, end), true, &mut lines, &mut faces);
    }
    for [a, b] in &view.zones {
        draw_zone(GlueBox::span(*a, *b), false, &mut lines, &mut faces);
    }
    drop(guard);
    if let Ok(texture) = host.render_assets().render_pipeline(pipeline_id()) {
        let _ = event.draw.pipeline_quads(texture, &faces);
    }
    let _ = event.draw.lines(&lines);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview() -> SmartView {
        SmartView {
            seed: [-1234567, 18, 29],
            token: u64::MAX,
            released: false,
            accepted: vec![[0; 3], [1, 0, 0]],
            rejected: vec![[0, -1, 0]],
            mass: 175,
            overflow: false,
        }
    }

    #[test]
    fn preview_wire_budget_bounds_and_legacy_honey_view() {
        use crate::net::ServerMsg;
        let mut smart = preview();
        smart.accepted.resize(MAX_SELECTED, [-RADIUS; 3]);
        smart.rejected.resize(MAX_REJECTED, [-RADIUS - 1; 3]);
        smart.mass = MAX_MASS;
        let msg = |s| {
            ServerMsg::Glue(GlueView {
                dimension: "minecraft:overworld".into(),
                zones: vec![],
                first: None,
                smart: Some(s),
                release: None,
            })
        };
        let packet = msg(smart.clone()).encode();
        assert!(packet.len() <= 16385);
        assert_eq!(ServerMsg::decode(&packet), Some(msg(smart.clone())));
        for invalid in [
            SmartView {
                token: 0,
                ..smart.clone()
            },
            SmartView {
                mass: MAX_MASS + 1,
                ..smart.clone()
            },
            SmartView {
                accepted: vec![[1, 0, 0]],
                ..smart.clone()
            },
            SmartView {
                accepted: vec![[0; 3]; MAX_SELECTED + 1],
                ..smart.clone()
            },
            SmartView {
                accepted: vec![[0; 3], [0, 0, RADIUS + 1]],
                ..smart.clone()
            },
            SmartView {
                rejected: vec![[i8::MIN, 0, 0]],
                ..smart.clone()
            },
            SmartView {
                rejected: vec![[0; 3]; MAX_REJECTED + 1],
                ..smart
            },
        ] {
            assert!(ServerMsg::decode(&msg(invalid).encode()).is_none());
        }
        let old: GlueView =
            serde_json::from_str(r#"{"dimension":"test","zones":[],"first":[1,2,3]}"#).unwrap();
        assert!(old.valid() && old.smart.is_none() && old.release.is_none());
        let release = ServerMsg::Glue(GlueView {
            first: None,
            release: Some(13),
            ..old
        });
        assert_eq!(ServerMsg::decode(&release.encode()), Some(release));
    }

    #[test]
    fn smart_overlay_separates_boundary_seed_selected_and_rejected_faces() {
        let view = preview();
        let (lines, faces) = smart_geometry(&view);
        assert_eq!(lines.len(), 24);
        assert_eq!(
            lines.iter().filter(|line| line.color == 0xFFF5FFFF).count(),
            12
        );
        let edges: Vec<_> = lines
            .iter()
            .filter(|line| line.color == 0xDFFFBD44)
            .collect();
        assert_eq!(edges.len(), 12);
        for edge in edges {
            let lengths = [0, 1, 2].map(|i| (edge.from[i] - edge.to[i]).abs());
            assert_eq!(lengths.iter().sum::<f64>(), 31.);
            for p in [edge.from, edge.to] {
                assert!((0..3).all(|i| (p[i] - f64::from(view.seed[i]) - 0.5).abs() == 15.5));
            }
        }
        assert_eq!(faces.iter().filter(|q| q.color == 0x7923EBC7).count(), 10);
        assert_eq!(faces.iter().filter(|q| q.color == 0x90FF4A5E).count(), 6);
        assert!(
            faces
                .iter()
                .flat_map(|q| q.corners)
                .flatten()
                .all(f64::is_finite)
        );
    }

    #[test]
    fn glue_mask_tiles_by_block_on_each_face_of_a_reversed_selection() {
        let mut faces = Vec::new();
        let mut lines = Vec::new();
        draw_zone(
            GlueBox::span([4, 7, 8], [2, 6, 5]),
            true,
            &mut lines,
            &mut faces,
        );
        assert_eq!(faces.len(), 6);
        assert_eq!(lines.len(), 12);
        let mut spans: Vec<_> = faces
            .iter()
            .map(|face| {
                let [u, v] = face.uv[2];
                let [p, q, r, _] = face.corners;
                let length = |a: [f64; 3], b: [f64; 3]| {
                    (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f64>().round() as u32
                };
                assert_eq!([u as u32, v as u32], [length(q, r), length(p, q)]);
                (u as u32) * (v as u32)
            })
            .collect();
        spans.sort_unstable();
        assert_eq!(spans, [6, 6, 8, 8, 12, 12]);
    }
}
