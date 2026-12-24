//! Simulated's inductor uses one unsided Create panel on either grid.
use crate::{
    guide, interact,
    net::{self, ClientMsg},
    server::inductor,
    solid,
};
use aeronautics_physics::{
    Pos,
    math::{v_add, v_len, v_sub},
};
use create_kinetics::rules::{
    contraption::State,
    value_box::{Props, Slot},
    value_box_board::{Behaviour, Settings, Values, inductor_text},
    value_box_input::{Held, Hold},
};
use mod_api::{
    ClientHost, CrosshairTarget, EquipmentSlot, PayloadBytes, PayloadId, SubmitCustomGeometryEvent,
    WorldDepth, WorldLine,
};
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

fn vessel_panel(
    dimension: &'static str,
    vessels: &[solid::RenderVessel],
    hit: &interact::VesselHit,
) -> Option<Panel> {
    if hit.block_id != inductor::BLOCK || !interact::inductor_panel(hit.local, hit.local_point) {
        return None;
    }
    let block = vessels
        .iter()
        .find(|v| v.id == hit.vessel_id)?
        .blocks
        .get(hit.block_index)?;
    Some(Panel {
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
    })
}

// Input uses the latest tick pose. The outline uses the same interpolated
// vessels as the renderer, including any nearer hull that hides the panel.
fn aim(host: &dyn ClientHost, frame: Option<&[solid::RenderVessel]>) -> Option<Panel> {
    if !host.playing() || !host.window_focused() || solid::local_pilot_vessel_id().is_some() {
        return None;
    }
    let dimension = host.dimension();
    let crosshair = host.crosshair_target();
    let terrain = match &crosshair {
        Some(CrosshairTarget::Block { pos, state, hit }) => {
            let pos = [pos.x, pos.y, pos.z];
            if interact::inductor_panel(pos, hit.point) {
                host.block_state_string(*state)
                    .filter(|s| s.split('[').next() == Some(inductor::BLOCK))
                    .map(|s| (pos, s))
            } else {
                None
            }
        }
        _ => None,
    };
    if terrain.is_none() && !solid::has_inductors_in(dimension) {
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
    let (eye, look) = interact::player_eye_and_look(host, player)?;
    let reach: f64 = if player.is_creative(host) == Some(true) {
        5.
    } else {
        4.5
    };
    let distance = match crosshair {
        Some(CrosshairTarget::Block { hit, .. }) => v_len(v_sub(hit.point, eye)),
        Some(CrosshairTarget::Entity { point, .. }) => v_len(v_sub(point, eye)),
        _ => f64::INFINITY,
    };
    let latest;
    let vessels = match frame {
        Some(v) => v,
        None => {
            latest = solid::render_vessels(dimension, 1.);
            &latest
        }
    };
    if let Some(hit) = guide::aboard(vessels, eye, look, reach.min(distance)) {
        return vessel_panel(dimension, vessels, &hit);
    }
    let (pos, text) = terrain?;
    if distance > reach {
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

static HOVER: Mutex<Option<Panel>> = Mutex::new(None);

fn outline(target: Target, vessels: &[solid::RenderVessel]) -> Option<[WorldLine; 4]> {
    let support = if target.vessel_id == 0 {
        None
    } else {
        Some(vessels.iter().find(|v| v.id == target.vessel_id)?)
    };
    // The square is invariant under the four horizontal facing rotations.
    // Lift from the 5.5/16 hit centre to just above the 6/16 coil surface.
    let pose = Slot::Inductor.pose(
        &Props::new(inductor::BLOCK, &|_| None),
        create_kinetics::Dir::Up,
    )?;
    let corners = pose
        .corners(0.5, (0.375 + 1. / 512. - pose.offset[1]) / pose.scale)
        .map(|corner| {
            let local = v_add(target.pos.map(f64::from), corner);
            support.map_or(local, |v| {
                solid::to_world(v.position, v.orientation, v.center_of_mass, local)
            })
        });
    Some(std::array::from_fn(|i| {
        WorldLine::new(
            corners[i],
            corners[(i + 1) % 4],
            0xFFFFFFFF,
            2.,
            WorldDepth::Tested,
        )
    }))
}

pub(crate) fn draw(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
    vessels: &[solid::RenderVessel],
) {
    let panel = aim(host, Some(vessels));
    *HOVER.lock().unwrap_or_else(PoisonError::into_inner) = panel;
    if let Some(lines) = panel.and_then(|p| outline(p.target, vessels)) {
        let _ = event.draw.lines(&lines);
    }
}

pub(crate) fn hud(host: &dyn ClientHost, draw: &mut dyn mod_api::DrawContext) {
    let Some(panel) = HOVER.lock().unwrap_or_else(PoisonError::into_inner).take() else {
        return;
    };
    if !host.playing() || host.dimension() != panel.target.dimension {
        return;
    }
    let tr = |key: &str| host.translate(key).unwrap_or_else(|| key.to_owned());
    let value = inductor_text(panel.ticks, panel.inverted, &tr);
    let title = format!("{}  {value}", tr(LABEL));
    let detail = tr("tachyon_aeronautics.inductor.edit");
    crate::render::help_panel(draw, &title, &detail, 0xFFFBDC7D, 5.);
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
    *HOVER.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

pub(crate) fn use_key(host: &dyn ClientHost, press: bool) -> bool {
    if active().is_some() {
        return true;
    }
    if press && let Some(panel) = aim(host, None) {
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
        aim(host, None)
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
    fn rolled_vessel_panel_reads_the_snapshot_and_outlines_the_coil_in_world_space() {
        use aeronautics_physics::{BlockCell, Facing};
        use std::sync::Arc;
        let mut blocks =
            net::render_blocks_from(&[BlockCell::new([0; 3], inductor::BLOCK, Facing::North)]);
        let block = &mut blocks[0];
        block.shape = Some(
            vec![
                [0., 0., 0., 1., 0.125, 1.],
                [0.25, 0.125, 0.3125, 0.75, 0.375, 0.6875],
            ]
            .into(),
        );
        block.state =
            Some("simulated:redstone_inductor[facing=north,inverted=true,powered=false]".into());
        block.inductor_interval = Some(1200);
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let vessels = [solid::RenderVessel {
            id: 9,
            // World centre of mass is the origin plus [0.5; 3], here [4, 6, 7].
            position: [3.5, 5.5, 6.5],
            orientation: [h, 0., 0., h],
            center_of_mass: [0.5; 3],
            drives: Arc::default(),
            name: Arc::from(""),
            engine_rpm: 0.,
            burner_heat: 0,
            propeller_angle: 0.,
            wheel_visuals: vec![],
            cannons: Default::default(),
            blocks: Arc::new(blocks),
        }];
        let cast = |y, reach| guide::aboard(&vessels, [2., y, 7.], [1., 0., 0.], reach);
        assert!(cast(6., 2.).is_none());
        let plate = cast(6.4, 3.).unwrap();
        assert!(vessel_panel(DIM, &vessels, &plate).is_none());
        let panel = vessel_panel(DIM, &vessels, &cast(6., 3.).unwrap()).unwrap();
        assert_eq!(panel.ticks, 1200);
        assert!(panel.inverted);
        assert!(outline(panel.target, &[]).is_none());
        let lines = outline(panel.target, &vessels).unwrap();
        for (i, line) in lines.iter().enumerate() {
            let [x, y, z] = line.from;
            assert!((4.12..4.125).contains(&x));
            assert!(((y - 6.).abs() - 0.25).abs() < 1e-9 && ((z - 7.).abs() - 0.25).abs() < 1e-9);
            assert_eq!(line.to, lines[(i + 1) % 4].from);
            assert!((v_len(v_sub(line.to, line.from)) - 0.5).abs() < 1e-9);
            assert_eq!(line.depth, WorldDepth::Tested);
        }
    }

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
