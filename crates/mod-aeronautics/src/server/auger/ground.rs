//! Stationary transport runs after the tick has returned each auger to the world.
use super::*;
use mod_api::{BlockEntityRef, Direction};

#[derive(Clone, Copy)]
pub(in crate::server) struct Tick {
    holder: BlockEntityRef,
    axis: Axis,
    rpm: f32,
}

pub(in crate::server) fn queue(
    level: LevelRef,
    pos: Pos,
    holder: BlockEntityRef,
    axis: Axis,
    rpm: f32,
) {
    lock()
        .ground_augers
        .entry(level)
        .or_default()
        .insert(pos, Tick { holder, axis, rpm });
}

pub(super) fn block_state(
    host: &dyn mod_api::Host,
    level: LevelRef,
    pos: Pos,
) -> Option<CreateState> {
    let text = host.block_state_string(level.block_state(host, pos)?)?;
    Some(CreateState::parse(&text))
}

struct Snapshot {
    holder: BlockEntityRef,
    state: BlockState,
    stack: Option<ItemStack>,
}

impl Snapshot {
    fn read(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<Self> {
        let state = level.block_state(host, pos)?;
        let text = host.block_state_string(state)?;
        if !is_auger(text.split('[').next()?) {
            return None;
        }
        let holder = host.block_entity(level, pos)?;
        let stack = holder.item_slot(host, 0).ok()?;
        Some(Self {
            holder,
            state,
            stack,
        })
    }

    fn still_here(&self, host: &dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
        level.block_state(host, pos) == Some(self.state)
            && host.block_entity(level, pos) == Some(self.holder)
    }
}

fn advance(progress: f32, rpm: f32) -> (f32, bool) {
    let next = progress + rpm.abs() / 2048.0;
    if next >= 1.0 {
        (0., true)
    } else {
        (next, false)
    }
}

fn flow(axis: Axis, rpm: f32) -> Dir {
    Dir::from_normal(axis_step(axis, rpm > 0.0)).expect("unit axis step")
}

pub(in crate::server) fn tick(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(queued) = lock().ground_augers.remove(&level) else {
        return;
    };
    let mut snapshots = HashMap::new();
    let mut passes = Vec::new();
    let mut intakes = Vec::new();
    let mut progress_updates = Vec::new();
    for (pos, tick) in queued {
        let Some(snapshot) = Snapshot::read(host, level, pos).filter(|s| {
            s.holder == tick.holder
                && host
                    .block_state_string(s.state)
                    .as_deref()
                    .and_then(state_axis)
                    == Some(tick.axis)
        }) else {
            continue;
        };
        let Some(progress) = snapshot
            .holder
            .data(host)
            .and_then(|data| read_progress(&data).ok())
        else {
            continue;
        };
        let next = if tick.rpm == 0.0 || !tick.rpm.is_finite() {
            0.0
        } else {
            let dir = flow(tick.axis, tick.rpm);
            if snapshot.stack.is_none() {
                intakes.push((pos, dir.opposite(), tick.rpm));
                0.0
            } else {
                let (next, complete) = advance(progress, tick.rpm);
                if complete
                    && let Some(to) = adjacent(pos, dir)
                    && let Some(receiver) = Snapshot::read(host, level, to)
                {
                    passes.push((pos, to, receiver.holder));
                }
                next
            }
        };
        if next != progress {
            progress_updates.push((pos, next));
        }
        snapshots.insert(pos, snapshot);
    }

    // Decide which augers are passing from a common snapshot. A stack that
    // arrives this tick may be carried by its receiver on the following tick.
    let passing: HashSet<_> = passes.iter().map(|(from, _, _)| *from).collect();
    for (pos, next) in progress_updates {
        set_progress(host, level, pos, &snapshots[&pos], next);
    }
    for (pos, from, rpm) in intakes {
        let receiver = &snapshots[&pos];
        if intake(host, level, pos, receiver, from) {
            let (next, _) = advance(0., rpm);
            set_progress(host, level, pos, receiver, next);
            host.block_entity_sync(pos);
        }
    }
    for (from, to, holder) in passes {
        if passing.contains(&to) {
            continue;
        }
        if let Some(receiver) = Snapshot::read(host, level, to).filter(|s| s.holder == holder) {
            pass(host, level, from, &snapshots[&from], to, &receiver);
        }
    }
}

fn set_progress(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, node: &Snapshot, next: f32) {
    if node.still_here(host, level, pos) {
        // Keep the progress field beside Items so it follows the slot on lift or reload.
        // Store an explicit zero because a merge preserves absent fields.
        let data = Compound::from([(AUGER_PROGRESS.into(), Tag::Float(next.to_bits()))]);
        let _ = node.holder.merge_data(host, data);
    }
}

fn intake(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    receiver: &Snapshot,
    from: Dir,
) -> bool {
    let Some(upstream) = adjacent(pos, from) else {
        return false;
    };
    if block_state(host, level, upstream).is_none_or(|state| is_auger(&state.name))
        || host.block_entity(level, upstream).is_none()
    {
        return false;
    }
    let side = Direction::ALL
        .into_iter()
        .find(|side| side.normal() == from.normal());
    let Some(items) = level.capability(host, &mod_api::ITEMS, upstream, side) else {
        return false;
    };
    // A single slot supplies a batch, with the opposite-flow face convention
    // used by the 1.3.3 AugerShaftBlockEntity.
    host.transaction(|host, tx| {
        if !receiver.still_here(host, level, pos) || receiver.holder.item_slot(host, 0) != Ok(None)
        {
            return Err(());
        }
        for index in 0..items.size(host) {
            let Some(resource) = items.resource(host, index) else {
                continue;
            };
            let Some(limit) = host.max_stack_size(resource.item()) else {
                continue;
            };
            let want = AUGER_EXTRACT_LIMIT
                .min(limit)
                .min(items.amount(host, index));
            if want == 0 {
                continue;
            }
            let count = items.extract(host, tx, index, &resource, want);
            if count == 0 {
                continue;
            }
            if count > want
                || !receiver.still_here(host, level, pos)
                || receiver.holder.item_slot(host, 0) != Ok(None)
            {
                return Err(());
            }
            let stack = resource.to_stack(count).ok_or(())?;
            if receiver.holder.set_item_slot(host, tx, 0, Some(stack)) != Ok(true) {
                return Err(());
            }
            return Ok(true);
        }
        Ok(false)
    })
    .unwrap_or(false)
}

fn pass(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    from: &Snapshot,
    dest: Pos,
    to: &Snapshot,
) {
    let Some(source) = from.stack.as_ref() else {
        return;
    };
    if !from.still_here(host, level, pos) || !to.still_here(host, level, dest) {
        return;
    }
    let Ok((combined, rest)) = insert_stack(host, to.stack.as_ref(), source) else {
        return;
    };
    if rest.as_ref() == Some(source) {
        return;
    }
    if host
        .transaction(|host, tx| {
            if from.holder.item_slot(host, 0).ok().as_ref() != Some(&from.stack)
                || to.holder.item_slot(host, 0).ok().as_ref() != Some(&to.stack)
                || from.holder.set_item_slot(host, tx, 0, rest) != Ok(true)
                || to.holder.set_item_slot(host, tx, 0, combined) != Ok(true)
            {
                return Err(());
            }
            Ok(())
        })
        .is_ok()
    {
        host.block_entity_sync(pos);
        host.block_entity_sync(dest);
    }
}
