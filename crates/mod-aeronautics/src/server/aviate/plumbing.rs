//! A hose is paid for only after both endpoints validate. Coordinates are in
//! exactly one grid. Do not search a world for a missing vessel endpoint.
use super::hose::Kind;
use super::hose_returns;
use super::hose_selection::Selection;
use super::*;

const HOSE: &str = "create_aviate:fuel_hose";
const CUTTERS: &str = "create_aviate:wire_cutters";
const RATCHET: &str = "create_aviate:ratchet_wrench";

struct Connector;
#[mod_api::horizon_part]
impl BlockPart for Connector {
    fn on_block_state_change(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::OnBlockStateChangeEvent,
    ) {
        if let mod_api::LevelSide::Client(_) = level
            && event.old.block() != event.new.block()
        {
            crate::hose_visual::remove(
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
        }
    }
}
#[mod_api::horizon_part]
impl BlockEntityPart for Connector {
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
        *event.reply = if super::hose_flow::tick_ground(host, event.pos, &mut event.entity.nbt) {
            mod_api::BlockEntityTickReply::Changed
        } else {
            mod_api::BlockEntityTickReply::Unchanged
        };
    }
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(crate::hose_visual::tag(event.pos, &event.entity.nbt))
    }
    fn block_entity_data_received(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntityDataReceivedEvent<'_>,
    ) {
        crate::hose_visual::receive(host, event);
    }
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }
}

pub(super) fn register(r: &mut dyn mod_api::Registrar) {
    let kind = r
        .block_entity_type("aviate_hose_host")
        .blocks(&[
            "create_aviate:wire_hook",
            "create_aviate:hose_hook",
            "create_aviate:radiator",
        ])
        .build();
    r.block_entity_capability_before_game(&mod_api::FLUIDS, &kind, super::hose_tank::provide);
    r.block_entity_part(&kind, Connector)
        .expect("Aviate hose hosts");
}

pub(super) fn handles(id: &str, held: &str, sneaking: bool) -> bool {
    hose::kind(id).is_some() && (matches!(held, HOSE | CUTTERS) || (held == RATCHET && sneaking))
}

pub(super) struct End {
    pub pos: Pos,
    pub kind: Kind,
    pub data: Compound,
    index: Option<usize>,
}

impl End {
    pub(super) fn load(
        host: &dyn ServerHost,
        level: LevelRef,
        vessel: Option<&ActiveVessel>,
        pos: Pos,
    ) -> Option<Self> {
        let (kind, data, index) = if let Some(v) = vessel {
            let i = v.body.blocks.iter().position(|b| b.local == pos)?;
            (
                hose::kind(&v.body.blocks[i].id)?,
                v.cargo.get(i)?.data().ok()??,
                Some(i),
            )
        } else {
            if !level.is_loaded(host, pos) {
                return None;
            }
            let state = host.block_state_string(level.block_state(host, pos)?)?;
            (
                hose::kind(state.split('[').next()?)?,
                host.block_entity(level, pos)?.data(host)?,
                None,
            )
        };
        Some(Self {
            pos,
            kind,
            data,
            index,
        })
    }

    pub(super) fn store(
        mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        vessel: Option<&mut ActiveVessel>,
    ) -> Result<(), Text> {
        if self.kind == Kind::Engine {
            self.data.remove(&"EngineRadiators".into());
        }
        if let Some(v) = vessel {
            let i = self.index.ok_or_else(|| error("cargo"))?;
            let cargo = &mut v.cargo[i];
            cargo.replace_data(&self.data)?;
            cargo.revision += 1;
            sublevel::project(&mut v.body.blocks[i], cargo)?;
        } else if host
            .block_entity(level, self.pos)
            .ok_or_else(|| error("cargo"))?
            .replace_data(host, self.data)
            != Ok(true)
        {
            return Err(error("write"));
        }
        Ok(())
    }

    fn port(&self, other: Option<u8>) -> Option<u8> {
        match self.kind {
            Kind::Engine if number(&self.data, "EngineManifold") == Some(1) => Some(7),
            Kind::Engine => None,
            Kind::Radiator => Some(1),
            Kind::Hook => Some(match other {
                Some(1) => 0,
                Some(_) => 1,
                None => u8::from(hose::link(&self.data, self.pos, 0).is_some()),
            }),
        }
    }
}

pub(super) fn hose_item(host: &dyn ServerHost) -> Result<ItemStack, Text> {
    let key = host
        .item_key(&mod_api::Identifier::parse(HOSE).map_err(|_| error("cargo"))?)
        .ok_or_else(|| error("cargo"))?;
    Ok(ItemStack::of(key))
}

/// A missing chunk or unreadable block entity is not evidence of a cut.
/// A loaded replacement or nonreciprocal link is safe to forget locally,
/// but can never be redeemed as another hose.
fn peer_for_cut(
    host: &dyn ServerHost,
    level: LevelRef,
    vessel: Option<&ActiveVessel>,
    pos: Pos,
    port: u8,
    data: &mut Compound,
) -> Result<Option<End>, Text> {
    let Some((other, remote)) = hose::link(data, pos, port) else {
        return Ok(None);
    };
    if let Some(mut peer) = End::load(host, level, vessel, other) {
        if ports(peer.kind).contains(&remote)
            && hose::disconnect((data, pos, port), (&mut peer.data, other, remote))
        {
            return Ok(Some(peer));
        }
    } else {
        let kind = if let Some(v) = vessel {
            v.body
                .blocks
                .iter()
                .find(|b| b.local == other)
                .and_then(|b| hose::kind(&b.id))
        } else {
            if !level.is_loaded(host, other) {
                return Err(error("unloaded"));
            }
            let state = level
                .block_state(host, other)
                .and_then(|s| host.block_state_string(s))
                .ok_or_else(|| error("unloaded"))?;
            hose::kind(state.split('[').next().unwrap_or_default())
        };
        if kind.is_some() {
            return Err(error("cargo"));
        }
    }
    data.remove(&hose::key(port).ok_or_else(|| error("cargo"))?.into());
    Ok(None)
}

/// Called inside the refit transaction, so the manifold, both links and
/// the player's inventory roll back together on a refused write.
pub(super) fn remove_manifold(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    vessel: Option<&mut ActiveVessel>,
    pos: Pos,
    data: &mut Compound,
) -> Result<Option<Pos>, Text> {
    let Some(peer) = peer_for_cut(host, level, vessel.as_deref(), pos, 7, data)? else {
        return Ok(None);
    };
    let other = peer.pos;
    peer.store(host, level, vessel)?;
    if !player
        .has_infinite_materials(host)
        .ok_or_else(|| error("write"))?
    {
        let stack = hose_item(host)?;
        player.give_stack(host, stack).map_err(|_| error("write"))?;
    }
    Ok(Some(other))
}

pub(super) fn ports(kind: Kind) -> &'static [u8] {
    match kind {
        Kind::Engine => &[7],
        Kind::Radiator => &[1],
        Kind::Hook => &[0, 1],
    }
}

/// The player break event carries the old NBT after removal. A reciprocal
/// link on a still-loaded peer is proof that this segment remains unpaid.
pub(crate) fn player_destroyed(
    host: &mut dyn ServerHost,
    event: &mod_api::PlayerDestroyedBlockEvent,
) {
    let Some(old) = event.block_entity.as_ref() else {
        return;
    };
    if ![0, 1, 7]
        .into_iter()
        .any(|port| hose::link(old, event.pos, port).is_some())
    {
        return;
    }
    let Some(kind) = host
        .block_state_string(event.state)
        .and_then(|s| hose::kind(s.split('[').next()?))
    else {
        return;
    };
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let survival = host
        .players()
        .acting_player()
        .and_then(|p| p.has_infinite_materials(host))
        == Some(false);
    for &port in ports(kind) {
        let Some((other, remote)) = hose::link(old, event.pos, port) else {
            continue;
        };
        let Some(mut peer) = End::load(host, level, None, other) else {
            if !level.is_loaded(host, other) {
                let pending = hose_returns::Pending {
                    dimension: host.dimension().to_owned(),
                    peer: other,
                    port: remote,
                    origin: event.pos,
                    origin_port: port,
                    refund: survival,
                };
                hose_returns::queue(host, pending);
            }
            continue;
        };
        if !ports(peer.kind).contains(&remote)
            || !hose::disconnect(
                (&mut old.clone(), event.pos, port),
                (&mut peer.data, other, remote),
            )
        {
            continue;
        }
        let result = host.transaction(|host, _| {
            peer.store(host, level, None)?;
            if survival {
                let stack = hose_item(host)?;
                level
                    .pop_resource(host, event.pos, stack)
                    .map_err(|_| error("write"))?;
            }
            Ok::<_, Text>(())
        });
        if result.is_ok() {
            host.block_entity_sync(other);
        }
    }
}

fn change(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    mut vessel: Option<&mut ActiveVessel>,
    here: Selection,
    held: &str,
    sneaking: bool,
) -> Result<Option<Pos>, Text> {
    if player.may_build(host) != Some(true) {
        return Err(error("write"));
    }
    let slot = player.selected_slot(host).ok_or_else(|| error("write"))? as u32;
    let mut stack = player
        .inventory_slots(host)
        .ok_or_else(|| error("write"))?
        .into_iter()
        .find_map(|(i, s)| (i == slot && s.item().id(host) == held).then_some(s))
        .ok_or_else(|| error("write"))?;
    let mut eye = player
        .entity()
        .position(host)
        .ok_or_else(|| error("write"))?;
    eye[1] += player.entity().eye_height(host).unwrap_or(1.62);
    let target = here.pos.map(|i| f64::from(i) + 0.5);
    let world = vessel
        .as_ref()
        .map_or(target, |v| v.body.local_to_world(target));
    let distance = v_len(v_sub(eye, world));
    if !distance.is_finite() || distance > 7. {
        return Ok(None);
    }
    let Some(mut b) = End::load(host, level, vessel.as_deref(), here.pos) else {
        return Ok(None);
    };
    let creative = player
        .has_infinite_materials(host)
        .ok_or_else(|| error("write"))?;
    let mut a;
    if held == HOSE {
        let first = hose_selection::read(&stack).map_err(|_| error("cargo"))?;
        let same = first.as_ref().is_some_and(|s| {
            s.dimension == here.dimension && s.vessel == here.vessel && s.pos == here.pos
        });
        if sneaking || same {
            if first.is_some() {
                hose_selection::write(&mut stack, None).map_err(|_| error("cargo"))?;
                player
                    .set_inventory_slot(host, slot, Some(stack))
                    .map_err(|_| error("write"))?;
            }
            return Ok(None);
        }
        let Some(port) = b.port(first.as_ref().map(|s| s.port)) else {
            return Ok(None);
        };
        if hose::link(&b.data, b.pos, port).is_some() {
            return Ok(None);
        }
        let Some(first) = first else {
            hose_selection::write(&mut stack, Some(&Selection { port, ..here }))
                .map_err(|_| error("cargo"))?;
            player
                .set_inventory_slot(host, slot, Some(stack))
                .map_err(|_| error("write"))?;
            return Ok(None);
        };
        if first.dimension != here.dimension || first.vessel != here.vessel {
            return Ok(None);
        }
        let Some(start) = End::load(host, level, vessel.as_deref(), first.pos) else {
            return Ok(None);
        };
        a = start;
        if !hose::connect(
            (&mut a.data, a.pos, a.kind, first.port),
            (&mut b.data, b.pos, b.kind, port),
        ) {
            return Ok(None);
        }
        hose_selection::write(&mut stack, None).map_err(|_| error("cargo"))?;
        player
            .set_inventory_slot(
                host,
                slot,
                if creative {
                    Some(stack)
                } else {
                    stack.shrink(1)
                },
            )
            .map_err(|_| error("write"))?;
    } else {
        let Some(&port) = ports(b.kind)
            .iter()
            .find(|&&n| hose::link(&b.data, b.pos, n).is_some())
        else {
            return Ok(None);
        };
        let Some(start) = peer_for_cut(host, level, vessel.as_deref(), b.pos, port, &mut b.data)?
        else {
            b.store(host, level, vessel)?;
            return Ok(Some(here.pos));
        };
        a = start;
        if !creative {
            let stack = hose_item(host)?;
            player.give_stack(host, stack).map_err(|_| error("write"))?;
        }
    }
    let other = a.pos;
    a.store(host, level, vessel.as_deref_mut())?;
    b.store(host, level, vessel)?;
    Ok(Some(other))
}

pub(super) fn interact(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    vessel: Option<u64>,
    pos: Pos,
    held: &str,
    sneaking: bool,
) {
    let dimension = player_dim(host, player);
    let here = Selection {
        dimension: dimension.clone(),
        vessel,
        pos,
        port: 0,
    };
    // Settle leftovers first, so a click cannot discard an unpaid link.
    hose_returns::tick(host, level, &dimension);
    let mut next = vessel.map(|_| lock().clone());
    let result = host.transaction(|host, _| {
        let v = match (&mut next, vessel) {
            (Some(state), Some(id)) => Some(
                state
                    .vessels
                    .get_mut(&id)
                    .filter(|v| v.dimension == dimension)
                    .ok_or_else(|| error("missing"))?,
            ),
            _ => None,
        };
        let edited = change(host, player, level, v, here, held, sneaking)?;
        if let Some(s) = &next
            && edited.is_some()
        {
            persist(host, s)?;
        }
        Ok(edited)
    });
    match result {
        Ok(Some(other)) => {
            if let (Some(next), Some(id)) = (next, vessel) {
                let snap = next.vessels[&id].snapshot(grabber_of(&next.grabs, id));
                *lock() = next;
                broadcast_msg(host, &ServerMsg::Snapshot(snap));
            } else {
                host.block_entity_sync(pos);
                if other != pos {
                    host.block_entity_sync(other);
                }
            }
        }
        Err(msg) => tell_error(host, player.uuid(), msg),
        Ok(None) => (),
    }
}
