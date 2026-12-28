//! Server-owned paired plungers. Only attached points participate in the force step.
use super::*;
use crate::plunger::{ITEM, RANGE, Shot, Tether, Update};
use crate::spring::Anchor;
use aeronautics_physics::math::{v_cross, v_dot, v_norm};
use aeronautics_physics::rope::{Point, plunger_pull};
use create_kinetics::rules::contraption::{rotate_dir, rotate_pos};
use mod_api::{Identifier, LevelRef};

type Fleet = HashMap<u64, ActiveVessel>;
const LAUNCH: &str = "simulated:item.plunger_launcher.fwoomp";
const PLACE: &str = "simulated:block.plunger.place";
const RELEASE: &str = "simulated:item.plunger_launcher.release";

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Pair {
    // Split for lossless round trips through serde_json::Value.
    owner: [u64; 2],
    pub(super) tether: Tether,
}

fn owner(uuid: u128) -> [u64; 2] {
    [(uuid >> 64) as u64, uuid as u64]
}

pub(super) fn read_pairs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Pair>, D::Error> {
    let rows = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(rows
        .into_iter()
        .filter_map(|r| serde_json::from_value(r).ok())
        .collect())
}

pub(super) fn validate_save(state: &mut State) {
    let mut ids = HashSet::new();
    state.plungers.retain(|pair| {
        let t = &pair.tether;
        t.valid()
            && t.second.is_some()
            && [Some(t.first), t.second].into_iter().flatten().all(|s| {
                s.vessel().is_none_or(|id| {
                    state
                        .vessels
                        .get(&id)
                        .is_some_and(|v| v.dimension == t.dimension)
                })
            })
            && ids.insert(t.id)
    });
    state.next_plunger = ids.into_iter().max().unwrap_or(0);
}

pub(super) fn login(host: &mut dyn ServerHost, uuid: u128) {
    let pairs = lock().plungers.clone();
    send_to_player(host, uuid, &ServerMsg::Plunger(Update::Reset));
    for p in pairs {
        send_to_player(host, uuid, &ServerMsg::Plunger(Update::Put(p.tether)));
    }
}

pub(super) fn release(host: &mut dyn ServerHost, uuid: u128) -> bool {
    let mut removed = Vec::new();
    lock().plungers.retain(|pair| {
        if pair.owner == owner(uuid) {
            removed.push(pair.tether.id);
            false
        } else {
            true
        }
    });
    let changed = !removed.is_empty();
    for id in removed {
        broadcast_msg(host, &ServerMsg::Plunger(Update::Remove(id)));
    }
    changed
}

impl Shot {
    fn vessel(self) -> Option<u64> {
        match self {
            Self::Flight { .. } => None,
            Self::Stuck { support, .. } => support.vessel,
        }
    }
    fn world_tip(self, vessels: &Fleet) -> Vec3 {
        let tip = self.tip();
        self.vessel()
            .and_then(|id| vessels.get(&id))
            .map_or(tip, |v| v.body.local_to_world(tip))
    }
    fn physics(self, vessels: &Fleet) -> Point<'_> {
        Point::new(
            self.vessel()
                .and_then(|id| vessels.get(&id))
                .map(|v| &v.body),
            self.socket(),
        )
    }
}

struct Scene<'a> {
    host: &'a dyn ServerHost,
    level: LevelRef,
    dim: &'a str,
    vessels: &'a Fleet,
    bottom: i32,
    height: i32,
}

fn block_center(pos: Pos) -> Vec3 {
    pos.map(|x| f64::from(x) + 0.5)
}

// Prefer the entering face at a corner. Work in the support's own grid.
fn contact(
    start: Vec3,
    delta: Vec3,
    pos: Pos,
    b: [f64; 6],
    vessel: Option<u64>,
    best: &mut Option<(f64, Shot)>,
) {
    let min = [0, 1, 2].map(|i| f64::from(pos[i]) + b[i]);
    let max = [0, 1, 2].map(|i| f64::from(pos[i]) + b[i + 3]);
    if (0..3).any(|i| min[i] >= max[i]) {
        return;
    }
    let Some(t) = crate::interact::ray_aabb(start, delta, 1., min, max) else {
        return;
    };
    if best.is_some_and(|(d, _)| d <= t) {
        return;
    }
    let point = v_add(start, v_scale(delta, t));
    let Some(dir) = Dir::ALL
        .into_iter()
        .filter(|d| v_dot(d.normal().map(f64::from), delta) < 0.)
        .min_by(|a, b| {
            let distance = |d: Dir| {
                let n = d.normal();
                let i = n.iter().position(|&x| x != 0).unwrap();
                (point[i] - if n[i] > 0 { max[i] } else { min[i] }).abs()
            };
            distance(*a).total_cmp(&distance(*b))
        })
    else {
        return;
    };
    let support = Anchor {
        vessel,
        pos,
        facing: Facing::from_name(dir.name()).unwrap(),
    };
    *best = Some((
        t,
        Shot::Stuck {
            support,
            offset: v_sub(point, block_center(pos)),
        },
    ));
}

impl Scene<'_> {
    fn active(&self, v: &ActiveVessel) -> bool {
        v.dimension == self.dim
            && vessel_active(self.host, self.level, &v.body, self.bottom, self.height)
    }
    fn world(&self, pos: Pos) -> Option<Option<BlockState>> {
        if !(self.bottom..self.bottom.saturating_add(self.height)).contains(&pos[1]) {
            return Some(None);
        }
        if !self.level.is_loaded(self.host, pos) {
            return None;
        }
        let state = self.level.block_state(self.host, pos)?;
        let air = matches!(
            self.host.block_state_string(state)?.as_str(),
            "minecraft:air" | "minecraft:void_air" | "minecraft:cave_air"
        );
        Some((!air).then_some(state))
    }
    // The outer None suspends flight at an unloaded cell. Divide long aim rays
    // into small spans so diagonal scans never visit the entire bounding cube.
    fn trace(&self, start: Vec3, delta: Vec3) -> Option<Option<(f64, Shot)>> {
        let mut best = None;
        let far = v_add(start, delta);
        for v in self.vessels.values().filter(|v| self.active(v)) {
            let body = &v.body;
            let origin = body.world_to_local(start);
            let ray = v_sub(body.world_to_local(far), origin);
            for cell in &body.blocks {
                for b in cell.shape.as_deref().unwrap_or(&[[0., 0., 0., 1., 1., 1.]]) {
                    contact(
                        origin,
                        ray,
                        cell.local,
                        b.map(f64::from),
                        Some(body.id),
                        &mut best,
                    );
                }
            }
        }
        let steps = v_len(delta).ceil().max(1.) as i32;
        let at = |i| {
            v_add(start, v_scale(delta, f64::from(i) / f64::from(steps))).map(|x| x.floor() as i32)
        };
        let mut unavailable = f64::INFINITY;
        for i in 0..steps {
            if best.is_some_and(|(d, _)| d < f64::from(i) / f64::from(steps)) {
                break;
            }
            let (a, b) = (at(i), at(i + 1));
            let span = |j: usize| a[j].min(b[j])..=a[j].max(b[j]);
            for x in span(0) {
                for y in span(1) {
                    for z in span(2) {
                        let pos = [x, y, z];
                        let min = pos.map(f64::from);
                        let Some(entry) =
                            crate::interact::ray_aabb(start, delta, 1., min, v_add(min, [1.; 3]))
                        else {
                            continue;
                        };
                        match self.world(pos) {
                            None => unavailable = unavailable.min(entry),
                            Some(None) => {}
                            Some(Some(state)) => {
                                let boxes = self.level.block_shape(
                                    self.host,
                                    state,
                                    pos,
                                    mod_api::BlockShapeKind::Collision,
                                )?;
                                for cube in boxes {
                                    contact(start, delta, pos, cube, None, &mut best);
                                }
                            }
                        }
                    }
                }
            }
        }
        (unavailable > best.map_or(1., |(t, _)| t)).then_some(best)
    }

    fn launch(&self, eye: Vec3, look: Vec3) -> Option<Shot> {
        if !eye.iter().all(|v| v.abs() < 30_000_000.) || !(0.99..1.01).contains(&v_len(look)) {
            return None;
        }
        let mut right = v_norm(v_cross(look, [0., 1., 0.]));
        if right == [0.; 3] {
            right = [-1., 0., 0.];
        }
        let barrel = v_add(
            v_scale(look, 1.5),
            v_add(v_scale(right, 0.825), v_scale(v_cross(right, look), -0.3)),
        );
        if let Some((_, shot)) = self.trace(eye, barrel)? {
            return Some(shot);
        }
        let point = v_add(eye, barrel);
        let aim = v_scale(look, 48.);
        let velocity = if let Some((t, _)) = self.trace(eye, aim).flatten() {
            v_scale(v_norm(v_sub(v_scale(aim, t), barrel)), 1.35)
        } else {
            look
        };
        Some(Shot::Flight { point, velocity })
    }

    fn step(&self, shot: Shot) -> Option<Shot> {
        match shot {
            Shot::Flight { point, velocity } => {
                if let Some((_, hit)) = self.trace(point, velocity)? {
                    return Some(hit);
                }
                let mut next = v_scale(velocity, 0.99);
                next[1] -= 0.03;
                Some(Shot::Flight {
                    point: v_add(point, velocity),
                    velocity: next,
                })
            }
            Shot::Stuck { support, .. } => {
                let mut tip = shot.tip();
                if let Some(id) = support.vessel {
                    let v = self.vessels.get(&id).filter(|v| self.active(v))?;
                    if v.body.blocks.iter().any(|b| b.local == support.pos) {
                        return Some(shot);
                    }
                    tip = v.body.local_to_world(tip);
                } else if self.world(support.pos)?.is_some() {
                    return Some(shot);
                }
                Some(Shot::Flight {
                    point: tip,
                    velocity: [0.; 3],
                })
            }
        }
    }
}

// Inventory's armor slots are numbered feet-to-head from 36 to 39.
const CHEST_SLOT: u32 = 38;
const SHOTS_PER_TANK: i32 = 100;

fn charged_backtank(host: &dyn ServerHost, slots: &[(u32, ItemStack)]) -> Option<ItemStack> {
    use create_kinetics::rules::backtank;
    let mut tank = slots
        .iter()
        .find(|(slot, _)| *slot == CHEST_SLOT)?
        .1
        .clone();
    if tank.count() != 1 || !backtank::is_backtank(&tank.item().id(host)) {
        return None;
    }
    let mut patch = tank.components()?.as_nbt().clone();
    let mod_api::Tag::Int(air) = patch.get_mut(&backtank::COMPONENT.into())? else {
        return None;
    };
    if *air <= 0 {
        return None;
    }
    *air = backtank::consume(
        *air,
        backtank::max_air(0),
        backtank::AIR_IN_BACKTANK / SHOTS_PER_TANK,
    );
    tank.set_components(patch).ok()?;
    Some(tank)
}

fn launcher(host: &dyn ServerHost, player: PlayerRef) -> Option<(u32, ItemStack)> {
    let key = host.item_key(&Identifier::parse(ITEM).ok()?)?;
    let slot = player.selected_slot(host)? as u32;
    player
        .inventory_slots(host)?
        .into_iter()
        .find(|(i, s)| *i == slot && s.item() == key)
}

pub(super) fn click(host: &mut dyn ServerHost, uuid: u128) {
    let Some(player) = host.player(uuid) else {
        return;
    };
    if player.is_secondary_use_active(host) == Some(true) {
        if release(host, uuid)
            && let Some(level) = host.level(&player_dim(host, player))
            && let Some(at) = player.entity().position(host)
        {
            let _ = level.play_sound(host, RELEASE, at, SoundSource::Players, 1., 1.);
        }
        tell_error(
            host,
            uuid,
            Text::translate("tachyon_aeronautics.plunger.cleared", vec![]),
        );
        return;
    }
    let Some((eye, look)) = super::pilot::eye_and_look(host, player) else {
        return;
    };
    fire(host, player, eye, look);
}

pub(super) fn fire(host: &mut dyn ServerHost, player: PlayerRef, eye: Vec3, look: Vec3) {
    let uuid = player.uuid();
    let dim = player_dim(host, player);
    let Some(level) = host.level(&dim).filter(|l| l.in_place(host)) else {
        return;
    };
    let Some(tick) = level.game_time(host) else {
        return;
    };
    let Some((bottom, height)) = level.height(host) else {
        return;
    };
    let mut state = lock();
    if !state.loaded
        || state
            .plunger_cooldown
            .get(&uuid)
            .is_some_and(|&until| tick < until)
    {
        return;
    }
    let Some((slot, mut stack)) = launcher(host, player) else {
        return;
    };
    let Some(creative) = player.has_infinite_materials(host) else {
        return;
    };
    let scene = Scene {
        host,
        level,
        dim: &dim,
        vessels: &state.vessels,
        bottom,
        height,
    };
    let Some(shot) = scene.launch(eye, look).filter(|s| s.valid()) else {
        return;
    };
    let pending = state.plungers.iter().position(|p| {
        p.owner == owner(uuid) && p.tether.dimension == dim && p.tether.second.is_none()
    });
    let Some(id) = state.next_plunger.checked_add(1) else {
        return;
    };
    if !creative {
        // Never silently break or split a legacy stack brought over from an old world.
        if stack.count() != 1 {
            return;
        }
        let Some(slots) = player.inventory_slots(host) else {
            return;
        };
        let (slot, replacement) = if let Some(tank) = charged_backtank(host, &slots) {
            (CHEST_SLOT, Some(tank))
        } else if stack.damage() >= 99 {
            (slot, None)
        } else {
            stack.set_damage(stack.damage() + 1);
            (slot, Some(stack))
        };
        if player.set_inventory_slot(host, slot, replacement).is_err() {
            return;
        }
    }
    let tether = if let Some(i) = pending {
        state.plungers[i].tether.second = Some(shot);
        state.plungers[i].tether.clone()
    } else {
        state.next_plunger = id;
        let tether = Tether {
            id,
            dimension: dim,
            first: shot,
            second: None,
        };
        state.plungers.push(Pair {
            owner: owner(uuid),
            tether: tether.clone(),
        });
        tether
    };
    state.plunger_cooldown.insert(
        uuid,
        tick.saturating_add(if pending.is_some() { 16 } else { 4 }),
    );
    let at = shot.world_tip(&state.vessels);
    drop(state);
    let _ = level.play_sound(host, LAUNCH, eye, SoundSource::Players, 1., 1.);
    // A nearby wall can intercept the barrel before the first flight tick.
    if matches!(shot, Shot::Stuck { .. }) {
        let _ = level.play_sound(host, PLACE, at, SoundSource::Players, 1., 1.);
    }
    broadcast_msg(host, &ServerMsg::Plunger(Update::Put(tether)));
}

pub(super) fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    bottom: i32,
    height: i32,
) {
    let mut updates = Vec::new();
    let mut sounds = Vec::new();
    {
        let mut state = lock();
        let State {
            vessels, plungers, ..
        } = &mut *state;
        plungers.retain_mut(|pair| {
            let t = &mut pair.tether;
            if t.dimension != dim {
                return true;
            }
            let remove = |updates: &mut Vec<_>| {
                updates.push(Update::Remove(t.id));
                false
            };
            let uuid = (u128::from(pair.owner[0]) << 64) | u128::from(pair.owner[1]);
            let Some(player) = host.player(uuid).filter(|p| player_dim(host, *p) == dim) else {
                return remove(&mut updates);
            };
            let scene = Scene {
                host,
                level,
                dim,
                vessels,
                bottom,
                height,
            };
            if t.second.is_none() && launcher(host, player).is_none() {
                return remove(&mut updates);
            }
            let Some(a) = scene.step(t.first) else {
                return true;
            };
            let b = if let Some(b) = t.second {
                let Some(next) = scene.step(b) else {
                    return true;
                };
                Some(next)
            } else {
                None
            };
            let p = a.physics(vessels);
            let other = if let Some(b) = b {
                b.physics(vessels).position
            } else {
                let Some(eye) = player.entity().position(host) else {
                    return remove(&mut updates);
                };
                eye
            };
            if !a.valid()
                || b.is_some_and(|b| !b.valid())
                || !(0.0..=RANGE).contains(&v_len(v_sub(other, p.position)))
            {
                return remove(&mut updates);
            }
            if let (Shot::Stuck { .. }, Some(b @ Shot::Stuck { .. })) = (a, b) {
                let pulls = plunger_pull([p, b.physics(vessels)], 0.05);
                for (end, pull) in [a, b].into_iter().zip(pulls) {
                    if let Some(v) = end.vessel().and_then(|id| vessels.get_mut(&id)) {
                        v.pending_impulse = v_add(v.pending_impulse, pull.linear);
                        v.pending_ang_impulse = v_add(v.pending_ang_impulse, pull.angular);
                    }
                }
            }
            if t.first != a || t.second != b {
                for (before, after) in std::iter::once((t.first, a)).chain(t.second.zip(b)) {
                    match (before, after) {
                        (Shot::Flight { .. }, Shot::Stuck { .. }) => {
                            sounds.push((PLACE, after.world_tip(vessels)));
                        }
                        (Shot::Stuck { .. }, Shot::Flight { point, .. }) => {
                            sounds.push((RELEASE, point));
                        }
                        _ => {}
                    }
                }
                t.first = a;
                t.second = b;
                updates.push(Update::Put(t.clone()));
            }
            true
        });
    }
    for (sound, at) in sounds {
        let _ = level.play_sound(host, sound, at, SoundSource::Players, 1., 1.);
    }
    for update in updates {
        broadcast_msg(host, &ServerMsg::Plunger(update));
    }
}

pub(super) struct Changes(Vec<Tether>);
impl Changes {
    pub(super) fn send(self, host: &mut dyn ServerHost) {
        for t in self.0 {
            broadcast_msg(host, &ServerMsg::Plunger(Update::Put(t)));
        }
    }
}

fn relocate(state: &mut State, mut f: impl FnMut(&str, &mut Anchor, &mut Vec3)) -> Changes {
    let mut changes = Vec::new();
    for p in &mut state.plungers {
        let t = &mut p.tether;
        let before = (t.first, t.second);
        for shot in std::iter::once(&mut t.first).chain(t.second.iter_mut()) {
            if let Shot::Stuck { support, offset } = shot {
                f(&t.dimension, support, offset);
            }
        }
        if before != (t.first, t.second) {
            changes.push(t.clone());
        }
    }
    Changes(changes)
}

pub(super) fn lift(
    state: &mut State,
    dim: &str,
    positions: &[Pos],
    body: &RigidContraption,
) -> Changes {
    relocate(state, |dimension, a, _| {
        if dimension == dim
            && a.vessel.is_none()
            && let Some(i) = positions.iter().position(|&p| p == a.pos)
        {
            a.pos = body.blocks[i].local;
            a.vessel = Some(body.id);
        }
    })
}

pub(super) fn transfer(state: &mut State, id: u64, target: Option<u64>, t: &Transform) -> Changes {
    relocate(state, |_, a, offset| {
        if a.vessel == Some(id) {
            a.vessel = target;
            a.pos = t.apply(a.pos);
            a.facing = Facing::from_name(rotate_dir(a.dir(), t.axis, t.quarters).name()).unwrap();
            let mut rotated = [0.; 3];
            for i in 0..3 {
                let mut axis = [0; 3];
                axis[i] = 1;
                let basis = rotate_pos(axis, t.axis, t.quarters).map(f64::from);
                rotated = v_add(rotated, v_scale(basis, offset[i]));
            }
            *offset = rotated;
        }
    })
}
