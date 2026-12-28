use aeronautics_physics::{
    Pos, RigidContraption, VesselDrive,
    math::{Vec3, quat_rotate, v_add, v_cross, v_len, v_scale, v_sub},
};
use mod_api::{ClipBlock, ClipFluid, Compound, LevelRef, ServerHost};

const TRAPDOOR: &str = "minecraft:mangrove_trapdoor";
const START: f64 = 0.65;
const REACH: f64 = 0.50;

#[derive(Clone, Copy)]
pub(super) struct Barrel {
    center: Vec3,
    aim: Vec3,
    hit: Option<(f64, bool)>,
}

impl Barrel {
    pub(super) fn probe(
        host: &dyn ServerHost,
        level: LevelRef,
        body: Option<&RigidContraption>,
        pos: Pos,
        axis: Vec3,
    ) -> Option<Self> {
        let local = pos.map(|n| f64::from(n) + 0.5);
        let (center, aim) = body.map_or((local, axis), |b| {
            (b.local_to_world(local), quat_rotate(b.orientation, axis))
        });
        let from = v_add(center, v_scale(aim, START));
        let to = v_add(from, v_scale(aim, REACH));
        let clip = level.clip(host, from, to, ClipBlock::Collider, ClipFluid::None)?;
        let mut hit = if clip.miss {
            None
        } else {
            let block = host.block_state_string(level.block_state(host, clip.block)?)?;
            Some((
                v_len(v_sub(clip.location, from)),
                block.split('[').next() == Some(TRAPDOOR),
            ))
        };
        // The level's clip sees terrain only. Check captured collision shapes
        // as well, including thin panels and non-colliding decorations.
        if let Some(body) = body
            && let Some(contact) =
                crate::interact::raycast_vessel_blocks(&[(body.id, body)], from, aim, REACH)
            && hit.is_none_or(|(distance, _)| contact.distance < distance)
        {
            hit = Some((contact.distance, contact.block_id == TRAPDOOR));
        }
        Some(Self { center, aim, hit })
    }

    pub(super) fn blocked(self) -> bool {
        self.hit.is_some()
    }

    /// Retraction in units of the clip ray. The renderer uses half this value in blocks.
    pub(super) fn blocked_length(self) -> f32 {
        self.hit
            .map(|(distance, _)| (1.0 - distance / REACH + 0.1875).clamp(0.0, 2.0) as f32)
            .unwrap_or(0.0)
    }

    pub(super) fn can_fire(self) -> bool {
        self.hit.is_none_or(|(_, trapdoor)| trapdoor)
    }

    pub(super) fn round(self, ammo: Compound) -> Round {
        // Measure along the ray so rotating the hull or crossing the world
        // origin cannot change the length of the retracted barrel.
        let offset = match self.hit {
            Some((distance, true)) => (1.1875 - (distance / REACH).clamp(0., 1.)) / 1.725,
            _ => 1.2,
        };
        Round {
            center: self.center,
            muzzle: v_add(self.center, v_scale(self.aim, offset)),
            aim: self.aim,
            ammo,
        }
    }
}

pub(super) struct Round {
    center: Vec3,
    muzzle: Vec3,
    aim: Vec3,
    ammo: Compound,
}

impl Round {
    pub(super) fn fire(self, host: &mut dyn ServerHost) -> Option<i32> {
        mod_create::fire_mounted_potato(host, self.center, self.muzzle, self.aim, self.ammo)
    }
}

/// The physics step precedes the machine tick. Start at full strength on
/// the next step, then halve the impulse each tick as in AeroPhysics 1.3.3.
#[derive(Clone, Default)]
pub(crate) struct Recoil(std::collections::BTreeMap<usize, f64>);

impl Recoil {
    pub(super) fn start(&mut self, index: usize, split: i32) {
        self.0.insert(index, f64::from(split) * 0.5 * 0.2);
    }

    pub(crate) fn append(&mut self, offset: usize, other: Self) {
        self.0
            .extend(other.0.into_iter().map(|(i, value)| (i + offset, value)));
    }

    pub(crate) fn merge(&mut self, new: Self) {
        self.0.extend(new.0);
    }

    pub(crate) fn apply(&mut self, body: &RigidContraption, drive: &mut VesselDrive) {
        self.0.retain(|index, magnitude| {
            let Some(cell) = body.blocks.get(*index).filter(|b| b.id == super::BLOCK) else {
                return false;
            };
            let impulse = v_scale(cell.facing.unit(), -*magnitude);
            let center = cell.local.map(|n| f64::from(n) + 0.5);
            let arm = v_sub(center, body.mass.center_of_mass);
            // Rapier takes world linear momentum and body-local angular momentum.
            drive.impulse_linear =
                v_add(drive.impulse_linear, quat_rotate(body.orientation, impulse));
            drive.impulse_angular = v_add(drive.impulse_angular, v_cross(arm, impulse));
            *magnitude *= 0.5;
            *magnitude >= 1e-6
        });
    }
}
