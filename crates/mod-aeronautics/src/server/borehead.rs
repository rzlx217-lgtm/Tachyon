//! Onboard drills share the ship's storage. Only the cutting wheels connected to the
//! bearing's front form a cutting face. An unconnected spare wheel never mines.
use super::*;
pub(super) use aeronautics_physics::aero::borehead::BEARING;
use aeronautics_physics::aero::borehead::{cutting_faces, storage};
use create_kinetics::rules::{bearing, drill};
use mod_api::{Compound, LevelRef, Tag};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

const RECOVERY: u8 = 10;
const PROGRESS_TIMEOUT: u8 = 20;

/// Offroad adds a position to visitedPositions only after the breakability
/// and collision checks. Overlapping cutters share the same contact.
fn mining_slowdown(contacts: usize, rpm: f32) -> f32 {
    (contacts as f32 / 50. * (rpm / create_kinetics::MAX_SPEED).abs()).max(1.)
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Drive {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    socket: Option<Pos>,
    speed: f32,
    angle: f32,
    recovery: u8,
    // Process-local state IDs cannot survive a registry reload.
    #[serde(skip)]
    progress: HashMap<Pos, BreakProgress>,
}

impl Drive {
    pub(super) fn relocate(&mut self, transform: &Transform) {
        self.socket = self.socket.map(|pos| transform.apply(pos));
        self.progress.clear();
    }
}

#[derive(Clone, Copy)]
struct BreakProgress {
    state: BlockState,
    progress: f32,
    idle_ticks: u8,
}

pub(super) fn connect(body: &mut RigidContraption) {
    let grid = body
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (i, b.local, b.id.as_str(), b.facing));
    let faces = cutting_faces(grid);
    for cell in &mut body.blocks {
        if cell.id == BEARING
            && let Some(machine) = &mut cell.machine
        {
            machine.cutters.clear();
        }
    }
    for (head, members) in faces {
        if let Some(machine) = &mut body.blocks[head].machine {
            machine.cutters = members;
        }
    }
}

/// Rebuild the runtime mirror after loading cargo or changing block indices.
/// Older saves only have a block index. Once a socket is known its location
/// takes precedence, so removing a block never transfers spin to another head.
pub(super) fn restore(v: &mut ActiveVessel) {
    if v.boreheads.is_empty() && !v.body.blocks.iter().any(|b| b.id == BEARING) {
        v.body.set_cutter_drives(Vec::new());
        return;
    }
    connect(&mut v.body);
    let mut saved = BTreeMap::new();
    for (index, drive) in std::mem::take(&mut v.boreheads) {
        let legacy = || {
            v.body
                .blocks
                .get(index)
                .filter(|b| b.id == BEARING)
                .map(|b| b.local)
        };
        if let Some(pos) = drive.socket.or_else(legacy) {
            saved.insert(pos, drive);
        }
    }
    for (i, cell) in v.body.blocks.iter().enumerate() {
        if cell.id != BEARING || cell.machine.as_ref().is_none_or(|m| m.cutters.is_empty()) {
            continue;
        }
        let mut drive = saved.remove(&cell.local).unwrap_or_default();
        drive.socket = Some(cell.local);
        v.boreheads.insert(i, drive);
    }
    publish(v);
    v.hull = None;
}

fn publish(v: &mut ActiveVessel) -> bool {
    let drives = v
        .boreheads
        .values()
        .filter_map(|d| {
            // The bearing stores degrees per tick, while the client predicts in RPM.
            Some((
                d.socket?,
                d.speed / bearing::convert_to_angular(1.),
                d.angle,
                d.recovery != 0,
            ))
        })
        .collect();
    v.body.set_cutter_drives(drives)
}

impl Drive {
    fn advance(&mut self, rpm: f32, count: usize) {
        let stalled = self.recovery != 0;
        let target = bearing::convert_to_angular(rpm) / if stalled { 16. } else { 4. };
        let inertia = count.max(10) as f32 * if stalled || rpm == 0. { 1. } else { 5. };
        if rpm == 0. && self.speed.abs() <= 0.05 {
            self.speed = 0.;
        } else {
            self.speed += (target - self.speed) / inertia;
        }
        self.angle = (self.angle + self.speed.to_radians()).rem_euclid(std::f32::consts::TAU);
    }
}

/// Rotate a wheel's search point around its bearing axle and apply the vessel pose.
fn search_center(
    pose: (Vec3, Vec3, aeronautics_physics::math::Quat),
    pivot: Vec3,
    axis: Vec3,
    wheel: Pos,
    normal: Vec3,
    angle: f32,
) -> Vec3 {
    let point = v_add(wheel.map(|n| f64::from(n) + 0.5), normal);
    let offset = v_sub(point, pivot);
    let (sin, cos) = f64::from(angle).sin_cos();
    let rotated = v_add(
        v_add(
            aeronautics_physics::math::v_scale(offset, cos),
            aeronautics_physics::math::v_scale(
                aeronautics_physics::math::v_cross(axis, offset),
                sin,
            ),
        ),
        aeronautics_physics::math::v_scale(
            axis,
            aeronautics_physics::math::v_dot(axis, offset) * (1.0 - cos),
        ),
    );
    let local = v_add(pivot, rotated);
    let (position, center_of_mass, orientation) = pose;
    v_add(
        v_add(position, center_of_mass),
        aeronautics_physics::math::quat_rotate(orientation, v_sub(local, center_of_mass)),
    )
}

/// The radius 1.5 rounded box is the set of blocks within one block of the
/// search point, measured to the nearest point on each unit cube.
fn footprint(center: Vec3, cells: &mut BTreeSet<Pos>) {
    let lo = center.map(|v| (v - 2.).ceil() as i32);
    let hi = center.map(|v| (v + 1.).floor() as i32);
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let p = [x, y, z];
                let delta =
                    [0, 1, 2].map(|i| ((f64::from(p[i]) + 0.5 - center[i]).abs() - 0.5).max(0.));
                if aeronautics_physics::math::v_len_sq(delta) <= 1. {
                    cells.insert(p);
                }
            }
        }
    }
}

struct Target {
    pos: Pos,
    state: BlockState,
    hardness: f32,
    factor: f32,
}

fn sample(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    height: &Range<i32>,
    air: &[BlockState],
) -> Option<Target> {
    if !height.contains(&pos[1]) || !level.is_loaded(host, pos) {
        return None;
    }
    let state = level.block_state(host, pos)?;
    if air.contains(&state) {
        return None;
    }
    let blocks = host.block_states();
    let hardness = blocks.destroy_speed(state)?;
    let raw = host.block_state_string(state)?;
    let id = raw.split('[').next()?;
    let tagged = |tag| host.block_in_tag(state.block(), tag) == Some(true);
    if !hardness.is_finite()
        || hardness < 0.
        || blocks.has_block_entity(state) != Some(false)
        || !drill::is_breakable(id, hardness, tagged("create:non_breakable"))
        || level
            .block_shape(host, state, pos, mod_api::BlockShapeKind::Collision)?
            .is_empty()
    {
        return None;
    }
    let factor = if id == "minecraft:ancient_debris" || tagged("offroad:borehead_super_effective") {
        100.
    } else if tagged("offroad:borehead_effective")
        || tagged("c:ores")
        || (id.starts_with("minecraft:") && id.ends_with("_ore"))
    {
        10.
    } else {
        5.
    };
    Some(Target {
        pos,
        state,
        hardness,
        factor,
    })
}

struct Locker {
    index: usize,
    cargo: CargoBlock,
    data: Compound,
    slots: BTreeMap<u8, Compound>,
    changed: bool,
}

impl Locker {
    fn open(index: usize, cargo: &CargoBlock) -> Option<Self> {
        let data = cargo.data().ok()??;
        if data.contains_key(&"LootTable".into()) {
            return None;
        }
        let mut slots = BTreeMap::new();
        if let Some(tag) = data.get(&"Items".into()) {
            let Tag::List(list) = tag else {
                return None;
            };
            for entry in list {
                let Tag::Compound(tag) = entry else {
                    return None;
                };
                let slot = match tag.get(&"Slot".into())? {
                    Tag::Byte(n) => u8::try_from(*n).ok()?,
                    Tag::Int(n) => u8::try_from(*n).ok()?,
                    _ => return None,
                };
                if slot >= 27 || slots.insert(slot, tag.clone()).is_some() {
                    return None;
                }
            }
        }
        Some(Self {
            index,
            cargo: cargo.clone(),
            data,
            slots,
            changed: false,
        })
    }

    fn room(&self, host: &dyn ServerHost) -> bool {
        self.slots.len() < 27
            || self.slots.values().any(|tag| {
                ItemStack::from_nbt(host, tag).is_some_and(|s| {
                    host.max_stack_size(s.item())
                        .is_some_and(|n| s.count() < n.min(64))
                })
            })
    }

    fn insert(&mut self, host: &dyn ServerHost, stack: &ItemStack, remaining: &mut u32) {
        let Some(limit) = host
            .max_stack_size(stack.item())
            .map(|n| n.min(64))
            .filter(|n| *n > 0)
        else {
            return;
        };
        for tag in self.slots.values_mut() {
            let Some(other) = ItemStack::from_nbt(host, tag) else {
                continue;
            };
            if stack.is_stackable_with(&other) {
                let add = (*remaining).min(limit.saturating_sub(other.count()));
                if add > 0 {
                    tag.insert("count".into(), Tag::Int((other.count() + add) as i32));
                    self.changed = true;
                    *remaining -= add;
                }
            }
        }
        for i in 0..27 {
            if *remaining == 0 {
                break;
            }
            if self.slots.contains_key(&i) {
                continue;
            }
            let Some(mut tag) = stack.to_nbt(host) else {
                return;
            };
            let add = (*remaining).min(limit);
            tag.insert("count".into(), Tag::Int(add as i32));
            tag.insert("Slot".into(), Tag::Byte(i as i8));
            self.slots.insert(i, tag);
            self.changed = true;
            *remaining -= add;
        }
    }
}

/// Commit all changed lockers together, once per vessel. Block destruction is
/// outside the inventory journal, so on failure the caller must release the loot.
fn commit(host: &dyn ServerHost, id: u64, lockers: Vec<Locker>) -> Result<(), Text> {
    let mut updates = Vec::new();
    for mut l in lockers.into_iter().filter(|l| l.changed) {
        l.cargo.store_slots(l.data, l.slots)?;
        updates.push((l.index, l.cargo));
    }
    if updates.is_empty() {
        return Ok(());
    }
    let mut s = lock();
    let v = s.vessels.get_mut(&id).ok_or_else(|| error("cargo"))?;
    for (index, next) in &updates {
        if !v
            .cargo
            .get(*index)
            .is_some_and(|c| c.revision == next.revision && c.state == next.state)
        {
            return Err(error("cargo"));
        }
    }
    for (index, next) in &mut updates {
        next.revision += 1;
        std::mem::swap(&mut v.cargo[*index], next);
    }
    if let Err(e) = persist(host, &s) {
        let v = s.vessels.get_mut(&id).unwrap();
        for (index, old) in updates {
            v.cargo[index] = old;
        }
        return Err(e);
    }
    Ok(())
}

/// Take a snapshot under the vessel lock. Host reads, destruction and drop hooks
/// may re-enter Aeronautics, so none of those run inside the critical section.
pub(super) fn tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    id: u64,
    height: &Range<i32>,
    air: &[BlockState],
) -> bool {
    let (mut lockers, heads) = {
        let mut s = lock();
        let Some(v) = s.vessels.get_mut(&id) else {
            return false;
        };
        let body = &v.body;
        let pose = (body.position, body.mass.center_of_mass, body.orientation);
        let net = &body.onboard.solution;
        let mut heads = Vec::new();
        let mut lockers = Vec::new();
        for (i, b) in body.blocks.iter().enumerate() {
            if storage(&b.id) {
                if let Some(l) = Locker::open(i, &v.cargo[i]) {
                    lockers.push(l);
                }
                continue;
            }
            if b.id != BEARING {
                continue;
            }
            let Some(machine) = &b.machine else { continue };
            if machine.cutters.is_empty() {
                continue;
            }
            let rpm = net
                .network_of
                .get(&b.local)
                .filter(|&network| {
                    !net.breaks
                        .iter()
                        .any(|p| net.network_of.get(p) == Some(network))
                })
                .and_then(|_| net.speeds.get(&b.local))
                .copied()
                .unwrap_or(0.);
            let pivot = b.local.map(|n| f64::from(n) + 0.5);
            let axis = b.facing.unit();
            let wheels: Vec<_> = machine
                .cutters
                .iter()
                .map(|&index| {
                    let wheel = &body.blocks[index];
                    (wheel.local, wheel.facing.unit())
                })
                .collect();
            let mut drive = v.boreheads.get(&i).cloned().unwrap_or_default();
            drive.socket = Some(b.local);
            heads.push((i, rpm, pose, pivot, axis, wheels, drive));
        }
        (lockers, heads)
    };
    let mut loot = Vec::new();
    let mut drives = BTreeMap::new();
    let mut room = lockers.iter().any(|l| l.room(host));
    for (i, rpm, pose, pivot, axis, wheels, mut drive) in heads {
        let rpm = if lockers.is_empty() { 0. } else { rpm };
        if !room && rpm != 0. {
            drive.recovery = RECOVERY;
        } else {
            drive.recovery = drive.recovery.saturating_sub(1);
        }
        drive.advance(rpm, wheels.len());
        let mut cells = BTreeSet::new();
        if room && drive.recovery == 0 && rpm.abs() > 0.1 {
            for (wheel, normal) in wheels {
                let center = search_center(pose, pivot, axis, wheel, normal, drive.angle);
                footprint(center, &mut cells);
            }
        }
        // Age once per server tick, even when storage stalls part-way through
        // a pass. A contact refreshed on this tick resets its age before expiry.
        for entry in drive.progress.values_mut() {
            entry.idle_ticks += 1;
        }
        let targets: Vec<_> = cells
            .into_iter()
            .filter_map(|pos| {
                let target = sample(host, level, pos, height, air);
                if target.is_none() {
                    drive.progress.remove(&pos);
                }
                target
            })
            .collect();
        let slowdown = mining_slowdown(targets.len(), rpm);
        for Target {
            pos,
            state,
            hardness,
            factor,
        } in targets
        {
            let speed = (drive.speed.abs() * factor / 100.).clamp(0.01, 16.) / slowdown;
            let prev = drive
                .progress
                .remove(&pos)
                .filter(|previous| previous.state == state)
                .map_or(0., |previous| previous.progress);
            let progress = if hardness == 0. {
                10.
            } else {
                prev + speed / hardness
            };
            if progress < 10. {
                drive.progress.insert(
                    pos,
                    BreakProgress {
                        state,
                        progress,
                        idle_ticks: 0,
                    },
                );
                continue;
            }
            if !level.is_loaded(host, pos) || level.block_state(host, pos) != Some(state) {
                continue;
            }
            // MultiMiningServerManager calls BlockHelper.destroyBlock without a tool.
            let Ok(Some(drops)) = level.destroy_block(host, pos, true, None, true) else {
                continue;
            };
            for stack in drops {
                let mut remaining = stack.count();
                for l in &mut lockers {
                    l.insert(host, &stack, &mut remaining);
                    if remaining == 0 {
                        break;
                    }
                }
                loot.push((pos, stack, remaining));
                if remaining > 0 {
                    drive.recovery = RECOVERY;
                }
            }
            room = lockers.iter().any(|l| l.room(host));
            if !room || drive.recovery != 0 {
                drive.recovery = RECOVERY;
                break;
            }
        }
        drive
            .progress
            .retain(|_, entry| entry.idle_ticks <= PROGRESS_TIMEOUT);
        drives.insert(i, drive);
    }
    let changed = if let Some(v) = lock().vessels.get_mut(&id) {
        v.boreheads = drives;
        publish(v)
    } else {
        false
    };
    let committed = commit(host, id, lockers).is_ok();
    for (pos, stack, remaining) in loot {
        let moved = if committed {
            stack.count() - remaining
        } else {
            0
        };
        if let Some(rest) = stack.shrink(moved) {
            let _ = level.pop_resource(host, pos, rest);
        }
    }
    changed
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    #[test]
    fn contact_count_matches_reference_slowdown_at_normal_and_max_speed() {
        for (contacts, rpm, expected) in [
            (50, 64.0, 1.0),
            (200, 64.0, 1.0),
            (201, 64.0, 1.005),
            (50, 256.0, 1.0),
            (75, 256.0, 1.5),
            (100, 256.0, 2.0),
            (100, -256.0, 2.0),
        ] {
            assert_eq!(mining_slowdown(contacts, rpm), expected);
        }
    }
}
