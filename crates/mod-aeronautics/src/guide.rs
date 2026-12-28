//! Measure against the same interpolated endpoints as the world preview. The server
//! still validates ownership, reach, block support and placement at interaction time.
use crate::{
    interact,
    rope::{self, Holder},
    solid::{self, RenderVessel},
    spring::{self, Anchor},
};
use aeronautics_physics::Pos;
use aeronautics_physics::math::{Vec3, v_add, v_len, v_scale, v_sub};
use create_kinetics::{Dir, rules::contraption::State};
use mod_api::{ClientHost, CrosshairTarget, DrawContext, EquipmentSlot};
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy)]
pub(crate) enum Aim {
    Rope {
        hand: Vec3,
        target: Option<Holder>,
        cut: bool,
    },
    Spring {
        target: Option<Anchor>,
        existing: Option<(Option<u64>, Pos)>,
        wrench: bool,
    },
}

pub(crate) fn aboard(
    vessels: &[RenderVessel],
    eye: Vec3,
    look: Vec3,
    reach: f64,
) -> Option<interact::VesselHit> {
    aboard_at(vessels, eye, look, reach, 0.).map(|(hit, _)| hit)
}

/// Pick against the rotor phase used by the renderer, keeping the exact transform
/// for dependent geometry such as the next sail in a rotating row.
pub(crate) fn aboard_at(
    vessels: &[RenderVessel],
    eye: Vec3,
    look: Vec3,
    reach: f64,
    partial: f32,
) -> Option<(interact::VesselHit, Option<solid::RotorTransform>)> {
    if !reach.is_finite() || reach <= 0.0 {
        return None;
    }
    let far = v_add(eye, v_scale(look, reach));
    let mut best = None;
    let mut rotor = None;
    for v in vessels {
        let local = |p| solid::to_local(v.position, v.orientation, v.center_of_mass, p);
        let blocks = v.blocks.iter().map(|b| {
            (
                b.local,
                b.block_id.as_str(),
                b.shape.as_deref().map(std::borrow::Cow::Borrowed),
                b.state.as_deref(),
            )
        });
        let rotors = solid::rotor_transforms(v, partial);
        interact::raycast_rotors(
            &mut best,
            v.id,
            local(eye),
            local(far),
            reach,
            &rotors,
            blocks,
        );
        if let Some(hit) = &mut best
            && hit.vessel_id == v.id
        {
            // A separate tip is only a snapshot block. Keep the actual surface
            // point but address the same cargo slot as the server ray.
            if hit.block_id == crate::server::dock::HEAD {
                let back = v.blocks[hit.block_index].facing.unit();
                let parent = [0, 1, 2].map(|k| hit.local[k].saturating_add(back[k] as i32));
                if let Some((i, base)) = v.blocks.iter().enumerate().find(|(_, b)| {
                    b.local == parent
                        && b.block_id == aeronautics_physics::docking::CONNECTOR
                        && b.facing.unit() == back.map(|n| -n)
                }) {
                    hit.block_index = i;
                    hit.local = parent;
                    hit.block_id.clone_from(&base.block_id);
                }
            }
            rotor = rotors.get(&hit.block_index).copied();
        }
    }
    Some((best?, rotor))
}

pub(crate) fn aim(host: &dyn ClientHost, vessels: &[RenderVessel]) -> Option<Aim> {
    if !host.playing() || solid::local_pilot_vessel_id().is_some() {
        return None;
    }
    let player = host.local_player()?;
    let held = host
        .living(player.entity())?
        .equipment(host, EquipmentSlot::MainHand)?
        .item()
        .id(host);
    let rope = match held.as_str() {
        rope::COUPLING | "minecraft:shears" => true,
        spring::BLOCK | "create:wrench" => false,
        _ => return None,
    };
    let (eye, look) = interact::client_eye_and_look(host, player, vessels)?;
    let mut reach: f64 = if player.is_creative(host) == Some(true) {
        5.
    } else {
        4.5
    };
    let mut target = None;
    let mut existing = None;
    let mut socket = None;
    match host.crosshair_target() {
        Some(CrosshairTarget::Entity { point, .. }) => reach = reach.min(v_len(v_sub(point, eye))),
        Some(CrosshairTarget::Block { pos, state, hit }) => {
            let d = v_len(v_sub(hit.point, eye));
            if d <= reach {
                reach = d;
                let pos = [pos.x, pos.y, pos.z];
                let text = host.block_state_string(state)?;
                if rope {
                    socket = Holder::from_state(None, pos, &State::parse(&text));
                } else if text.split('[').next() == Some(spring::BLOCK) {
                    existing = Some((None, pos));
                } else {
                    target = Anchor::on_face(None, pos, Dir::from_normal(hit.face)?);
                }
            }
        }
        _ => {}
    }
    // A nearer hull hides the world target even if its front block cannot be used.
    if let Some(hit) = aboard(vessels, eye, look, reach) {
        let id = Some(hit.vessel_id);
        if rope {
            let b = vessels
                .iter()
                .find(|v| v.id == hit.vessel_id)?
                .blocks
                .get(hit.block_index)?;
            socket = Holder::from_block(id, b.local, &b.block_id, b.facing);
        } else {
            existing = (hit.block_id == spring::BLOCK).then_some((id, hit.local));
            target = hit
                .cube_face()
                .and_then(|face| Anchor::on_face(id, hit.local, face));
        }
    }
    if rope {
        let mut hand = v_add(eye, v_scale(look, 0.65));
        hand[1] -= 0.25;
        Some(Aim::Rope {
            hand,
            target: socket,
            cut: held == "minecraft:shears",
        })
    } else {
        Some(Aim::Spring {
            target,
            existing,
            wrench: held == "create:wrench",
        })
    }
}

#[derive(Debug)]
pub(crate) struct Tip {
    pub title: &'static str,
    pub detail: &'static str,
    pub warning: bool,
    pub values: Vec<f64>,
}

impl Tip {
    pub fn new(title: &'static str, detail: &'static str, warning: bool) -> Self {
        Self {
            title,
            detail,
            warning,
            values: Vec::new(),
        }
    }
    pub fn measure(mut self, value: f64) -> Self {
        self.values.push(value);
        self
    }
}

// One world pass publishes at most one measurement. The HUD consumes it once,
// so switching tools or losing the target never leaves a stale reading.
static TIP: Mutex<Option<Tip>> = Mutex::new(None);
pub(crate) fn publish(tip: Option<Tip>) {
    *TIP.lock().unwrap_or_else(PoisonError::into_inner) = tip;
}

pub(crate) fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Some(tip) = TIP.lock().unwrap_or_else(PoisonError::into_inner).take() else {
        return;
    };
    let tr = |name| {
        let key = format!("tachyon_aeronautics.guide.{name}");
        host.translate(&key).unwrap_or(key)
    };
    let mut title = tr(tip.title);
    for value in tip.values {
        title = title.replacen("%s", &format!("{value:.2}"), 1);
    }
    let detail = tr(tip.detail);
    let color = if tip.warning { 0xFFFF8976 } else { 0xFF72F5D3 };
    crate::render::help_panel(draw, &title, &detail, color, 5.);
}
