//! Placement guide for a first endpoint stored on the held hose.
//! The server still checks manifold, inventory and ownership on click.
use super::*;
use crate::server::aviate::{
    hose::{self, Kind},
    hose_selection::{self, Selection},
};
use aeronautics_physics::Pos;
use mod_api::{CrosshairTarget, EquipmentSlot};

fn candidate(selection: &Selection, vessel: Option<u64>, pos: Pos, kind: Kind) -> Option<u8> {
    let offset = [0, 1, 2].map(|i| pos[i].saturating_sub(selection.pos[i]));
    if vessel != selection.vessel || !hose::valid_offset(offset) {
        return None;
    }
    match (selection.port, kind) {
        (1, Kind::Engine) => Some(7),
        (1, Kind::Hook) => Some(0),
        (0 | 7, Kind::Hook | Kind::Radiator) => Some(1),
        _ => None,
    }
}

fn guide(
    host: &dyn ClientHost,
    vessels: &[solid::RenderVessel],
    spans: &[hose_visual::Span],
    partial: f32,
) -> Option<Curve> {
    if !host.playing() {
        return None;
    }
    let player = host.local_player()?;
    let entity = player.entity();
    let held = host
        .living(entity)?
        .equipment(host, EquipmentSlot::MainHand)?;
    if held.item().id(host) != "create_aviate:fuel_hose"
        || entity.is_shift_key_down(host) == Some(true)
    {
        return None;
    }
    let selected = hose_selection::read(&held).ok()??;
    if selected.dimension != host.dimension() {
        return None;
    }
    let (eye, look) = crate::interact::client_eye_and_look(host, player, vessels)?;
    let reach: f64 = if player.is_creative(host) == Some(true) {
        5.
    } else {
        4.5
    };
    let (reach, ground) = match host.crosshair_target() {
        Some(CrosshairTarget::Block { pos, hit, .. }) => {
            let d = v_len(v_sub(hit.point, eye));
            (reach.min(d), (d <= reach).then_some([pos.x, pos.y, pos.z]))
        }
        Some(CrosshairTarget::Entity { point, .. }) => (reach.min(v_len(v_sub(point, eye))), None),
        _ => (reach, None),
    };
    let (grid, pos) =
        if let Some((hit, _)) = crate::guide::aboard_at(vessels, eye, look, reach, partial) {
            (
                Some(vessels.iter().position(|v| v.id == hit.vessel_id)?),
                hit.local,
            )
        } else {
            (None, ground?)
        };
    let vessel = grid.map(|i| &vessels[i]);
    if selected.vessel != vessel.map(|v| v.id) {
        return None;
    }
    let block = |p: Pos| {
        if let Some(v) = vessel {
            let b = v.blocks.iter().find(|b| b.local == p)?;
            return Some((b.block_id.clone(), b.facing));
        }
        let level = host.level(host.dimension())?;
        if !level.is_loaded(host, p) {
            return None;
        }
        let id = level.block(host, p)?.id(host);
        let facing = level
            .block_property(host, p, "facing")
            .as_deref()
            .and_then(Facing::from_name)
            .unwrap_or(Facing::North);
        Some((id, facing))
    };
    let (id, facing) = block(pos)?;
    let port = candidate(&selected, vessel.map(|v| v.id), pos, hose::kind(&id)?)?;
    let occupied = |p, n| {
        spans
            .iter()
            .any(|span| span.vessel == grid && span.ends.iter().any(|e| e.pos == p && e.port == n))
    };
    if occupied(pos, port) || occupied(selected.pos, selected.port) {
        return None;
    }
    let end = hose_visual::endpoint(pos, id, facing, port)?;
    let (id, facing) = block(selected.pos)?;
    let start = hose_visual::endpoint(selected.pos, id, facing, selected.port)?;
    let mut curve = Curve::new(anchor(&start)?, anchor(&end)?)?;
    if let Some(v) = vessel {
        curve.place(
            solid::render_origin(v.id, v.position),
            v.orientation,
            v.center_of_mass,
        );
    }
    Some(curve)
}

pub(super) fn draw(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
    vessels: &[solid::RenderVessel],
    spans: &[hose_visual::Span],
) {
    let Some(curve) = guide(host, vessels, spans, event.view.partial_tick) else {
        return;
    };
    let usage = event.draw.usage();
    let room = usage.line_capacity.saturating_sub(usage.lines) as usize;
    if room < 2 {
        return;
    }
    let lines: Vec<_> = curve
        .pieces(curve.segments.min(64).min(room * 2))
        .step_by(2)
        .map(|(a, b)| WorldLine::new(a, b, 0xffffc554, 2., WorldDepth::Tested))
        .collect();
    let _ = event.draw.lines(&lines);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_accepts_opposite_ports_only_on_the_selected_grid_within_range() {
        let mut selected = Selection {
            dimension: "minecraft:overworld".into(),
            vessel: Some(7),
            pos: [0; 3],
            port: 1,
        };
        let target = |s: &Selection, kind| candidate(s, Some(7), [32, 0, 0], kind);
        assert_eq!(target(&selected, Kind::Engine), Some(7));
        assert_eq!(target(&selected, Kind::Hook), Some(0));
        assert_eq!(target(&selected, Kind::Radiator), None);
        for grid in [None, Some(8)] {
            assert_eq!(candidate(&selected, grid, [1, 0, 0], Kind::Engine), None);
        }
        for pos in [[0; 3], [32, 1, 0], [i32::MIN, 0, 0]] {
            assert_eq!(candidate(&selected, Some(7), pos, Kind::Engine), None);
        }
        selected.port = 7;
        assert_eq!(target(&selected, Kind::Hook), Some(1));
        assert_eq!(target(&selected, Kind::Radiator), Some(1));
        assert_eq!(target(&selected, Kind::Engine), None);
    }
}
