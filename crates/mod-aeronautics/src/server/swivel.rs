//! A fixed swivel base owns the pin. The moving plate exists only in the snapshot,
//! so transferring a rotor cannot duplicate the base or create a second collider.
use super::*;
use aeronautics_physics::SwivelDrive;
use create_kinetics::rules::value_box_blocks::swivel as locking;
use mod_api::{BlockPart, LevelRef, LevelSide, OnBlockStateChangeEvent};

pub(super) const BASE: &str = locking::BLOCK;
pub(super) const LINK: &str = "simulated:swivel_bearing_link_block";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Mount {
    pub(super) base: Pos,
    facing: Facing,
}

impl Mount {
    fn parse(base: Pos, state: &CreateState) -> Option<Self> {
        if state.name != BASE {
            return None;
        }
        Some(Self {
            base,
            facing: Facing::from_name(state.get("facing")?)?,
        })
    }

    fn dir(self) -> Dir {
        Dir::from_name(self.facing.as_str()).expect("cardinal facing")
    }

    fn origin(self) -> Pos {
        let normal = self.dir().normal();
        [0, 1, 2].map(|i| self.base[i] + normal[i])
    }

    pub(super) fn drive(
        self,
        cog_rpm: f32,
        unlocked: bool,
        shaft: Option<(f32, f32)>,
    ) -> SwivelDrive {
        SwivelDrive {
            pivot: self.origin().map(|v| f64::from(v) + 0.5),
            facing: self.facing,
            cog_rpm,
            unlocked,
            shaft,
        }
    }

    pub(super) fn link(self) -> crate::net::RenderBlock {
        crate::net::RenderBlock {
            inductor_interval: None,
            inductor_signal: None,
            local: self.dir().normal().map(|v| -v),
            block_id: LINK.into(),
            state: Some(format!("{LINK}[facing={}]", self.facing.as_str())),
            role_code: 0,
            facing: self.facing,
            rgb: 0xaaaaaa,
            tire: None,
            shape: Some(Vec::new()),
        }
    }

    pub(super) fn landing(self, q: Quat) -> Transform {
        let axis = self.dir().axis();
        let k = match axis {
            Axis::X => 1,
            Axis::Y => 2,
            Axis::Z => 3,
        };
        Transform::from_angle(
            self.origin(),
            axis,
            (2.0 * q[k].atan2(q[0])).to_degrees() as f32,
        )
    }

    pub(super) fn edit(
        self,
        host: &dyn ServerHost,
        level: LevelRef,
        assembled: bool,
    ) -> Result<Edit, Text> {
        if !level.is_loaded(host, self.base) {
            return Err(error("unloaded"));
        }
        let before = Cell::capture(host, level, self.base)?;
        let mut state = CreateState::parse(
            &host
                .block_state_string(before.state)
                .ok_or_else(|| error("state"))?,
        );
        if Self::parse(self.base, &state) != Some(self) || state.flag("assembled") == assembled {
            return Err(error("state"));
        }
        state.set("assembled", if assembled { "true" } else { "false" });
        let mut after = before.clone();
        after.state = host
            .block_state_id(&state.text())
            .ok_or_else(|| error("state"))?;
        Ok(Edit {
            pos: self.base,
            before,
            after,
        })
    }
}

pub(crate) struct Bearing;

#[mod_api::horizon_part]
impl BlockPart for Bearing {
    fn on_block_state_change(&self, level: LevelSide<'_>, event: &mut OnBlockStateChangeEvent) {
        let LevelSide::Server(level) = level else {
            return;
        };
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        if level.state_block(event.new) == Some(BASE) {
            lock().bearings.entry(key).or_insert(false);
        } else {
            // The tick reconciles mounts after the entire world write or rollback.
            lock().bearings.remove(&key);
        }
    }
}

pub(super) fn wrench(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: Pos,
    state: &str,
    player_uuid: u128,
) -> Result<(), Text> {
    let mount = Mount::parse(pos, &CreateState::parse(state)).ok_or_else(|| error("state"))?;
    let active = lock()
        .vessels
        .iter()
        .find_map(|(&id, v)| (v.dimension == dimension && v.bearing == Some(mount)).then_some(id));
    if let Some(id) = active {
        disassemble_vessel(host, id, Some(player_uuid))?;
    } else {
        assemble_with_options(host, dimension, mount.origin(), None, Some(mount), false)?;
    }
    Ok(())
}

fn detach(host: &mut dyn ServerHost, id: u64) {
    let snap = {
        let mut state = lock();
        let grab = state
            .grabs
            .iter()
            .find_map(|(&p, g)| (g.vessel_id == id).then_some(p));
        let Some(v) = state.vessels.get_mut(&id) else {
            return;
        };
        v.bearing = None;
        v.bearing_drive = None;
        v.hull = None;
        v.snapshot(grab)
    };
    broadcast_msg(host, &ServerMsg::Snapshot(snap));
}

pub(super) fn tick(host: &mut dyn ServerHost, level: LevelRef, dimension: &'static str) {
    tick_with_inputs(host, level, dimension, mod_create::swivel_inputs);
}

pub(super) fn tick_with_inputs(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &'static str,
    mut inputs: impl FnMut(&'static str, Pos, Dir) -> mod_create::SwivelInputs,
) {
    let (mut bases, mut active) = {
        let state = lock();
        if !state.loaded {
            return;
        }
        let bases: Vec<_> = state
            .bearings
            .iter()
            .filter_map(|((dim, pos), &latched)| (dim == dimension).then_some((*pos, latched)))
            .collect();
        let active: HashMap<_, _> = state
            .vessels
            .iter()
            .filter(|(_, v)| v.dimension == dimension)
            .filter_map(|(&id, v)| v.bearing.map(|m| (m.base, (id, m))))
            .collect();
        (bases, active)
    };
    bases.sort_unstable();
    for (pos, latched) in bases {
        let current = active.remove(&pos);
        let Some(text) = level
            .is_loaded(&*host, pos)
            .then(|| level.block_state(&*host, pos))
            .flatten()
            .and_then(|s| host.block_state_string(s))
        else {
            // Never let a previously powered shaft keep turning in an unloaded chunk.
            if let Some((id, m)) = current
                && let Some(v) = lock().vessels.get_mut(&id)
            {
                v.bearing_drive = Some(m.drive(0.0, false, None));
            }
            continue;
        };
        let mut state = CreateState::parse(&text);
        let Some(mount) = Mount::parse(pos, &state) else {
            lock().bearings.remove(&(dimension.to_owned(), pos));
            if let Some((id, _)) = current {
                detach(host, id);
            }
            continue;
        };
        let signal = level.best_neighbor_signal(&*host, pos).unwrap_or(0) > 0;
        let locked = locking::locked(state.get(locking::PROPERTY), signal);
        if locked != state.flag("powered") {
            state.set("powered", if locked { "true" } else { "false" });
            if let Some(new) = host.block_state_id(&state.text()) {
                let _ = level.set_block(
                    host,
                    pos,
                    new,
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                );
            }
        }
        let mod_create::SwivelInputs { cog_rpm, shaft } = inputs(dimension, pos, mount.dir());
        if let Some((id, old)) = current {
            if old != mount || !state.flag("assembled") {
                detach(host, id);
            } else if let Some(v) = lock().vessels.get_mut(&id) {
                v.bearing_drive = Some(mount.drive(cog_rpm.unwrap_or(0.0), !locked, shaft));
            }
        } else if latched {
            // A cold network after reload is not evidence the player stopped the motor.
            if cog_rpm == Some(0.0) {
                lock().bearings.insert((dimension.to_owned(), pos), false);
            }
        } else if let Some(rpm) = cog_rpm
            && rpm != 0.0
            && !state.flag("assembled")
            && level.game_time(&*host).unwrap_or(0).rem_euclid(5) == 0
            && level.is_loaded(&*host, mount.origin())
            && let Some(front) = level
                .block_state(&*host, mount.origin())
                .and_then(|s| host.block_state_string(s))
            && let Some(id) = front.split('[').next()
            && !matches!(id, BASE | LINK)
            && !aeronautics_physics::is_unmovable(id)
            && let Ok((id, _)) =
                assemble_with_options(host, dimension, mount.origin(), None, Some(mount), false)
            && let Some(v) = lock().vessels.get_mut(&id)
        {
            v.bearing_drive = Some(mount.drive(rpm, !locked, shaft));
        }
    }
    for (id, _) in active.into_values() {
        detach(host, id);
    }
}
