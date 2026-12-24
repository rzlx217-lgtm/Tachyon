//! Simulated's inductor uses one unsided Create panel on either grid.
use crate::{
    guide, interact,
    net::{self, ClientMsg},
    server::inductor,
    solid,
};
use aeronautics_physics::{
    Pos,
    math::{v_len, v_sub},
};
use create_kinetics::rules::{
    contraption::State,
    value_box_board::{Behaviour, Settings, Values},
    value_box_input::{Held, Hold},
};
use mod_api::{ClientHost, CrosshairTarget, EquipmentSlot, PayloadBytes, PayloadId};
use std::sync::{
    Mutex, PoisonError,
    mpsc::{Receiver, TryRecvError},
};

const LABEL: &str = "create.logistics.redstone_interval";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    dimension: &'static str,
    vessel_id: u64,
    pos: Pos,
}

impl Target {
    fn message(self, settings: Option<Settings>) -> ClientMsg {
        ClientMsg::Inductor {
            vessel_id: self.vessel_id,
            pos: self.pos,
            settings,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Panel {
    target: Target,
    inverted: bool,
    ticks: i32,
}

fn aim(host: &dyn ClientHost) -> Option<Panel> {
    if !host.playing() || !host.window_focused() || solid::local_pilot_vessel_id().is_some() {
        return None;
    }
    let player = host.local_player()?;
    if player.is_secondary_use_active(host) == Some(true) || player.may_build(host) != Some(true) {
        return None;
    }
    let held = host
        .living(player.entity())?
        .equipment(host, EquipmentSlot::MainHand)
        .map(|stack| stack.item().id(host))
        .unwrap_or_default();
    if held == "create:wrench" || !crate::assembler::can_pull(&held, false) {
        return None;
    }
    let dimension = host.dimension();
    let (eye, look) = interact::player_eye_and_look(host, player)?;
    let reach: f64 = if player.is_creative(host) == Some(true) {
        5.
    } else {
        4.5
    };
    let crosshair = host.crosshair_target();
    let distance = match &crosshair {
        Some(CrosshairTarget::Block { hit, .. }) => v_len(v_sub(hit.point, eye)),
        Some(CrosshairTarget::Entity { point, .. }) => v_len(v_sub(*point, eye)),
        _ => f64::INFINITY,
    };
    if solid::has_vessels_in(dimension) {
        let vessels = solid::render_vessels(dimension, 1.);
        if let Some(hit) = guide::aboard(&vessels, eye, look, reach.min(distance)) {
            if hit.block_id != inductor::BLOCK
                || !interact::inductor_panel(hit.local, hit.local_point)
            {
                return None;
            }
            let block = vessels
                .iter()
                .find(|v| v.id == hit.vessel_id)?
                .blocks
                .get(hit.block_index)?;
            return Some(Panel {
                target: Target {
                    dimension,
                    vessel_id: hit.vessel_id,
                    pos: hit.local,
                },
                inverted: block
                    .state
                    .as_deref()
                    .is_some_and(|s| State::parse(s).flag("inverted")),
                ticks: block.inductor_interval.unwrap_or(10),
            });
        }
    }
    let CrosshairTarget::Block { pos, state, hit } = crosshair? else {
        return None;
    };
    let pos = [pos.x, pos.y, pos.z];
    if distance > reach || !interact::inductor_panel(pos, hit.point) {
        return None;
    }
    let text = host.block_state_string(state)?;
    if text.split('[').next() != Some(inductor::BLOCK) {
        return None;
    }
    let ticks = host
        .block_entity(host.level(dimension)?, pos)
        .and_then(|be| be.data(host))
        .map_or(10, |data| inductor::interval(&data));
    Some(Panel {
        target: Target {
            dimension,
            vessel_id: 0,
            pos,
        },
        inverted: State::parse(&text).flag("inverted"),
        ticks,
    })
}

enum Interaction {
    Holding(Target, Hold),
    Board(Target, Receiver<Settings>),
    // Consume repeats until release even when the ray leaves the panel.
    Cancelled,
}

static ACTIVE: Mutex<Option<Interaction>> = Mutex::new(None);
fn active() -> std::sync::MutexGuard<'static, Option<Interaction>> {
    ACTIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn clear() {
    *active() = None;
}

pub(crate) fn use_key(host: &dyn ClientHost, press: bool) -> bool {
    if active().is_some() {
        return true;
    }
    if press && let Some(panel) = aim(host) {
        *active() = Some(Interaction::Holding(panel.target, Hold::start()));
        return true;
    }
    false
}

impl Interaction {
    fn advance(
        self,
        dimension: &str,
        down: bool,
        panel: Option<Panel>,
        open: impl FnOnce(Panel) -> Option<Receiver<Settings>>,
    ) -> (Option<Self>, Option<ClientMsg>) {
        match self {
            Self::Holding(target, mut hold) => {
                let same = panel.filter(|p| p.target == target);
                match hold.tick(same.is_some(), down) {
                    Held::Waiting => (Some(Self::Holding(target, hold)), None),
                    Held::Short => (None, Some(target.message(None))),
                    Held::Cancelled => (down.then_some(Self::Cancelled), None),
                    Held::Open => (
                        Some(
                            same.and_then(open)
                                .map_or(Self::Cancelled, |rx| Self::Board(target, rx)),
                        ),
                        None,
                    ),
                }
            }
            Self::Cancelled => (down.then_some(Self::Cancelled), None),
            Self::Board(target, rx) if target.dimension == dimension => match rx.try_recv() {
                Ok(choice) => (None, Some(target.message(Some(choice)))),
                Err(TryRecvError::Empty) => (Some(Self::Board(target, rx)), None),
                Err(TryRecvError::Disconnected) => (None, None),
            },
            Self::Board(..) => (None, None),
        }
    }
}

pub(crate) fn tick(host: &mut dyn ClientHost) {
    let Some(action) = active().take() else {
        return;
    };
    if !host.window_focused() || host.local_player().is_none() {
        return;
    }
    let down = matches!(host.mapping("key.use"), Ok(Some(m)) if m.down);
    let panel = if matches!(action, Interaction::Holding(..)) {
        aim(host)
    } else {
        None
    };
    let (next, message) = action.advance(host.dimension(), down, panel, |p| {
        let values = Values {
            scroll: p.ticks,
            ..Default::default()
        };
        mod_create::open_value_board(
            host,
            Behaviour::Inductor {
                inverted: p.inverted,
            },
            &values,
            LABEL,
        )
    });
    *active() = next;
    if let Some(msg) = message {
        let _ = host.send_payload_to_server(
            &PayloadId(net::PAYLOAD_ID.to_owned()),
            PayloadBytes(msg.encode()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    const DIM: &str = "minecraft:overworld";
    const TARGET: Target = Target {
        dimension: DIM,
        vessel_id: 8,
        pos: [4, 2, -3],
    };
    const PANEL: Panel = Panel {
        target: TARGET,
        inverted: true,
        ticks: 1200,
    };

    #[test]
    fn release_before_six_ticks_toggles_once_and_a_changed_grid_cancels_the_hold() {
        let start = || Interaction::Holding(TARGET, Hold::start());
        let mut input = start();
        for _ in 0..5 {
            let (next, msg) = input.advance(DIM, true, Some(PANEL), |_| unreachable!());
            assert!(msg.is_none());
            input = next.unwrap();
        }
        let (next, msg) = input.advance(DIM, false, Some(PANEL), |_| unreachable!());
        assert!(next.is_none());
        assert_eq!(
            msg,
            Some(ClientMsg::Inductor {
                vessel_id: 8,
                pos: [4, 2, -3],
                settings: None
            })
        );
        let world = Panel {
            target: Target {
                vessel_id: 0,
                ..TARGET
            },
            ..PANEL
        };
        let (next, msg) = start().advance(DIM, true, Some(world), |_| unreachable!());
        assert!(msg.is_none());
        let (next, msg) = next
            .unwrap()
            .advance(DIM, false, Some(PANEL), |_| unreachable!());
        assert!(next.is_none() && msg.is_none());
    }

    #[test]
    fn sixth_tick_opens_current_interval_and_only_confirmation_sends_a_selection() {
        for (confirm, dim) in [(false, DIM), (true, DIM), (true, "minecraft:the_nether")] {
            let (tx, rx) = mpsc::channel();
            let mut rx = Some(rx);
            let mut input = Interaction::Holding(TARGET, Hold::start());
            for tick in 1..=6 {
                let current = Panel {
                    ticks: 20 * tick,
                    ..PANEL
                };
                let (next, msg) = input.advance(DIM, true, Some(current), |p| {
                    assert_eq!(tick, 6);
                    assert_eq!(p.ticks, 120);
                    assert!(p.inverted);
                    rx.take()
                });
                assert!(msg.is_none());
                input = next.unwrap();
            }
            assert!(rx.is_none());
            let (next, msg) = input.advance(DIM, false, None, |_| unreachable!());
            assert!(msg.is_none());
            let choice = Settings { row: 1, value: 45 };
            if confirm {
                tx.send(choice).unwrap();
            }
            drop(tx);
            let (next, msg) = next.unwrap().advance(dim, false, None, |_| unreachable!());
            assert!(next.is_none());
            assert_eq!(
                msg,
                (confirm && dim == DIM).then_some(ClientMsg::Inductor {
                    vessel_id: 8,
                    pos: [4, 2, -3],
                    settings: Some(choice)
                })
            );
        }
    }
}
