//! Only the server authorizes travel. The return point belongs to the player,
//! survives a save and is independent of the chart or the machine's lifetime.
use mod_api::{
    AttachmentCodec, AttachmentType, BlockPart, Compound, Hand, Holder, HostTransaction,
    InteractionResult, LevelRef, PlayerRef, Registrar, ServerHost, SoundSource, Tag, Text,
};

use crate::{Failure, number, text};

mod leap;
pub(super) use leap::leap;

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
    pub(super) const CHARTS: [(&'static str, Self); 2] = [
        ("create_quantum:lunar_chart", Self::Moon),
        ("create_quantum:belt_chart", Self::Belt),
    ];

    pub(super) fn chart(item: &str) -> Option<Self> {
        Self::CHARTS
            .into_iter()
            .find(|(id, _)| *id == item)
            .map(|(_, route)| route)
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

// A queued transfer can be vetoed by another mod even after teleport_to_level
// returns true. Hold the fare for a retry until the arrival actually happens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Flight {
    home: Option<Pos>,
    pending: Option<(&'static str, Pos)>,
    prepaid: i32,
}

impl Flight {
    fn read(data: &Compound) -> Self {
        let target = match data.get(&"Destination".into()) {
            Some(Tag::String(id)) => match id.to_string_lossy().as_ref() {
                MOON => Some(MOON),
                BELT => Some(BELT),
                HOME => Some(HOME),
                _ => None,
            },
            _ => None,
        };
        let prepaid = match data.get(&"Prepaid".into()) {
            Some(Tag::Int(qe)) if [Route::Moon.cost(), Route::Belt.cost()].contains(qe) => *qe,
            _ => 0,
        };
        Self {
            home: position(data, "Home"),
            pending: target.zip(position(data, "Arrival")),
            prepaid,
        }
    }

    fn write(&self) -> Compound {
        let mut data = Compound::new();
        if let Some(pos) = self.home {
            data.insert("Home".into(), Tag::IntArray(pos.to_vec()));
        }
        if let Some((dim, pos)) = self.pending {
            data.insert("Destination".into(), Tag::String(dim.into()));
            data.insert("Arrival".into(), Tag::IntArray(pos.to_vec()));
        }
        if self.prepaid > 0 {
            data.insert("Prepaid".into(), Tag::Int(self.prepaid));
        }
        data
    }

    fn book(&mut self, route: Route, from: Pos, target: Pos) -> i32 {
        let due = (route.cost() - self.prepaid).max(0);
        self.prepaid += due;
        self.home = Some(from);
        self.pending = Some((route.id(), target));
        due
    }

    fn confirm(&mut self) {
        if let Some((dim, _)) = self.pending.take() {
            if let Some(route) = Route::level(dim) {
                self.prepaid = (self.prepaid - route.cost()).max(0);
            } else {
                self.home = None;
            }
        }
    }
}

static ANCHOR: AttachmentType<Flight> = AttachmentType {
    namespace: crate::ID,
    name: "departure",
    default: Flight::default,
    codec: Some(AttachmentCodec {
        encode: |value| Ok(value.write()),
        decode: |value| Ok(Flight::read(value)),
    }),
    copy_on_death: false,
    sync: false,
};

fn position(data: &Compound, key: &str) -> Option<Pos> {
    let Tag::IntArray(coords) = data.get(&key.into())? else {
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
pub(super) fn safe(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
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

fn nearby(goal: Pos, border: [f64; 4], mut free: impl FnMut(Pos) -> bool) -> Option<Pos> {
    let [x, y, z] = goal;
    for radius in 0_i32..=4 {
        for dy in [0, 1, -1, 2, -2, 3, -3, 4, -4] {
            for dx in -radius..=radius {
                for dz in -radius..=radius {
                    if dx.abs().max(dz.abs()) != radius {
                        continue;
                    }
                    let p = [x + dx, y + dy, z + dz];
                    if within_border(p, border) && free(p) {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

fn landing(host: &dyn ServerHost, dest: &str, goal: Pos) -> Result<Pos, Failure> {
    let border = host
        .level(host.dimension())
        .and_then(|l| l.world_border(host))
        .ok_or(Failure::Unavailable)?;
    if !within_border(goal, border) {
        return Err(Failure::Message("create_quantum.border"));
    }
    // The server opens an unloaded destination only after accepting the trip.
    // Check it again in player_changed_dimension, when the chunks are ready.
    let Some(level) = host.level(dest).filter(|level| level.is_loaded(host, goal)) else {
        return if dest == host.dimension() {
            Err(Failure::Unavailable)
        } else {
            Ok(goal)
        };
    };
    nearby(goal, border, |p| safe(host, level, p))
        .ok_or(Failure::Message("create_quantum.obstructed"))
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
    if !player
        .entity()
        .teleport_to_level(host, dest, center(pos), None)
    {
        return Err(Failure::Unavailable);
    }
    player.set_item_cooldown(host, COOLDOWN, 30);
    Ok(())
}

// The cockpit keeps the ship's ticket. The pilot can also recall on foot
// using a chart or relay, even after saving and reopening the destination.
pub(super) fn rocket_anchor(host: &mut dyn ServerHost, player: PlayerRef, home: Option<Pos>) {
    let holder = Holder::Player(player.uuid());
    let mut flight = ANCHOR
        .get_existing(host, holder)
        .ok()
        .flatten()
        .unwrap_or_default();
    flight.pending = None;
    flight.home = home;
    if flight == Flight::default() {
        let _ = ANCHOR.remove(host, holder);
    } else {
        let _ = ANCHOR.set(host, holder, flight);
    }
}

pub(super) fn launch(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    route: Route,
    debit: impl FnOnce(&mut dyn ServerHost, i32) -> Result<(), Failure>,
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
    let holder = Holder::Player(player.uuid());
    let mut flight = ANCHOR
        .get_existing(host, holder)
        .map_err(|_| Failure::Unavailable)?
        .unwrap_or_default();
    let due = flight.book(route, takeoff, target);
    host.transaction(|host, _| {
        if due > 0 {
            debit(host, due)?;
        }
        ANCHOR
            .set(host, holder, flight)
            .map_err(|_| Failure::Unavailable)?;
        // Last fallible operation. A refused transfer rolls back both journaled writes.
        jump(host, player, route.id(), target)
    })
}

fn recall(host: &mut dyn ServerHost, player: PlayerRef) -> Result<(), Failure> {
    available(host, player)?;
    if Route::level(host.dimension()).is_none()
        && host.dimension() != crate::rocket::blueprint::ORBIT
    {
        return Err(Failure::Message("create_quantum.space_only"));
    }
    let holder = Holder::Player(player.uuid());
    let mut flight = ANCHOR
        .get_existing(host, holder)
        .map_err(|_| Failure::Unavailable)?
        .unwrap_or_default();
    let level = player.level(host).ok_or(Failure::Unavailable)?;
    // The player may have disconnected in transit and logged back in at
    // the destination without receiving player_changed_dimension.
    if flight
        .pending
        .is_some_and(|(dim, _)| dim == host.dimension())
    {
        flight.confirm();
    }
    let spawn = || level.respawn_data(host).map(|s| s.pos);
    let dest = flight
        .home
        .and_then(|pos| landing(host, HOME, pos).ok())
        .or_else(|| landing(host, HOME, spawn()?).ok())
        .ok_or(Failure::Message("create_quantum.obstructed"))?;
    flight.pending = Some((HOME, dest));
    host.transaction(|host, _| {
        ANCHOR
            .set(host, holder, flight)
            .map_err(|_| Failure::Unavailable)?;
        jump(host, player, HOME, dest)
    })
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
    let factor = if dim == crate::rocket::blueprint::ORBIT {
        Some(0.05)
    } else {
        Route::level(&dim).map(|route| match route {
            Route::Moon => 1. / 6.,
            Route::Belt => 1. / 10.,
        })
    };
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

// A bridge or sky base may have been dismantled while the player was away.
// When the old height is entirely empty, check the actual surface underneath.
fn home_surface(host: &dyn ServerHost, level: LevelRef, [x, _, z]: Pos) -> Option<Pos> {
    let border = level.world_border(host)?;
    let mut columns: Vec<_> = (-4..=4)
        .flat_map(|dx| (-4..=4).map(move |dz| (x + dx, z + dz)))
        .collect();
    columns.sort_unstable_by_key(|&(a, b)| (a - x).pow(2) + (b - z).pow(2));
    let heights = host
        .surface_heights(HOME, &columns, mod_api::Heightmap::MotionBlocking)
        .ok()?;
    columns
        .into_iter()
        .zip(heights)
        .find_map(|((a, b), height)| {
            let p = [a, height?, b];
            (within_border(p, border) && safe(host, level, p)).then_some(p)
        })
}

// Only correct a landing requested by this drive, never a portal, a death, or
// a command moving a player to some other position in the same dimension.
fn settle(host: &mut dyn ServerHost, player: PlayerRef, dim: &str) -> Result<(), Failure> {
    let holder = Holder::Player(player.uuid());
    let Some(mut flight) = ANCHOR
        .get_existing(host, holder)
        .map_err(|_| Failure::Unavailable)?
    else {
        return Ok(());
    };
    let Some((target, goal)) = flight.pending else {
        return Ok(());
    };
    if dim != target
        || player
            .entity()
            .position(host)
            .map(|p| p.map(|v| v.floor() as i32))
            != Some(goal)
    {
        return Ok(());
    }
    let site = landing(host, dim, goal);
    let site = match site {
        Ok(pos) => pos,
        Err(reason) if dim != HOME => {
            // Somebody built over an unloaded pad. Keep the fare for a retry
            // and send the traveller back once. Never bounce between levels.
            let pos = landing(host, HOME, flight.home.ok_or(Failure::Unavailable)?)?;
            flight.pending = Some((HOME, pos));
            ANCHOR
                .set(host, holder, flight)
                .map_err(|_| Failure::Unavailable)?;
            jump(host, player, HOME, pos)?;
            return Err(reason);
        }
        Err(reason) => {
            let level = player.level(host).ok_or(Failure::Unavailable)?;
            home_surface(host, level, goal)
                .or_else(|| landing(host, HOME, level.respawn_data(host)?.pos).ok())
                .ok_or(reason)?
        }
    };
    if site != goal && !player.entity().teleport_to(host, center(site), None) {
        return Err(Failure::Unavailable);
    }
    player.entity().reset_fall_distance(host);
    flight.confirm();
    if flight == Flight::default() {
        ANCHOR
            .remove(host, holder)
            .map_err(|_| Failure::Unavailable)?;
    } else {
        ANCHOR
            .set(host, holder, flight)
            .map_err(|_| Failure::Unavailable)?;
    }
    Ok(())
}

pub(super) fn arrived(host: &mut dyn ServerHost, event: &mod_api::PlayerChangedDimensionEvent<'_>) {
    if Route::level(event.to).is_none() && Route::level(event.from).is_none() {
        return;
    }
    gravity(host, event.player);
    let Some(player) = host.player(event.player) else {
        return;
    };
    if let Err(reason) = settle(host, player, event.to) {
        let _ = player.tell(host, reason.render());
        return;
    }
    let msg = match (Route::level(event.to), event.from) {
        (Some(Route::Moon), _) => "create_quantum.moon_arrival",
        (Some(Route::Belt), _) => "create_quantum.belt_arrival",
        (None, MOON | BELT) if event.to == HOME => "create_quantum.home",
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

pub(super) fn use_chart(host: &mut dyn ServerHost, player: PlayerRef, chart: Route) {
    if let Some(here) = Route::level(host.dimension()) {
        if player.is_secondary_use_active(host) == Some(true) {
            if let Err(msg) = recall(host, player) {
                let _ = player.action_bar(host, msg.render());
            }
        } else if let Some(pos) = player.entity().position(host) {
            let [x, _, z] = pos.map(|v| v.floor() as i32);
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
mod host_tests;
#[cfg(test)]
mod tests;
