//! A one-cell jump to a visible surface. Only the server casts the ray and
//! chooses a landing. Never search through a wall or bridge a missing chunk.
use mod_api::{BlockFace, ClipBlock, ClipFluid, ClipHit, LevelRef, SupportType};

use super::{
    Failure, HostTransaction, PlayerRef, Pos, Route, ServerHost, SoundSource, available, center,
    safe, text, within_border,
};
use crate::machines::{CHARGED, EMPTY, exchange_cell};

const RANGE: f64 = 48.;
const NO_TARGET: Failure = Failure::Message("create_quantum.no_target");

fn target(host: &dyn ServerHost, level: LevelRef, player: PlayerRef) -> Option<Pos> {
    let entity = player.entity();
    let eye = entity.eye_position(host)?;
    let dir = entity.view_vector(host)?;
    let end = std::array::from_fn(|i| eye[i] + dir[i] * RANGE);
    let hit = level.clip(host, eye, end, ClipBlock::Collider, ClipFluid::None)?;
    landing_site(host, level, entity.position(host)?, hit)
}

pub(super) fn landing_site(
    host: &dyn ServerHost,
    level: LevelRef,
    feet: [f64; 3],
    hit: ClipHit,
) -> Option<Pos> {
    if hit.miss || hit.inside || hit.world_border || hit.face != BlockFace::Up {
        return None;
    }
    let [x, y, z] = hit.block;
    let site = [x, y + 1, z];
    let dest = center(site);
    let distance_squared = (0..3).map(|i| (feet[i] - dest[i]).powi(2)).sum::<f64>();
    // Refuse near misses at the player's own feet.
    ((4.0_f64.powi(2)..=RANGE.powi(2)).contains(&distance_squared)
        && within_border(site, level.world_border(host)?)
        && level.block_face_sturdy(host, hit.block, BlockFace::Up, SupportType::Full)?
        && safe(host, level, site))
    .then_some(site)
}

pub(crate) fn leap(host: &mut dyn ServerHost, player: PlayerRef) -> Result<(), Failure> {
    if Route::level(host.dimension()).is_none() {
        return Err(NO_TARGET);
    }
    available(host, player)?;
    let level = player.level(host).ok_or(Failure::Unavailable)?;
    let site = target(host, level, player).ok_or(NO_TARGET)?;
    host.transaction(|host, _| {
        exchange_cell(host, player, CHARGED, EMPTY)?;
        player
            .entity()
            .teleport_to(host, center(site), None)
            .then_some(())
            .ok_or(Failure::Unavailable)
    })?;
    player.entity().reset_fall_distance(host);
    player.set_item_cooldown(host, super::COOLDOWN, 30);
    let _ = level.play_sound(
        host,
        "minecraft:entity.enderman.teleport",
        center(site),
        SoundSource::Players,
        0.65,
        1.4,
    );
    let _ = player.action_bar(host, text("create_quantum.jumped"));
    Ok(())
}
