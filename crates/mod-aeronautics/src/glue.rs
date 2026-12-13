//! Honey Glue selection and nearby outlines. Only the server owns glue; the
//! client draws its last nearby selection and updates the second corner locally.
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::net::{ACTION_GLUE_VIEW, PAYLOAD_ID, PilotPacket};
use aeronautics_physics::{PilotInput, Pos};
use create_kinetics::rules::super_glue::GlueBox;
use mod_api::{
    ClientHost, EquipmentSlot, Host, Identifier, LevelRef, ParticleKey, ParticleOptions, PayloadBytes,
    PayloadId, PipelineBlend, PipelineQuad, PipelineTexture, PlayerRef, RenderPipeline, ServerHost,
    SubmitCustomGeometryEvent, WorldDepth, WorldLine,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlueView {
    pub dimension: String,
    pub zones: Vec<[Pos; 2]>,
    pub first: Option<Pos>,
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
    RenderPipeline::new(id.clone(), id.clone(), PipelineBlend::Translucent, WorldDepth::Tested)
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

fn draw_zone(zone: GlueBox, preview: bool, lines: &mut Vec<WorldLine>, faces: &mut Vec<PipelineQuad>) {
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
                [corner(lo[a], hi[b]), corner(lo[a], lo[b]), corner(hi[a], lo[b]), corner(hi[a], hi[b])],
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

pub fn draw(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let guard = VIEW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(view) = guard.as_ref().filter(|v| v.dimension == host.dimension()) else {
        return;
    };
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

    #[test]
    fn glue_mask_tiles_by_block_on_each_face_of_a_reversed_selection() {
        let mut faces = Vec::new();
        let mut lines = Vec::new();
        draw_zone(GlueBox::span([4, 7, 8], [2, 6, 5]), true, &mut lines, &mut faces);
        assert_eq!(faces.len(), 6);
        assert_eq!(lines.len(), 12);
        let mut spans: Vec<_> = faces.iter().map(|face| {
            let [u, v] = face.uv[2];
            let [p, q, r, _] = face.corners;
            let length = |a: [f64; 3], b: [f64; 3]| {
                (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f64>().round() as u32
            };
            assert_eq!([u as u32, v as u32], [length(q, r), length(p, q)]);
            (u as u32) * (v as u32)
        }).collect();
        spans.sort_unstable();
        assert_eq!(spans, [6, 6, 8, 8, 12, 12]);
    }
}
