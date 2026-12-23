//! Server-side throttled particles and sounds for active Aeronautics vessels.

use std::sync::OnceLock;

use aeronautics_physics::math::{quat_rotate_inv, v_len, v_scale};
use aeronautics_physics::{BlockRole, RigidContraption, catalog};
use mod_api::{LevelRef, ParticleKey, ParticleOptions, Registrar, ServerHost, SoundSource};

static FLAME: OnceLock<ParticleKey> = OnceLock::new();
static SOUL_FLAME: OnceLock<ParticleKey> = OnceLock::new();
static SMOKE: OnceLock<ParticleKey> = OnceLock::new();
static CLOUD: OnceLock<ParticleKey> = OnceLock::new();
static END_ROD: OnceLock<ParticleKey> = OnceLock::new();

pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = FLAME.set(r.particle_key("minecraft:flame"));
    let _ = SOUL_FLAME.set(r.particle_key("minecraft:soul_fire_flame"));
    let _ = SMOKE.set(r.particle_key("minecraft:smoke"));
    let _ = CLOUD.set(r.particle_key("minecraft:cloud"));
    let _ = END_ROD.set(r.particle_key("minecraft:end_rod"));
}

/// Emits subtle physics-beam motes around a vessel held by `creative_physics_staff`.
pub(crate) fn tick_grab_fx(
    host: &mut dyn ServerHost,
    level: LevelRef,
    body: &RigidContraption,
    tick: u64,
) {
    if (tick + body.id) % 3 != 0 {
        return;
    }
    if let Some(&key) = END_ROD.get().or_else(|| CLOUD.get()) {
        let cm = body.local_to_world(body.mass.center_of_mass);
        let opts = ParticleOptions::simple(key);
        level.send_particles(host, &opts, None, cm, [0.35, 0.35, 0.35], 0.01, 1);
    }
}

fn wash_origin(body: &RigidContraption, cell: &aeronautics_physics::BlockCell) -> Option<[f64; 3]> {
    let rpm = body
        .blade_rpm(cell.local)
        .or_else(|| body.onboard.drives.get(&cell.local).copied())
        .unwrap_or(body.engine_rpm);
    if rpm.abs() <= 12. {
        return None;
    }
    let up = quat_rotate_inv(body.orientation, [0., 1., 0.]);
    let axis = aeronautics_physics::aero::propeller_axis(cell, up);
    let wash = v_scale(axis, -0.85 * f64::from(rpm.signum()));
    Some(body.local_to_world([0, 1, 2].map(|i| f64::from(cell.local[i]) + 0.5 + wash[i])))
}

/// Emits throttled flames, propeller wash, wheel dust, and ambient burner crackles.
pub(crate) fn tick_vessel_fx(
    host: &mut dyn ServerHost,
    level: LevelRef,
    body: &RigidContraption,
    tick: u64,
) {
    if (tick + body.id) % 4 != 0 {
        return;
    }

    let mut burner_count = 0_usize;
    let mut prop_count = 0_usize;
    let mut first_prop_world: Option<[f64; 3]> = None;
    for cell in &body.blocks {
        let role = catalog::classify(&cell.id).role;
        match role {
            BlockRole::Burner if body.burner_heat > 0 && burner_count < 6 => {
                burner_count += 1;
                let world = body.local_to_world([
                    f64::from(cell.local[0]) + 0.5,
                    f64::from(cell.local[1]) + 0.9,
                    f64::from(cell.local[2]) + 0.5,
                ]);
                let flame_key = if body.burner_heat >= 11 {
                    SOUL_FLAME.get().or_else(|| FLAME.get())
                } else {
                    FLAME.get()
                };
                if let Some(&key) = flame_key {
                    let opts = ParticleOptions::simple(key);
                    level.send_particles(host, &opts, None, world, [0.18, 0.12, 0.18], 0.02, 2);
                }
                if let Some(&smoke_key) = SMOKE.get() {
                    let opts = ParticleOptions::simple(smoke_key);
                    level.send_particles(
                        host,
                        &opts,
                        None,
                        [world[0], world[1] + 0.15, world[2]],
                        [0.15, 0.1, 0.15],
                        0.03,
                        1,
                    );
                }
                if burner_count == 1 && (tick + body.id) % 24 == 0 {
                    let _ = level.play_sound(
                        host,
                        "minecraft:block.campfire.crackle",
                        world,
                        SoundSource::Blocks,
                        0.45,
                        if body.burner_heat >= 11 { 1.25 } else { 0.95 },
                    );
                }
            }
            BlockRole::Propeller | BlockRole::GyroPropeller if prop_count < 4 => {
                if let Some(&cloud_key) = CLOUD.get()
                    && let Some(world) = wash_origin(body, cell)
                {
                    prop_count += 1;
                    if first_prop_world.is_none() {
                        first_prop_world = Some(world);
                    }
                    let opts = ParticleOptions::simple(cloud_key);
                    level.send_particles(host, &opts, None, world, [0.15, 0.15, 0.15], 0.01, 1);
                }
            }
            _ => {}
        }
    }

    let rpm_abs = body
        .blade_rpms
        .iter()
        .map(|(_, rpm)| rpm.abs())
        .reduce(f32::max)
        .unwrap_or(body.engine_rpm.abs());
    if let Some(world) = first_prop_world
        && rpm_abs > 16.0
        && (tick + body.id) % 12 == 0
    {
        let vol = (0.18 + rpm_abs / 260.0).clamp(0.18, 0.48);
        let pitch = (0.72 + rpm_abs / 150.0).clamp(0.72, 1.55);
        let _ = level.play_sound(
            host,
            "minecraft:entity.phantom.flap",
            world,
            SoundSource::Blocks,
            vol,
            pitch,
        );
    }

    let speed = v_len(body.velocity);
    if speed > 1.5 {
        let mut wheel_count = 0_usize;
        let mut first_wheel_world: Option<[f64; 3]> = None;
        for wv in &body.wheel_visuals {
            if !wv.grounded || wheel_count >= 4 {
                continue;
            }
            wheel_count += 1;
            let drop = f64::from(wv.rest_length - wv.compression);
            let world = body.local_to_world([
                f64::from(wv.local[0]) + 0.5,
                f64::from(wv.local[1]) + 0.5 - drop,
                f64::from(wv.local[2]) + 0.5,
            ]);
            if first_wheel_world.is_none() {
                first_wheel_world = Some(world);
            }
            if speed > 2.0
                && let Some(&smoke_key) = SMOKE.get()
            {
                let opts = ParticleOptions::simple(smoke_key);
                level.send_particles(host, &opts, None, world, [0.18, 0.05, 0.18], 0.01, 1);
            }
        }
        if let Some(world) = first_wheel_world
            && (tick + body.id) % 12 == 0
        {
            let vol = (speed as f32 / 14.0).clamp(0.15, 0.5);
            let pitch = (0.75 + speed as f32 * 0.04).clamp(0.75, 1.35);
            let _ = level.play_sound(
                host,
                "minecraft:block.gravel.step",
                world,
                SoundSource::Blocks,
                vol,
                pitch,
            );
        }
    }
}

#[test]
fn smart_wash_follows_the_hinge_and_coasting_blade_sign() {
    use aeronautics_physics::{BlockCell, Facing, quat_from_euler};
    let rotor = BlockCell::new([0; 3], "aeronautics:smart_propeller", Facing::Up);
    let mut body = RigidContraption::from_blocks(1, [0.; 3], vec![rotor]);
    body.orientation = quat_from_euler(0., 0.4, 0.);
    body.onboard.drives.insert([0; 3], -64.);
    for rpm in [32., -32.] {
        body.blade_rpms = vec![([0; 3], rpm)];
        let [x, y, z] = wash_origin(&body, &body.blocks[0]).unwrap();
        assert!((x - 0.5).abs() < 1e-8 && (z - 0.5).abs() < 1e-8);
        assert!((y - 0.5 + 0.85 * f64::from(rpm.signum())).abs() < 1e-8);
    }
    body.blade_rpms[0].1 = 0.;
    assert!(wash_origin(&body, &body.blocks[0]).is_none());
}
