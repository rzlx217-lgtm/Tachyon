//! The two `ScrollInput`s form one update. The server rechecks the world
//! before writing because the player can move or lift the receiver meanwhile.
use super::{
    Compound, CreateState, LevelRef, MODULATING, Pos, RANGE_LIMIT, ServerHost, Tag, Vec3, number,
    v_dot, v_sub,
};
use crate::{net::ServerMsg, server};
use mod_api::{GameMode, ItemStack, PlayerRef};

pub(crate) fn valid([min, max]: [i32; 2]) -> bool {
    1 <= min && min <= max && max <= RANGE_LIMIT
}

pub(crate) fn closest(data: &Compound) -> f64 {
    if let Some(Tag::Double(bits)) = data.get(&"DistanceToClosest".into()) {
        let distance = f64::from_bits(*bits);
        if (0.0..=f64::from(RANGE_LIMIT)).contains(&distance) {
            return distance;
        }
    }
    f64::from(RANGE_LIMIT)
}

// SimBlockEntityConfigurationPacket.maxRangeSqr is already squared. The
// reference point is the bottom centre of the cell, measured from the feet.
pub(super) fn bottom(pos: Pos) -> Vec3 {
    let [x, y, z] = pos.map(f64::from);
    [x + 0.5, y, z + 0.5]
}

pub(super) fn can_edit(
    host: &dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    target: Vec3,
    rider_feet: Option<Vec3>,
) -> bool {
    player.may_build(host) == Some(true)
        && player.game_mode(host) != Some(GameMode::Spectator)
        && level.in_place(host)
        && rider_feet
            .or_else(|| player.entity().position(host))
            .is_some_and(|feet| {
                let delta = v_sub(feet, target);
                v_dot(delta, delta) <= 20.0
            })
        && level.is_loaded(host, target.map(|n| n.floor() as i32))
}

pub(super) fn can_open(
    host: &dyn ServerHost,
    player: PlayerRef,
    stack: Option<&ItemStack>,
) -> bool {
    player.is_secondary_use_active(host) != Some(true)
        && !stack.is_some_and(|st| st.item().id(host) == "simulated:linked_typewriter")
}

pub(super) fn read(data: &Compound) -> [i32; 2] {
    let min = number(data, "MinRange").unwrap_or(8).clamp(1, RANGE_LIMIT);
    let max = number(data, "MaxRange")
        .unwrap_or(64)
        .clamp(min, RANGE_LIMIT);
    [min, max]
}

pub(super) fn set(data: &mut Compound, [min, max]: [i32; 2]) -> bool {
    if number(data, "MinRange") == Some(min) && number(data, "MaxRange") == Some(max) {
        return false;
    }
    data.insert("MinRange".into(), Tag::Int(min));
    data.insert("MaxRange".into(), Tag::Int(max));
    true
}

pub(super) fn open(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: Pos,
    stack: Option<&ItemStack>,
) -> bool {
    if !can_open(host, player, stack) || !can_edit(host, player, level, bottom(pos), None) {
        return false;
    }
    let Some(data) = host.block_entity(level, pos).and_then(|be| be.data(host)) else {
        return false;
    };
    let dimension = host.dimension().to_owned();
    server::lock().receiver_editors.remove(&player.uuid());
    server::send_to_player(
        host,
        player.uuid(),
        &ServerMsg::OpenReceiverRange {
            dimension,
            pos,
            range: read(&data),
            closest: closest(&data),
        },
    );
    true
}

pub(in crate::server) fn configure(
    host: &mut dyn ServerHost,
    uuid: u128,
    dimension: &str,
    pos: Pos,
    range: [i32; 2],
) {
    let Some(player) = host.player(uuid) else {
        return;
    };
    if player
        .dimension(host)
        .is_none_or(|dim| dim.to_string() != dimension)
    {
        return;
    }
    let Some(level) = host.level(dimension) else {
        return;
    };
    if !valid(range) || !can_edit(host, player, level, bottom(pos), None) {
        return;
    }
    let Some(text) = level
        .block_state(host, pos)
        .and_then(|s| host.block_state_string(s))
    else {
        return;
    };
    if CreateState::parse(&text).name != MODULATING {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let Some(mut data) = entity.data(host) else {
        return;
    };
    if !set(&mut data, range) {
        return;
    }
    // The normal block entity tick samples the new range and notifies the
    // support only when its signal changes. Keep both frequency slots intact.
    if entity.replace_data(host, data) == Ok(true) {
        host.block_entity_sync(pos);
    }
}
