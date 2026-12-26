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

pub(crate) const MAX_ZONES: usize = 128;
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
        self.zones.len() <= MAX_ZONES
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

pub(crate) fn applied(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    effect(host, level, pos);
    let _ = level.play_sound(
        host,
        "simulated:item.honey_glue.use",
        pos.map(|n| f64::from(n) + 0.5),
        mod_api::SoundSource::Blocks,
        0.8,
        1.0,
    );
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

/// Both confirmed and live selections join at an overlap or a common face.
/// Edges and corners alone leave two separate components.
pub(crate) fn touches(a: GlueBox, b: GlueBox) -> bool {
    let mut gaps = 0;
    for i in 0..3 {
        let gap = i64::from(a.min[i].max(b.min[i])) - i64::from(a.max[i].min(b.max[i]));
        if gap > 1 {
            return false;
        }
        gaps += usize::from(gap == 1);
    }
    gaps <= 1
}

pub(crate) fn visit(parts: &[[Pos; 2]], start: usize, seen: &mut [bool]) {
    let mut queue = vec![start];
    seen[start] = true;
    while let Some(index) = queue.pop() {
        let [a, b] = parts[index];
        let current = GlueBox::span(a, b);
        for (i, &[a, b]) in parts.iter().enumerate() {
            if !seen[i] && touches(current, GlueBox::span(a, b)) {
                seen[i] = true;
                queue.push(i);
            }
        }
    }
}

fn selection(parts: &[[Pos; 2]], preview: bool) -> Vec<(GlueBox, bool)> {
    let mut joined = vec![false; parts.len()];
    if preview && !parts.is_empty() {
        // The first part is transient. Highlight the full component immediately,
        // even when the cursor bridges previously separate selections.
        visit(parts, 0, &mut joined);
    }
    parts
        .iter()
        .zip(joined)
        .map(|(&[a, b], live)| (GlueBox::span(a, b), live))
        .collect()
}

// Half-open grid rectangles. Clip only where another part reaches the
// plane, so the cost depends on the number of parts, not their volume.
#[derive(Clone, Copy)]
struct Rect {
    u: i64,
    v: i64,
    x: i64,
    y: i64,
}

impl Rect {
    fn on(zone: GlueBox, a: usize, b: usize) -> Self {
        Self {
            u: i64::from(zone.min[a]),
            v: i64::from(zone.min[b]),
            x: i64::from(zone.max[a]) + 1,
            y: i64::from(zone.max[b]) + 1,
        }
    }
    fn subtract(self, other: Self, out: &mut Vec<Self>) {
        let (u, v, x, y) = (
            self.u.max(other.u),
            self.v.max(other.v),
            self.x.min(other.x),
            self.y.min(other.y),
        );
        if u >= x || v >= y {
            out.push(self);
            return;
        }
        if self.u < u {
            out.push(Self { x: u, ..self });
        }
        if x < self.x {
            out.push(Self { u: x, ..self });
        }
        if self.v < v {
            out.push(Self { u, x, y: v, ..self });
        }
        if y < self.y {
            out.push(Self { u, x, v: y, ..self });
        }
    }
}

/// First surface wins coplanar ties (the live preview is first). Eliminate
/// internal faces even when a neighbouring patch covers only part of a face.
fn skin(parts: &[(GlueBox, bool)]) -> (Vec<WorldLine>, Vec<PipelineQuad>) {
    use std::collections::BTreeMap;
    let mut faces = Vec::new();
    let mut lines = Vec::new();
    // For each grid line sweep edge endpoints. Two coplanar patches cancel
    // on the shared interval, while a fold retains one outline, not two.
    let mut edges = BTreeMap::<(usize, [i64; 3]), Vec<(i64, u8, i32)>>::new();
    let mut patches = Vec::new();
    let mut next = Vec::new();
    for (index, &(zone, preview)) in parts.iter().enumerate() {
        for axis in 0..3 {
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            for upper in [false, true] {
                let plane = if upper {
                    i64::from(zone.max[axis]) + 1
                } else {
                    i64::from(zone.min[axis])
                };
                let outside = if upper { plane } else { plane - 1 };
                patches.clear();
                patches.push(Rect::on(zone, a, b));
                for (j, &(other, _)) in parts.iter().enumerate() {
                    let low = i64::from(other.min[axis]);
                    let high = i64::from(other.max[axis]) + 1;
                    let same = if upper { high == plane } else { low == plane };
                    if !(low <= outside && outside < high || j < index && same) {
                        continue;
                    }
                    let cut = Rect::on(other, a, b);
                    next.clear();
                    for p in patches.drain(..) {
                        p.subtract(cut, &mut next);
                    }
                    std::mem::swap(&mut patches, &mut next);
                    if patches.is_empty() {
                        break;
                    }
                }
                for &Rect { u, v, x, y } in &patches {
                    let point = |i, j| {
                        let mut p = [0_i64; 3];
                        p[axis] = plane;
                        p[a] = i;
                        p[b] = j;
                        p
                    };
                    let corners = [point(u, y), point(u, v), point(x, v), point(x, y)];
                    let width = (x - u) as f32;
                    let height = (y - v) as f32;
                    faces.push(PipelineQuad::new(
                        corners.map(|p| {
                            let mut p = p.map(|n| n as f64);
                            p[axis] += if upper { 0.003 } else { -0.003 };
                            p
                        }),
                        [[0., 0.], [0., height], [width, height], [width, 0.]],
                        if preview { 0xADFFE287 } else { 0xFFFFAC25 },
                    ));
                    for i in 0..4 {
                        let along = if i % 2 == 0 { b } else { a };
                        let mut base = corners[i];
                        let start = base[along];
                        let end = corners[(i + 1) % 4][along];
                        base[along] = 0;
                        let list = edges.entry((along, base)).or_default();
                        let bit = 1u8 << (2 * axis + usize::from(upper));
                        list.push((start.min(end), bit, i32::from(preview)));
                        list.push((start.max(end), bit, -i32::from(preview)));
                    }
                }
            }
        }
    }
    for ((axis, base), mut events) in edges {
        events.sort_unstable();
        let mut mask = 0u8;
        let mut live = 0;
        let mut last = events[0].0;
        for (at, bit, d) in events {
            if at > last && mask != 0 {
                let mut p = base.map(|v| v as f64);
                for k in 0..3 {
                    if (mask >> (2 * k)) & 3 == 1 {
                        p[k] -= 0.006;
                    }
                    if (mask >> (2 * k)) & 3 == 2 {
                        p[k] += 0.006;
                    }
                }
                p[axis] = last as f64;
                let mut q = p;
                q[axis] = at as f64;
                lines.push(WorldLine::new(
                    p,
                    q,
                    if live > 0 { 0xE8FFD257 } else { 0xD9FFAA24 },
                    2.,
                    WorldDepth::Tested,
                ));
            }
            mask ^= bit;
            live += d;
            last = at;
        }
    }
    (lines, faces)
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
    let occupied: std::collections::HashSet<_> = view
        .accepted
        .iter()
        .chain(&view.rejected)
        .copied()
        .collect();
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
                    if occupied.contains(&neighbor) {
                        continue;
                    }
                    // Bias only the normal. Extending either tangent beyond the
                    // cell boundary stacks translucent strips on adjoining faces.
                    let half = if d > 0. { 0.5 } else { -0.5 };
                    quads.push(WorldQuad::new(
                        [
                            point(origin, d, -0.5, -half),
                            point(origin, d, 0.5, -half),
                            point(origin, d, 0.5, half),
                            point(origin, d, -0.5, half),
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
    let mut parts = Vec::with_capacity(1 + view.zones.len());
    if let Some(first) = view.first {
        let end = match host.crosshair_target() {
            Some(mod_api::CrosshairTarget::Block { pos, .. }) => [pos.x, pos.y, pos.z],
            _ => first,
        };
        parts.push([first, end]);
    }
    let preview = view.first.is_some();
    parts.extend_from_slice(&view.zones);
    drop(guard);
    let (mut lines, mut faces) = skin(&selection(&parts, preview));
    let usage = event.draw.usage();
    lines.truncate(usage.line_capacity.saturating_sub(usage.lines) as usize);
    faces.truncate(usage.quad_capacity.saturating_sub(usage.quads) as usize);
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
        // The rejected cell touches the seed. Neither side draws the seam.
        assert_eq!(faces.iter().filter(|q| q.color == 0x7923EBC7).count(), 9);
        assert_eq!(faces.iter().filter(|q| q.color == 0x90FF4A5E).count(), 5);
        for face in &faces {
            let spans = [0, 1, 2].map(|i| {
                let coords = face.corners.map(|p| p[i]);
                coords.into_iter().fold(f64::NEG_INFINITY, f64::max)
                    - coords.into_iter().fold(f64::INFINITY, f64::min)
            });
            assert_eq!(spans.iter().filter(|&&s| s == 1.).count(), 2);
        }
        assert!(
            faces
                .iter()
                .flat_map(|q| q.corners)
                .flatten()
                .all(f64::is_finite)
        );
    }

    #[test]
    fn live_bridge_highlights_the_whole_union_and_leaves_diagonals_untouched() {
        let mut parts = [
            [[2, 0, 0]; 2], // live
            [[0, 0, 0]; 2],
            [[1, 0, 0]; 2],
            [[4, 0, 0], [3, 0, 0]],
            [[5, 1, 0]; 2],
        ];
        let colors = |parts: &[[Pos; 2]]| {
            selection(parts, true)
                .into_iter()
                .map(|(_, live)| live)
                .collect::<Vec<_>>()
        };
        assert_eq!(colors(&parts), [true, true, true, true, false]);
        let (lines, faces) = skin(&selection(&parts, true));
        assert_eq!(faces.iter().filter(|q| q.color == 0xFFFFAC25).count(), 6);
        assert!(
            !lines
                .iter()
                .any(|l| l.from[0] == l.to[0] && (0.1..4.9).contains(&l.from[0]))
        );
        parts[0] = [[3, 0, 0]; 2]; // overlap on the right only
        assert_eq!(colors(&parts), [true, false, false, true, false]);
        assert!(selection(&parts[1..], false).iter().all(|p| !p.1));
    }

    #[test]
    fn honey_surface_culls_partial_seams_and_overlapping_preview_without_filling_gaps() {
        let base = GlueBox::span([0; 3], [2, 0, 0]);
        let side = GlueBox::span([1, 0, 0], [1, 1, 0]);
        let duplicate = skin(&[(base, true), (base, false)]);
        assert_eq!(duplicate.0.len(), 12);
        assert_eq!(duplicate.1.len(), 6);
        assert!(duplicate.1.iter().all(|q| q.color == 0xADFFE287));
        for parts in [[(side, true), (base, false)], [(base, false), (side, true)]] {
            let (_, faces) = skin(&parts);
            assert_eq!(
                faces.iter().map(|q| q.uv[2][0] * q.uv[2][1]).sum::<f32>(),
                18.
            );
        }
        let (lines, faces) = skin(&[(base, false), (GlueBox::span([3, 0, 0], [3, 0, 0]), false)]);
        assert_eq!(
            faces.iter().map(|q| q.uv[2][0] * q.uv[2][1]).sum::<f32>(),
            18.
        );
        assert!(
            !lines
                .iter()
                .any(|l| l.from[0] == l.to[0] && (l.from[0] - 3.).abs() < 0.01)
        );
    }

    #[test]
    fn glue_mask_tiles_by_block_on_each_face_of_a_reversed_selection() {
        let (lines, faces) = skin(&[(GlueBox::span([4, 7, 8], [2, 6, 5]), true)]);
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
