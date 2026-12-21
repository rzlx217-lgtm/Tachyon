//! Plunger sockets are relative to the centre of their support block. Flights use world space.
use crate::solid::{self, RenderVessel};
use crate::spring::Anchor;
use aeronautics_physics::math::{Vec3, v_add, v_cross, v_len, v_len_sq, v_norm, v_scale, v_sub};
use mod_api::{ClientHost, SubmitCustomGeometryEvent, WorldDepth, WorldLine};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

pub(crate) const ITEM: &str = "simulated:plunger_launcher";
pub(crate) const RANGE: f64 = 64.;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shot {
    Flight { point: Vec3, velocity: Vec3 },
    Stuck { support: Anchor, offset: Vec3 },
}

impl Shot {
    pub(crate) fn valid(self) -> bool {
        match self {
            Self::Flight { point, velocity } => {
                point.iter().all(|x| x.abs() <= 30_000_000.) && v_len(velocity) <= 4.
            }
            Self::Stuck { support, offset } => {
                support.valid() && offset.iter().all(|x| x.abs() <= 2.)
            }
        }
    }

    pub(crate) fn tip(self) -> Vec3 {
        match self {
            Self::Flight { point, .. } => point,
            Self::Stuck { support, offset } => {
                v_add(support.pos.map(|i| f64::from(i) + 0.5), offset)
            }
        }
    }

    pub(crate) fn socket(self) -> Vec3 {
        match self {
            Self::Flight { .. } => self.tip(),
            Self::Stuck { support, .. } => v_add(self.tip(), v_scale(support.facing.unit(), 0.65)),
        }
    }

    fn render(self, vessels: &[RenderVessel], partial: f64) -> Option<[Vec3; 2]> {
        let mut points = [self.tip(), self.socket()];
        match self {
            Self::Flight { velocity, .. } => {
                points[0] = v_add(points[0], v_scale(velocity, partial));
                points[1] = v_sub(points[0], v_scale(v_norm(velocity), 0.65));
            }
            Self::Stuck {
                support: Anchor {
                    vessel: Some(id), ..
                },
                ..
            } => {
                let v = vessels.iter().find(|v| v.id == id)?;
                points =
                    points.map(|p| solid::to_world(v.position, v.orientation, v.center_of_mass, p));
            }
            _ => {}
        }
        points
            .iter()
            .flatten()
            .all(|n| n.is_finite())
            .then_some(points)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tether {
    pub(crate) id: u64,
    pub(crate) dimension: String,
    pub(crate) first: Shot,
    pub(crate) second: Option<Shot>,
}
impl Tether {
    pub(crate) fn valid(&self) -> bool {
        self.id != 0
            && (1..=255).contains(&self.dimension.len())
            && !self.dimension.contains(char::is_control)
            && self.first.valid()
            && self.second.is_none_or(Shot::valid)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Update {
    Reset,
    Put(Tether),
    Remove(u64),
}
impl Update {
    pub(crate) fn valid(&self) -> bool {
        match self {
            Self::Reset => true,
            Self::Remove(id) => *id != 0,
            Self::Put(t) => t.valid(),
        }
    }
}

static CLIENT: LazyLock<Mutex<HashMap<u64, Tether>>> = LazyLock::new(Mutex::default);
pub(crate) fn apply(update: Update) {
    let mut client = CLIENT.lock().unwrap_or_else(PoisonError::into_inner);
    match update {
        Update::Reset => client.clear(),
        Update::Remove(id) => {
            client.remove(&id);
        }
        Update::Put(t) => {
            client.insert(t.id, t);
        }
    }
}

fn geometry(lines: &mut Vec<WorldLine>, limit: usize, ends: [Option<[Vec3; 2]>; 2], camera: Vec3) {
    if !ends
        .iter()
        .flatten()
        .any(|p| v_len_sq(v_sub(p[0], camera)) <= 96. * 96.)
    {
        return;
    }
    let mut line = |a, b, color, width| {
        if lines.len() < limit {
            lines.push(WorldLine::new(a, b, color, width, WorldDepth::Tested));
        }
    };
    if let [Some([_, a]), Some([_, b])] = ends
        && v_len(v_sub(b, a)) <= RANGE + 4.
    {
        line(a, b, 0xffcbab73, 2.5);
    }
    for [tip, end] in ends.into_iter().flatten() {
        let axis = v_norm(v_sub(end, tip));
        let base = v_add(tip, v_scale(axis, 0.04));
        let neck = v_add(tip, v_scale(axis, 0.18));
        line(neck, end, 0xffc48649, 4.);
        let up = if axis[1].abs() < 0.9 {
            [0., 1., 0.]
        } else {
            [1., 0., 0.]
        };
        let side = v_scale(v_norm(v_cross(axis, up)), 0.14);
        let other = v_cross(axis, side);
        let mut last = v_add(base, side);
        for i in 1..=8 {
            let (s, c) = (std::f64::consts::FRAC_PI_4 * f64::from(i)).sin_cos();
            let p = v_add(base, v_add(v_scale(side, c), v_scale(other, s)));
            line(last, p, 0xffa3362b, 3.);
            if i % 2 == 0 {
                line(p, neck, 0xffdc5944, 3.);
            }
            last = p;
        }
    }
}

pub(crate) fn draw(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
    vessels: &[RenderVessel],
) {
    let usage = event.draw.usage();
    let limit = usage.line_capacity.saturating_sub(usage.lines) as usize;
    let mut lines = Vec::new();
    let partial = f64::from(event.view.partial_tick).clamp(0., 1.);
    let dim = host.dimension();
    {
        let client = CLIENT.lock().unwrap_or_else(PoisonError::into_inner);
        for tether in client.values().filter(|t| t.dimension == dim) {
            if lines.len() >= limit {
                break;
            }
            let ends = [Some(tether.first), tether.second]
                .map(|s| s.and_then(|s| s.render(vessels, partial)));
            geometry(&mut lines, limit, ends, event.view.camera);
        }
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::ServerMsg;
    #[test]
    fn packets_reject_out_of_bounds_flights_and_zero_ids() {
        let put = |velocity| {
            ServerMsg::Plunger(Update::Put(Tether {
                id: 4,
                dimension: "minecraft:overworld".into(),
                first: Shot::Flight {
                    point: [1.; 3],
                    velocity,
                },
                second: None,
            }))
        };
        let msg = put([0., 0., 1.35]);
        assert_eq!(ServerMsg::decode(&msg.encode()), Some(msg));
        assert_eq!(ServerMsg::decode(&put([100.; 3]).encode()), None);
        assert_eq!(
            ServerMsg::decode(&ServerMsg::Plunger(Update::Remove(0)).encode()),
            None
        );
        assert_eq!(ServerMsg::decode(&[20; 2049]), None);
    }
    #[test]
    fn flight_draws_a_cup_and_handle_within_the_line_budget() {
        let shot = Shot::Flight {
            point: [0.; 3],
            velocity: [1., 0., 0.],
        };
        let points = shot.render(&[], 0.5).unwrap();
        assert_eq!(points[0], [0.5, 0., 0.]);
        assert!((points[1][0] + 0.15).abs() < 1e-8);
        let mut lines = vec![];
        geometry(&mut lines, 5, [Some(points), None], [0.; 3]);
        assert_eq!(lines.len(), 5);
        geometry(&mut lines, 50, [Some(points), None], [1000.; 3]);
        assert_eq!(lines.len(), 5);
    }
}
