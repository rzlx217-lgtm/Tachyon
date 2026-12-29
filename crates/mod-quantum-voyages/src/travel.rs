//! Only the server authorizes travel. The return point belongs to the player,
//! survives a save and is independent of the chart or the machine's lifetime.
use mod_api::{
    AttachmentCodec, AttachmentType, BlockPart, Compound, Flow, Hand, Holder, HostSide,
    HostTransaction, InteractionResult, LevelRef, PlayerRef, Registrar, RightClickItemEvent,
    ServerHost, SoundSource, Tag, Text,
};

use crate::{Failure, number, text};

pub(super) const HOME: &str = "minecraft:overworld";
pub(super) const MOON: &str = "create_quantum:moon";
pub(super) const BELT: &str = "create_quantum:asteroid_belt";
pub(super) const RELAY: &str = "create_quantum:return_relay";
pub(super) const LANDING: [i32; 3] = [8, 65, 8];
const COOLDOWN: &str = "create_quantum:transit";
type Pos = [i32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    Moon,
    Belt,
}

impl Route {
    pub(super) fn chart(item: &str) -> Option<Self> {
        match item {
            "create_quantum:lunar_chart" => Some(Self::Moon),
            "create_quantum:belt_chart" => Some(Self::Belt),
            _ => None,
        }
    }

    pub(super) fn level(dim: &str) -> Option<Self> {
        match dim {
            MOON => Some(Self::Moon),
            BELT => Some(Self::Belt),
            _ => None,
        }
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Moon => MOON,
            Self::Belt => BELT,
        }
    }

    pub(super) fn cost(self) -> i32 {
        match self {
            Self::Moon => 2_000,
            Self::Belt => 4_000,
        }
    }
}

static ANCHOR: AttachmentType<Compound> = AttachmentType {
    namespace: crate::ID,
    name: "departure",
    default: Compound::new,
    codec: Some(AttachmentCodec {
        encode: |value| Ok(value.clone()),
        decode: |value| Ok(value.clone()),
    }),
    copy_on_death: false,
    sync: false,
};

fn home(data: &Compound) -> Option<Pos> {
    let Tag::IntArray(coords) = data.get(&"Home".into())? else {
        return None;
    };
    let [x, y, z]: Pos = coords.as_slice().try_into().ok()?;
    ((-30_000_000..30_000_000).contains(&x)
        && (-30_000_000..30_000_000).contains(&z)
        && (-2032..2032).contains(&y))
    .then_some([x, y, z])
}

fn center([x, y, z]: Pos) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
}

fn within_border([x, _, z]: Pos, [x0, z0, x1, z1]: [f64; 4]) -> bool {
    f64::from(x) >= x0 && f64::from(z) >= z0 && f64::from(x + 1) <= x1 && f64::from(z + 1) <= z1
}

// Only choose existing surfaces. Do not carve an exit in somebody's base.
fn safe(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
    // The server's broad collision query only works in the active
    // dimension. Floor heights and block states also read parked levels.
    let [x, y, z] = pos;
    if level.block_floor_height(host, pos) != Some(0.) {
        return false;
    }
    let block = |at| {
        level
            .block_state(host, at)
            .and_then(|s| host.block_state_string(s))
    };
    let clear = |at| {
        matches!(
            block(at).as_deref(),
            Some("minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
        )
    };
    clear(pos)
        && clear([x, y + 1, z])
        && block([x, y - 1, z]).is_some_and(|below| {
            !matches!(
                below.split('[').next(),
                Some(
                    "minecraft:magma_block"
                        | "minecraft:campfire"
                        | "minecraft:soul_campfire"
                        | "minecraft:cactus"
                        | "minecraft:powder_snow"
                )
            )
        })
}

fn landing(host: &dyn ServerHost, dest: &str, goal: Pos) -> Result<Pos, Failure> {
    let border = host
        .level(host.dimension())
        .and_then(|l| l.world_border(host))
        .ok_or(Failure::Unavailable)?;
    if !within_border(goal, border) {
        return Err(Failure::Message("create_quantum.border"));
    }
    // The first journey opens a new level. The generator guarantees its pad.
    // A parked level may have unloaded the arrival chunk since the last visit.
    let Some(level) = host.level(dest).filter(|level| level.is_loaded(host, goal)) else {
        return Ok(goal);
    };
    let [x, y, z] = goal;
    for dy in [0, 1, -1, 2, -2, 3] {
        for (dx, dz) in [
            (0, 0),
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
            (-1, -1),
        ] {
            let p = [x + dx, y + dy, z + dz];
            if within_border(p, border) && safe(host, level, p) {
                return Ok(p);
            }
        }
    }
    Err(Failure::Message("create_quantum.obstructed"))
}

fn available(host: &dyn ServerHost, player: PlayerRef) -> Result<(), Failure> {
    if player.is_spectator(host) != Some(false)
        || player.is_fake(host) != Some(false)
        || player.entity().is_passenger(host) == Some(true)
        || player.entity().is_vehicle(host) == Some(true)
    {
        return Err(Failure::Message("create_quantum.dismount"));
    }
    if player.has_item_cooldown(host, COOLDOWN) != Some(false) {
        return Err(Failure::Message("create_quantum.cooldown"));
    }
    Ok(())
}

fn jump(host: &mut dyn ServerHost, player: PlayerRef, dest: &str, pos: Pos) -> Result<(), Failure> {
    let entity = player.entity();
    let velocity = entity.velocity(host);
    entity.set_velocity(host, [0.; 3]);
    if !entity.teleport_to_level(host, dest, center(pos), None) {
        if let Some(old) = velocity {
            entity.set_velocity(host, old);
        }
        return Err(Failure::Unavailable);
    }
    entity.reset_fall_distance(host);
    player.set_item_cooldown(host, COOLDOWN, 30);
    Ok(())
}

pub(super) fn launch(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    route: Route,
    debit: impl FnOnce(&mut dyn ServerHost) -> Result<(), Failure>,
) -> Result<(), Failure> {
    available(host, player)?;
    if host.dimension() != HOME {
        return Err(Failure::Message("create_quantum.overworld"));
    }
    let from = player
        .entity()
        .position(host)
        .ok_or(Failure::Unavailable)?
        .map(|v| v.floor() as i32);
    let takeoff = landing(host, HOME, from)?;
    let target = landing(host, route.id(), LANDING)?;
    host.transaction(|host, _| {
        debit(host)?;
        let data = Compound::from([("Home".into(), Tag::IntArray(takeoff.to_vec()))]);
        ANCHOR
            .set(host, Holder::Player(player.uuid()), data)
            .map_err(|_| Failure::Unavailable)?;
        // Last fallible operation. A refused transfer rolls back both journaled writes.
        jump(host, player, route.id(), target)
    })
}

fn recall(host: &mut dyn ServerHost, player: PlayerRef) -> Result<(), Failure> {
    available(host, player)?;
    if Route::level(host.dimension()).is_none() {
        return Err(Failure::Message("create_quantum.space_only"));
    }
    let saved = ANCHOR
        .get_existing(host, Holder::Player(player.uuid()))
        .map_err(|_| Failure::Unavailable)?;
    let level = player.level(host).ok_or(Failure::Unavailable)?;
    let spawn = || level.respawn_data(host).map(|s| s.pos);
    let dest = saved
        .as_ref()
        .and_then(home)
        .and_then(|pos| landing(host, HOME, pos).ok())
        .or_else(|| landing(host, HOME, spawn()?).ok())
        .ok_or(Failure::Message("create_quantum.obstructed"))?;
    jump(host, player, HOME, dest)
}

// Use transient modifiers so a save opened without the mod never traps a player in low
// gravity. Read the player's actual level, since login may run in another player's world.
pub(super) fn gravity(host: &mut dyn ServerHost, uuid: u128) {
    use mod_api::{AttributeModifier, AttributeOperation::*, Identifier, ModifierLifetime};
    let Some(player) = host.player(uuid) else {
        return;
    };
    let Some(dim) = player.level(host).and_then(|l| l.dimension().id(host)) else {
        return;
    };
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let factor = Route::level(&dim).map(|route| match route {
        Route::Moon => 1. / 6.,
        Route::Belt => 1. / 10.,
    });
    let field = Identifier::parse("create_quantum:local_gravity").unwrap();
    // Ordinary jumps are higher too. Leave enough clearance to land on level ground.
    for (attribute, operation, amount) in [
        (
            "minecraft:gravity",
            AddMultipliedTotal,
            factor.map(|f| f - 1.),
        ),
        (
            "minecraft:fall_damage_multiplier",
            AddMultipliedTotal,
            factor.map(|f| f - 1.),
        ),
        (
            "minecraft:safe_fall_distance",
            AddValue,
            factor.map(|f| 1. / f),
        ),
    ] {
        if let Some(delta) = amount {
            living.replace_attribute_modifier(
                host,
                attribute,
                AttributeModifier::new(field.clone(), delta, operation),
                ModifierLifetime::Transient,
            );
        } else {
            living.remove_attribute_modifier(host, attribute, &field);
        }
    }
}

pub(super) fn arrived(host: &mut dyn ServerHost, event: &mod_api::PlayerChangedDimensionEvent<'_>) {
    if Route::level(event.to).is_none() && Route::level(event.from).is_none() {
        return;
    }
    gravity(host, event.player);
    let Some(player) = host.player(event.player) else {
        return;
    };
    let msg = match (Route::level(event.to), event.from) {
        (Some(Route::Moon), _) => "create_quantum.moon_arrival",
        (Some(Route::Belt), _) => "create_quantum.belt_arrival",
        (None, MOON | BELT) if event.to == HOME => {
            let _ = ANCHOR.remove(host, Holder::Player(event.player));
            "create_quantum.home"
        }
        _ => return,
    };
    let _ = player.tell(host, text(msg));
    if let Some(level) = player.level(host)
        && let Some(pos) = player.entity().position(host)
    {
        let _ = level.play_sound(
            host,
            "minecraft:block.portal.travel",
            pos,
            SoundSource::Players,
            0.45,
            1.4,
        );
    }
}

pub(super) fn use_chart(host: HostSide<'_>, event: &mut RightClickItemEvent<'_>) -> Flow {
    let HostSide::Server(host) = host else {
        return Flow::Continue;
    };
    if event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(chart) = Route::chart(&event.click.stack.item().id(host)) else {
        return Flow::Continue;
    };
    let Some(player) = host.player(event.click.player) else {
        return Flow::Continue;
    };
    if let Some(here) = Route::level(host.dimension()) {
        if player.is_secondary_use_active(host) == Some(true) {
            if let Err(msg) = recall(host, player) {
                let _ = player.action_bar(host, msg.render());
            }
        } else {
            let [x, _, z] = event.click.pos;
            let [sx, sz] = crate::space::survey(here, x, z);
            let key = match here {
                Route::Moon => "create_quantum.moon_scan",
                Route::Belt => "create_quantum.belt_scan",
            };
            let _ = player.action_bar(host, Text::translate(key, vec![number(sx), number(sz)]));
        }
    } else {
        let _ = player.action_bar(
            host,
            Text::translate("create_quantum.chart", vec![number(chart.cost())]),
        );
    }
    *event.cancellation_result = InteractionResult::Consume;
    Flow::Cancel
}

struct Relay;

pub(super) fn register(r: &mut dyn Registrar) {
    let key = r.block_key(RELAY);
    r.block_part(key, Relay);
}

#[mod_api::horizon_part]
impl BlockPart for Relay {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        if event.click.hand != Hand::Main || event.click.stack.is_some() {
            return None;
        }
        let player = host.player(event.click.player)?;
        if let Err(msg) = recall(host, player) {
            let _ = player.action_bar(host, msg.render());
        }
        Some(InteractionResult::Success)
    }
}

#[cfg(test)]
mod tests;
