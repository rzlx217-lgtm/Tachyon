//! LivingEntity water/lava travel and fluid escape/buoyancy velocity updates.
use crate::living_air::{LivingAirWorld, move_relative};
use crate::move_gate::MoveGate;
use horizon_core::geometry::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TravelFluidTag {
    Lava,
    EntityFloatable,
}
pub trait LivingFluidWorld: LivingAirWorld {
    fn in_water(&mut self) -> Result<bool, Self::Error>;
    fn sprinting(&mut self) -> Result<bool, Self::Error>;
    fn water_slow_down(&mut self) -> Result<f32, Self::Error>;
    fn water_movement_efficiency(&mut self) -> Result<f64, Self::Error>;
    fn dolphins_grace(&mut self) -> Result<bool, Self::Error>;
    fn fluid_height(&mut self, tag: TravelFluidTag) -> Result<f64, Self::Error>;
    fn fluid_jump_threshold(&mut self) -> Result<f64, Self::Error>;
    fn is_free(&mut self, offset: Vec3) -> Result<bool, Self::Error>;
    fn is_vehicle(&mut self) -> Result<bool, Self::Error>;
    fn can_float_while_ridden(&mut self) -> Result<bool, Self::Error>;
}

pub fn fluid_falling_adjusted_movement<W: LivingFluidWorld>(
    world: &mut W,
    gravity: f64,
    falling: bool,
    mut velocity: Vec3,
) -> Result<Vec3, W::Error> {
    if gravity != 0.0 && !world.sprinting()? {
        velocity.y = fluid_falling_y(gravity, falling, velocity.y);
    }
    Ok(velocity)
}
fn fluid_falling_y(gravity: f64, falling: bool, y: f64) -> f64 {
    if falling && (y - 0.005).abs() >= 0.003 && (y - gravity / 16.0).abs() < 0.003 {
        -0.003
    } else {
        y - gravity / 16.0
    }
}
pub fn jump_out_of_fluid<W: LivingFluidWorld>(world: &mut W, old_y: f64) -> Result<(), W::Error> {
    let mut velocity = world.velocity();
    if world.horizontal_collision() {
        let probe = Vec3::new(
            velocity.x,
            velocity.y + f64::from(0.6f32) - world.y() + old_y,
            velocity.z,
        );
        if world.is_free(probe)? {
            velocity.y = f64::from(0.3f32);
            world.set_velocity(velocity)?;
        }
    }
    Ok(())
}
pub fn travel_in_water<W: LivingFluidWorld>(
    world: &mut W,
    gate: &mut MoveGate,
    input: Vec3,
    gravity: f64,
    falling: bool,
    old_y: f64,
) -> Result<(), W::Error> {
    let mut slowdown = if world.sprinting()? {
        0.9f32
    } else {
        world.water_slow_down()?
    };
    let mut speed = 0.02f32;
    let mut efficiency = world.water_movement_efficiency()? as f32;
    if !world.on_ground()? {
        efficiency *= 0.5;
    }
    if efficiency > 0.0 {
        slowdown += (0.54600006f32 - slowdown) * efficiency;
        speed += (world.speed()? - speed) * efficiency;
    }
    if world.dolphins_grace()? {
        slowdown = 0.96;
    }
    move_relative(world, input, speed)?;
    world.move_self(gate, world.velocity())?;
    let mut velocity = world.velocity();
    if world.horizontal_collision() && world.on_climbable()? {
        velocity.y = 0.2;
    }
    velocity = Vec3::new(
        velocity.x * f64::from(slowdown),
        velocity.y * f64::from(0.8f32),
        velocity.z * f64::from(slowdown),
    );
    let velocity = fluid_falling_adjusted_movement(world, gravity, falling, velocity)?;
    world.set_velocity(velocity)?;
    jump_out_of_fluid(world, old_y)
}
pub fn travel_in_lava<W: LivingFluidWorld>(
    world: &mut W,
    gate: &mut MoveGate,
    input: Vec3,
    gravity: f64,
    falling: bool,
    old_y: f64,
) -> Result<(), W::Error> {
    move_relative(world, input, 0.02)?;
    world.move_self(gate, world.velocity())?;
    let height = world.fluid_height(TravelFluidTag::Lava)?;
    if height <= world.fluid_jump_threshold()? {
        let velocity = world.velocity();
        world.set_velocity(Vec3::new(
            velocity.x * 0.5,
            velocity.y * f64::from(0.8f32),
            velocity.z * 0.5,
        ))?;
        let velocity = fluid_falling_adjusted_movement(world, gravity, falling, world.velocity())?;
        world.set_velocity(velocity)?;
    } else {
        world.set_velocity(world.velocity().scale(0.5))?;
    }
    if gravity != 0.0 {
        let velocity = world.velocity();
        world.set_velocity(Vec3::new(
            velocity.x + 0.0,
            velocity.y + -gravity / 4.0,
            velocity.z + 0.0,
        ))?;
    }
    jump_out_of_fluid(world, old_y)
}
pub fn float_in_liquid_while_ridden<W: LivingFluidWorld>(
    world: &mut W,
    tag: TravelFluidTag,
) -> Result<(), W::Error> {
    if world.is_vehicle()? && world.can_float_while_ridden()? {
        let threshold = world.fluid_jump_threshold()?;
        if world.fluid_height(tag)? > threshold {
            let velocity = world.velocity();
            world.set_velocity(Vec3::new(
                velocity.x + 0.0,
                velocity.y + f64::from(0.04f32),
                velocity.z + 0.0,
            ))?;
        }
    }
    Ok(())
}
pub fn travel_in_fluid<W: LivingFluidWorld>(
    world: &mut W,
    gate: &mut MoveGate,
    input: Vec3,
) -> Result<(), W::Error> {
    let falling = world.velocity().y <= 0.0;
    let old_y = world.y();
    let gravity = world.effective_gravity()?;
    if world.in_water()? {
        travel_in_water(world, gate, input, gravity, falling, old_y)?;
    } else {
        travel_in_lava(world, gate, input, gravity, falling, old_y)?;
    }
    float_in_liquid_while_ridden(world, TravelFluidTag::EntityFloatable)
}

/// Levitite Blend uses a single immersion depth for its source and flowing
/// forms. The player interaction table already contains all fluids, including
/// those with no water or lava tag.
pub fn levitite_blend_height(trackers: &[crate::entity_fluid::FluidTracker]) -> f64 {
    trackers
        .iter()
        .filter(|t| {
            t.fluid
                .mod_fluid()
                .is_some_and(|fluid| fluid.get().id == "aeronautics:levitite_blend")
        })
        .map(|t| t.height)
        .fold(0.0, f64::max)
}

/// Capture the depth, gravity and falling flag before movement. Collision
/// resolution can change velocity and move the entity out of the fluid.
pub struct LevititeBlendTravel {
    gravity: f64,
    depth: f64,
    falling: bool,
}

impl LevititeBlendTravel {
    pub fn new(depth: f64, gravity: f64, crouching: bool, vertical_speed: f64) -> Self {
        Self {
            gravity: if crouching {
                gravity
            } else {
                gravity * (1.0 - depth).clamp(0.0, 1.0)
            },
            depth,
            falling: vertical_speed < 0.0,
        }
    }

    /// `LevititeBlendFluidType.move` damps all axes at depth. In shallow
    /// blend the vertical drag is 0.7F and vanilla's falling adjustment applies.
    pub fn after_move(self, velocity: Vec3, jump_threshold: f64, sprinting: bool) -> Vec3 {
        let mut result = velocity.scale(0.5);
        if self.depth <= jump_threshold {
            result.y = velocity.y * f64::from(0.7_f32);
            if self.gravity != 0.0 && !sprinting {
                result.y = fluid_falling_y(self.gravity, self.falling, result.y);
            }
        }
        result.y -= self.gravity / 4.0;
        result
    }
}

pub fn travel_in_levitite_blend<W: LivingFluidWorld>(
    world: &mut W,
    gate: &mut MoveGate,
    input: Vec3,
    depth: f64,
    crouching: bool,
) -> Result<(), W::Error> {
    let old_y = world.y();
    let travel = LevititeBlendTravel::new(
        depth,
        world.effective_gravity()?,
        crouching,
        world.velocity().y,
    );
    move_relative(world, input, 0.02)?;
    world.move_self(gate, world.velocity())?;
    let result = travel.after_move(
        world.velocity(),
        world.fluid_jump_threshold()?,
        world.sprinting()?,
    );
    world.set_velocity(result)?;
    jump_out_of_fluid(world, old_y)
}

#[cfg(test)]
mod blend_tests {
    use super::*;
    #[test]
    fn levitite_blend_depth_selects_both_forms_excluding_other_liquids() {
        use crate::entity_fluid::FluidTracker;
        use crate::fluid::{FluidKind, ModFluidRules, ModFluidType, register_mod_fluid};
        let blend = register_mod_fluid(ModFluidType {
            id: "aeronautics:levitite_blend".into(),
            flowing_id: "aeronautics:flowing_levitite_blend".into(),
            bucket: Some("aeronautics:levitite_blend_bucket".into()),
            rules: ModFluidRules {
                tick_delay: 25,
                drop_off: 2,
                slope_find_distance: 3,
                converts_to_source: false,
            },
        })
        .unwrap();
        let contact = |fluid, height| FluidTracker {
            fluid,
            height,
            eyes_inside: false,
        };
        let contacts = [
            contact(FluidKind::Water, 1.9),
            contact(FluidKind::Lava, 1.8),
            contact(FluidKind::Mod(blend), 0.25),
            contact(FluidKind::ModFlowing(blend), 0.75),
        ];
        assert_eq!(levitite_blend_height(&contacts[..2]), 0.);
        assert_eq!(levitite_blend_height(&contacts[..3]), 0.25);
        assert_eq!(levitite_blend_height(&contacts), 0.75);
    }

    #[test]
    fn levitite_blend_depth_reduces_gravity_unless_crouching() {
        let v = Vec3::new(1., -0.5, -0.5);
        for (depth, crouching, gravity) in [
            (0.75, false, 0.02),
            (1.0, false, 0.0),
            (1.75, false, 0.0),
            (1.75, true, 0.08),
        ] {
            let travel = LevititeBlendTravel::new(depth, 0.08, crouching, v.y);
            assert_eq!(
                travel.after_move(v, 0.4, false),
                Vec3::new(0.5, -0.25 - gravity / 4., -0.25)
            );
        }
    }

    #[test]
    fn levitite_blend_shallow_drag_includes_jump_threshold_and_falling_adjustment() {
        let v = Vec3::new(-0.4, -0.125, 0.3);
        let travel = |sprinting| {
            LevititeBlendTravel::new(0.4, 0.08, false, v.y).after_move(v, 0.4, sprinting)
        };
        let y = v.y * f64::from(0.7_f32);
        let gravity = 0.08 * 0.6;
        assert_eq!(
            travel(false),
            Vec3::new(-0.2, y - gravity / 16. - gravity / 4., 0.15)
        );
        assert_eq!(travel(true).y, y - gravity / 4.);
        let bounced = |before| {
            LevititeBlendTravel::new(0.25, 0.16, true, before).after_move(
                Vec3::new(0., 0.014, 0.),
                0.4,
                false,
            )
        };
        assert_eq!(bounced(-0.2).y, -0.003 - 0.16 / 4.);
        assert_eq!(
            bounced(0.).y,
            0.014 * f64::from(0.7_f32) - 0.16 / 16. - 0.16 / 4.
        );
    }
}
