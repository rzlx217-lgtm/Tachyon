//! Terrain is a pure function of world coordinates. In particular, a crater,
//! geode or asteroid shared by four chunks never depends on generation order.
use mod_api::{BlockKey, ChunkAccess, ChunkGenerator, DimensionSettings, Registrar};

use crate::rocket::blueprint::SPACE_HEIGHT;
use crate::travel::{BELT, LANDING, MOON, RELAY, Route};

const SURFACE: &str = "create_quantum:celestial";
const PAD: &str = "create_quantum:landing_tile";
const DUST: &str = "create_quantum:regolith";
const PRISM: &str = "create_quantum:lunar_prism";
const ROCK: &str = "create_quantum:meteorite";
const STAR: &str = "create_quantum:stellar_ore";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Material {
    Dust,
    Prism,
    Rock,
    Star,
    Basalt,
    Calcite,
    Copper,
    Iron,
    Light,
    Pad,
    Relay,
    Bedrock,
}

const PALETTE: [&str; 12] = [
    DUST,
    PRISM,
    ROCK,
    STAR,
    "minecraft:polished_basalt",
    "minecraft:calcite",
    "create_quantum:beacon_post",
    "minecraft:raw_iron_block",
    "create_quantum:apron_light",
    PAD,
    RELAY,
    "minecraft:bedrock",
];

struct Space([BlockKey; PALETTE.len()]);

pub(super) fn register(r: &mut dyn Registrar) {
    let keys = PALETTE.map(|id| r.block_key(id));
    r.register_chunk_generator(SURFACE, Space(keys));
    for route in [Route::Moon, Route::Belt] {
        r.register_dimension(route.id(), settings(route));
    }
    let mut vacuum = settings(Route::Belt);
    vacuum.fog_color = Some("#020305".into());
    vacuum.ambient_light = 0.6;
    r.register_dimension(crate::rocket::blueprint::ORBIT, vacuum);
}

fn settings(route: Route) -> DimensionSettings {
    let moon = route == Route::Moon;
    DimensionSettings {
        min_y: 0,
        height: SPACE_HEIGHT,
        logical_height: SPACE_HEIGHT,
        sea_level: Some(0),
        generator: SURFACE.into(),
        biome: "minecraft:the_void".into(),
        // Vacuum has no atmospheric glow, but exposed terrain still receives
        // sunlight. Keep the void dark and make the rim of each asteroid visible.
        has_skylight: true,
        has_fixed_time: true,
        sky_light_level: 15.,
        skybox: "end".into(),
        day_cycle: "none".into(),
        sky_color: Some("#020305".into()),
        fog_color: Some(if moon { "#252930" } else { "#17191d" }.into()),
        ambient_light: if moon { 0.47 } else { 0.36 },
        water_evaporates: true,
        nether_portal_spawns_piglin: false,
        can_start_raid: false,
        bed_can_sleep: "never".into(),
        bed_can_set_spawn: "never".into(),
        straw_bed_can_sleep: "never".into(),
        straw_bed_can_set_spawn: "never".into(),
        ..Default::default()
    }
}

impl ChunkGenerator for Space {
    fn build_terrain(&self, chunk: &mut dyn ChunkAccess) {
        // The orbital rendezvous platform is also a safe place to reconnect
        // after a lost network session. Nothing generates in the flight volume.
        if chunk.level() == crate::rocket::blueprint::ORBIT {
            if chunk.pos().x == 0 && chunk.pos().z == 0 {
                let keys = self.0.map(|key| chunk.state(key));
                for dx in -6_i32..=6 {
                    for dz in -6_i32..=6 {
                        let r = dx.abs().max(dz.abs());
                        if r > 1 && dx.abs() > 1 && dz.abs() > 1 && r < 6 {
                            continue;
                        }
                        let m = if r == 6 && (dx + dz) % 2 == 0 {
                            Material::Light
                        } else {
                            Material::Pad
                        };
                        chunk.set_block([8 + dx, 64, 8 + dz], keys[m as usize]);
                    }
                }
                chunk.set_block([8, 65, 5], keys[Material::Relay as usize]);
            }
            return;
        }
        let route = match chunk.level() {
            MOON => Route::Moon,
            BELT => Route::Belt,
            _ => return,
        };
        let blocks = self.0.map(|key| chunk.state(key));
        let corner = chunk.pos();
        let seed = chunk.seed() as u64;
        for x in corner.x * 16..corner.x * 16 + 16 {
            for z in corner.z * 16..corner.z * 16 + 16 {
                column(route, seed, x, z, |y, material| {
                    chunk.set_block([x, y, z], blocks[material as usize]);
                });
            }
        }
    }
}

fn sample(seed: u64, x: i32, z: i32) -> u64 {
    let mut v = seed
        ^ (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (z as u64).wrapping_mul(0xd1b5_4a32_d192_ed03);
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    v ^ (v >> 31)
}

fn rolling(seed: u64, x: i32, z: i32, span: i32) -> f64 {
    let [i, j] = [x, z].map(|p| p.div_euclid(span));
    let [tx, tz] = [x, z].map(|p| {
        let t = f64::from(p.rem_euclid(span)) / f64::from(span);
        t * t * (3. - 2. * t)
    });
    let n = |dx, dz| (sample(seed, i + dx, j + dz) & 255) as f64 / 255. - 0.5;
    let row = |dz| n(0, dz) * (1. - tx) + n(1, dz) * tx;
    row(0) * (1. - tz) + row(1) * tz
}

fn moon_height(seed: u64, x: i32, z: i32) -> i32 {
    let [cx, cz] = [x, z].map(|p| p.div_euclid(48) * 48 + 24);
    let key = sample(seed ^ 54, cx, cz);
    let [dx, dz] = [
        x - cx + ((key >> 8) % 9) as i32 - 4,
        z - cz + ((key >> 16) % 9) as i32 - 4,
    ];
    let d = f64::from(dx * dx + dz * dz).sqrt() / (7. + (key % 10) as f64);
    let rim = (1. - (d - 1.).abs() * 5.).max(0.) * 2.8;
    let bowl = (1. - d * d).max(0.) * 6.5;
    let relief = rolling(seed, x, z, 38) * 16. + rolling(seed ^ 88, x, z, 9) * 3. + rim - bowl;
    let [dx, dz] = [(x - LANDING[0]).abs(), (z - LANDING[2]).abs()];
    let fade = (f64::from(dx.max(dz) - 6) / 14.).clamp(0., 1.);
    64 + (relief * fade).round() as i32
}

// A survey always names a real outcrop, including west and north of zero.
// The chart names a landmark even if the player already mined its crystals.
pub(super) fn survey(route: Route, x: i32, z: i32) -> [i32; 2] {
    let offset = if route == Route::Moon { 30 } else { 40 };
    [x, z].map(|p| (p - offset + 32).div_euclid(64) * 64 + offset)
}

fn column(route: Route, seed: u64, x: i32, z: i32, mut put: impl FnMut(i32, Material)) {
    use Material::*;
    // A second berth has a clear overhead cylinder for an individually
    // built launch vehicle. It never occupies the relay or the small pad.
    let [bx, _, bz] = crate::rocket::blueprint::BERTH;
    let (dx, dz) = ((x - bx).abs(), (z - bz).abs());
    let rim = dx.max(dz);
    let bridge = dx <= 1 && (bz + 10..LANDING[2] - 4).contains(&z);
    if rim <= 9 || bridge {
        if route == Route::Moon {
            put(0, Bedrock);
            for i in 1..63 {
                put(i, Basalt);
            }
        } else if rim <= 9 {
            for i in (52 + rim)..63 {
                put(i, Rock);
            }
        }
        put(63, Basalt);
        let edge = if bridge {
            dx == 1 && z.rem_euclid(4) == 0
        } else {
            rim == 9 && (dx + dz) % 3 == 0 || rim == 8 && dx == dz
        };
        put(64, if edge { Light } else { Pad });
        if rim == 9 && dx == dz {
            for i in 65..=69 {
                put(i, Copper);
            }
            put(70, Light);
        }
        return;
    }
    let [sx, sz] = survey(route, x, z);
    let [u, v] = [x - sx, z - sz];
    let near = u * u + v * v;
    let key = sample(seed, x, z);
    let [ax, az] = [(x - LANDING[0]).abs(), (z - LANDING[2]).abs()];
    let pad = ax.max(az) <= 4 && ax + az <= 7;
    match route {
        Route::Moon => {
            let top = moon_height(seed, x, z);
            put(0, Bedrock);
            for y in 1..=top {
                let depth = top - y;
                let material = if depth < 3 {
                    Dust
                } else if depth < 7 {
                    Calcite
                } else {
                    Basalt
                };
                put(y, material);
            }
            // Two broken arches of light around each exposed crystal bed.
            if near <= 5 {
                let h = 1 + (key % 3) as i32 + i32::from(near == 0) * 2;
                for y in 0..=h {
                    put(top + y, if y == 0 { Calcite } else { Prism });
                }
            } else if u.abs() == 4 && v.abs() <= 1 {
                for y in 1..=5 - v.abs() {
                    put(top + y, if y == 5 { Light } else { Basalt });
                }
            } else if v == 0 && u.abs() == 3 {
                put(moon_height(seed, sx + u.signum() * 4, z) + 5, Copper);
            }
        }
        Route::Belt => {
            let [cx, cz] = [x, z].map(|p| (p + 8).div_euclid(32) * 32 + 8);
            let hub = [cx, cz] == [LANDING[0], LANDING[2]];
            let s = sample(seed ^ 777, cx, cz);
            let [rx, rz] = if hub {
                [14, 14]
            } else {
                [8 + (s % 7) as i32, 8 + ((s >> 9) % 7) as i32]
            };
            let [dx, dz] = [x - cx, z - cz];
            let radius =
                f64::from(dx * dx) / f64::from(rx * rx) + f64::from(dz * dz) / f64::from(rz * rz);
            let rough = rolling(seed ^ 321, x, z, 4);
            let shape = 1. - radius + 0.28 * rough;
            if shape <= 0. {
                return;
            }
            let center = if hub {
                57
            } else {
                47 + ((s >> 25) % 34) as i32
            };
            let half = (shape.sqrt() * (5. + ((s >> 13) % 6) as f64)).round() as i32;
            let top = if hub {
                64 - (radius * 4.).floor() as i32
            } else {
                center + half
            };
            for y in center - half - 2..=top {
                let m = if near <= 5 && y >= top - 1 {
                    Star
                } else if y < top - 2 && (key ^ y as u64).is_multiple_of(79) {
                    Iron
                } else if (key % 13) < 3 {
                    Basalt
                } else {
                    Rock
                };
                put(y, m);
            }
            if (u.abs() == 3 && v.abs() == 3) || (near == 0) {
                for y in 1..=4 {
                    put(top + y, if y == 4 { Light } else { Copper });
                }
            }
        }
    }
    if pad {
        let edge = ax.max(az) == 4;
        put(
            64,
            if edge && (ax + az) % 2 == 0 {
                Light
            } else {
                Pad
            },
        );
        if [x, z] == [8, 5] {
            put(65, Relay);
        } else if ax == 3 && az == 3 {
            put(65, Copper);
            put(66, Light);
        }
    }
}

#[cfg(test)]
mod tests;
