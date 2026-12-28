//! A portable engine has one fuel slot and a burn timer. Both forms share the
//! same tick rules. Only the local kinetic network owns the shaft on a vessel.
use super::{CargoBlock, CreateState, Text, error, sublevel};
use create_kinetics::{Kind, Node, belt::DYE_COLORS, generators};
use mod_api::{BlockEntityPart, BlockPart, Compound, ItemStack, ModContainer, ServerHost, Tag};

const INFINITE: i32 = 20 * 3600 * 24 * 30;

pub(crate) fn handles(id: &str) -> bool {
    id.strip_prefix("simulated:")
        .and_then(|name| name.strip_suffix("_portable_engine"))
        .is_some_and(|dye| DYE_COLORS.contains(&dye))
}

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let blocks = DYE_COLORS.map(|dye| format!("simulated:{dye}_portable_engine"));
    let ids = blocks.each_ref().map(String::as_str);
    let kind = r.block_entity_type("portable_engine").blocks(&ids).build();
    for id in ids {
        let key = r.block_key(id);
        r.block_container(
            &key,
            ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| vec![0]),
                inputs: vec![0],
                outputs: vec![0],
                menu: None,
            },
        );
    }
    r.block_entity_part(&kind, Engine).expect("portable engine");
}

pub(super) fn fuel_time(host: &dyn ServerHost, stack: &ItemStack) -> i32 {
    host.item_burn_time(stack.item()).unwrap_or_default().max(0)
}

/// The gauge covers the burning item and every item still queued in the slot.
/// It reaches strength 15 at 2800 ticks, well before infinite fuel.
pub(super) fn comparator(host: &dyn ServerHost, data: &Compound, slot: Option<&ItemStack>) -> u8 {
    let remaining = sublevel::number(data, "BurnTime")
        .unwrap_or_default()
        .max(0);
    let queued = slot.map_or(0, |stack| {
        u64::from(stack.count()) * fuel_time(host, stack) as u64
    });
    let ticks = remaining as u64 + queued;
    if ticks == 0 {
        0
    } else {
        1 + (ticks / 200).min(14) as u8
    }
}

// GeneratedSpeed is the unsigned base, before facing, ScrollValue and superheat.
pub(super) fn rpm(data: &Compound) -> i32 {
    if sublevel::number(data, "BurnTime").unwrap_or_default() <= 0 {
        return 0;
    }
    let base = if sublevel::number(data, "SuperHeated").unwrap_or_default() != 0 {
        64
    } else {
        32
    };
    if sublevel::number(data, "ScrollValue").unwrap_or_default() > 0 {
        -base
    } else {
        base
    }
}

fn advance(
    host: &dyn ServerHost,
    data: &mut Compound,
    slot: &mut Option<ItemStack>,
) -> Result<bool, Text> {
    let before = match data.get(&"BurnTime".into()) {
        None => 0,
        Some(Tag::Int(n)) if *n >= 0 => *n,
        _ => return Err(error("cargo")),
    };
    if before >= INFINITE {
        return Ok(false);
    }
    let mut time = (before - 1).max(0);
    if time == 0 {
        if let Some(stack) = slot.as_ref() {
            time = fuel_time(host, stack);
            if time > 0 {
                let remaining = if stack.item().id(host) == "minecraft:lava_bucket" {
                    if stack.count() != 1 {
                        return Err(error("cargo"));
                    }
                    let bucket = mod_api::Identifier::parse("minecraft:bucket")
                        .map_err(|_| error("cargo"))?;
                    Some(ItemStack::of(
                        host.item_key(&bucket).ok_or_else(|| error("cargo"))?,
                    ))
                } else {
                    stack.clone().shrink(1)
                };
                *slot = remaining;
            }
        }
        if before == 0 && time == 0 {
            return Ok(false);
        }
        data.remove(&"SuperHeated".into());
    }
    data.insert("BurnTime".into(), Tag::Int(time));
    data.insert(
        "GeneratedSpeed".into(),
        Tag::Float((if time > 0 { 32.0_f32 } else { 0.0 }).to_bits()),
    );
    Ok(true)
}

fn set_lit(state: &mut CreateState, lit: bool) -> bool {
    if !state.has("lit") || state.flag("lit") == lit {
        return false;
    }
    state.set("lit", if lit { "true" } else { "false" });
    true
}

pub(super) fn tick(
    host: &dyn ServerHost,
    mut cargo: CargoBlock,
) -> Result<Option<CargoBlock>, Text> {
    let mut data = cargo.data()?.unwrap_or_default();
    let mut slot = sublevel::read_single(host, &data)?;
    let previous = slot.clone();
    let changed = advance(host, &mut data, &mut slot)?;
    let mut state = CreateState::parse(&cargo.state);
    if set_lit(&mut state, rpm(&data) != 0) {
        cargo.state = state.text();
    } else if !changed {
        return Ok(None);
    }
    if slot != previous {
        sublevel::write_single(host, &mut data, slot.as_ref())?;
        cargo.revision = cargo.revision.wrapping_add(1);
    }
    cargo.replace_data(&data)?;
    Ok(Some(cargo))
}

pub(super) struct Engine;

// A comparator only gets a LevelHost, which has no item or block-entity lookup.
// Publish before notifying neighbours and keep this cache out of world saves.
pub(super) fn publish(host: &mut dyn ServerHost, pos: super::Pos, output: u8) {
    let dim = host.dimension();
    let key = (dim.to_owned(), pos);
    let changed = if output == 0 {
        super::lock().engine_outputs.remove(&key).is_some()
    } else {
        super::lock().engine_outputs.insert(key, output) != Some(output)
    };
    if changed
        && let Some(level) = host.level(dim)
        && let Some(block) = level.block_state(&*host, pos)
    {
        let _ = level.update_neighbors(host, pos, block, mod_api::NeighbourUpdate::OutputSignal);
    }
}

#[mod_api::horizon_part]
impl BlockPart for Engine {
    fn has_analog_output(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::HasAnalogOutputEvent,
    ) {
        event.output = true;
    }

    fn analog_output(&self, _: &dyn mod_api::LevelHost, event: &mut mod_api::AnalogOutputEvent) {
        let key = (
            event.dimension.key().id().to_owned(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        event.output = i32::from(super::lock().engine_outputs.get(&key).copied().unwrap_or(0));
    }

    fn on_block_state_change(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::OnBlockStateChangeEvent,
    ) {
        let mod_api::LevelSide::Server(level) = level else {
            return;
        };
        if level.state_block(event.old) != level.state_block(event.new) {
            let key = (
                event.dimension.key().id().to_owned(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
            super::lock().engine_outputs.remove(&key);
        }
    }
}
#[mod_api::horizon_part]
impl BlockEntityPart for Engine {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }
    fn block_entity_ticks(
        &self,
        _: &dyn mod_api::Host,
        event: &mut mod_api::BlockEntityTicksEvent<'_>,
    ) {
        event.ticks = true;
    }
    fn block_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::BlockEntityTickEvent<'_>,
    ) {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        let dim = host.dimension();
        let Some(level) = host.level(dim) else { return };
        let Some(text) = level
            .block_state(&*host, event.pos)
            .and_then(|b| host.block_state_string(b))
        else {
            return;
        };
        let mut state = CreateState::parse(&text);
        let Some(face) = state.dir("facing").filter(|_| handles(&state.name)) else {
            return;
        };
        let [slot] = event.entity.items.as_slice() else {
            return;
        };
        let mut slot = slot.clone();
        let mut data = event.entity.nbt.clone();
        let Ok(changed) = advance(host, &mut data, &mut slot) else {
            return;
        };
        let speed = rpm(&data);
        if set_lit(&mut state, speed != 0) {
            let Some(next) = host.block_state_id(&state.text()) else {
                return;
            };
            if level.set_block(host, event.pos, next, mod_api::BlockUpdateFlags::CLIENTS)
                != Ok(true)
            {
                return;
            }
        }
        mod_create::report_kinetic_node(
            dim,
            event.pos,
            Node {
                generated: generators::motor_speed(speed, face),
                capacity: 32.,
                ..Node::passive(Kind::Motor(face))
            },
        );
        let output = comparator(host, &data, slot.as_ref());
        publish(host, event.pos, output);
        if changed {
            event.entity.nbt = data;
            event.entity.items[0] = slot;
            *event.reply = mod_api::BlockEntityTickReply::Changed;
        }
    }
}
