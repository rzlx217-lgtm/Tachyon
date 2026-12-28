//! Bone meal from players and dispensers and the soil's automatic growth boost.
use super::{BROWN_COLONY, RED_COLONY};
use horizon_client::particles::{ParticleOptions, ParticleType};
use horizon_core::{position::BlockPos, random::RandomSource};
use horizon_world::{
    level::{LevelAccess, Ticks},
    registry::BlockStateId,
};
use mod_farmers_delight::{
    BUD, HANGING, ROPE, VINE, grow_rice, rope_source, tomato_can_bonemeal, tomato_can_climb,
    tomato_stage,
};

const RICE: &str = "farmersdelight:rice";
const PANICLE: &str = "farmersdelight:rice_panicles";

impl crate::game::GameLevel<'_> {
    fn fd_plant(&self, pos: BlockPos) -> (&str, u8) {
        let Some(state) = self.registry.state(self.block_state(pos)) else {
            return ("", 0);
        };
        let age = state
            .properties
            .get("age")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        (&state.name, age)
    }

    // Resolve the loaded tag for both random growth and the two-block
    // bonemeal scan. An untagged block named rope is not a climbing target.
    fn fd_tomato_target(&self, p: BlockPos) -> (&str, u8) {
        let (name, age) = self.fd_plant(p);
        let climb = if self.delight.climb_tagged {
            self.items.block_in_tag("farmersdelight:ropes", name)
        } else {
            name == ROPE
        };
        if climb {
            (ROPE, 0)
        } else if name == HANGING {
            (HANGING, age)
        } else {
            ("", 0)
        }
    }

    pub(in crate::game) fn fd_handles_bonemeal(&self, state: BlockStateId) -> bool {
        matches!(
            self.native_state_block(state),
            Some(BUD | VINE | HANGING | RICE | PANICLE | BROWN_COLONY | RED_COLONY)
        )
    }

    pub(in crate::game) fn fd_bonemeal_target(
        &self,
        p: BlockPos,
        state: BlockStateId,
    ) -> Option<bool> {
        let block = self.native_state_block(state)?;
        let above = |dy| self.fd_plant(BlockPos::new(p.x, p.y + dy, p.z));
        Some(match block {
            BROWN_COLONY | RED_COLONY | PANICLE => above(0).1 < 3,
            RICE => above(1) != (PANICLE, 3),
            BUD => true,
            VINE | HANGING => tomato_can_bonemeal(
                block,
                above(0).1,
                [
                    self.fd_tomato_target(p.offset(0, 1, 0)),
                    self.fd_tomato_target(p.offset(0, 2, 0)),
                ],
            ),
            _ => return None,
        })
    }

    pub(in crate::game) fn fd_apply_bonemeal(
        &mut self,
        ticks: &mut Ticks,
        p: BlockPos,
        state: BlockStateId,
    ) {
        match self.native_state_block(state) {
            Some(BROWN_COLONY | RED_COLONY) => {
                let increment = 1 + self.world.random.next_int_bound(2).unwrap() as u8;
                self.fd_grow_colony(ticks, p, state, self.fd_plant(p).1, increment);
            }
            Some(RICE | PANICLE) => self.fd_feed_rice(ticks, p),
            Some(BUD | VINE | HANGING) => self.fd_feed_tomato(ticks, p),
            _ => {}
        }
    }

    fn fd_feed_rice(&mut self, ticks: &mut Ticks, pos: BlockPos) {
        let on_panicle = self.fd_plant(pos).0 == PANICLE;
        let base = BlockPos::new(pos.x, pos.y - i32::from(on_panicle), pos.z);
        let upper = BlockPos::new(base.x, base.y + 1, base.z);
        let (plant, age) = self.fd_plant(base);
        if plant != RICE {
            return;
        }
        let (name, top_age) = self.fd_plant(upper);
        let top = (name == PANICLE).then_some(top_age);
        let light = self.world.light(upper.x, upper.y, upper.z);
        let can_sprout = name == "minecraft:air" && (light >> 4).max(light & 15) >= 8;
        let Some((next, panicle)) = grow_rice(age, top, on_panicle, can_sprout, || {
            self.world.random.next_int_bound(4).unwrap() as u8
        }) else {
            return;
        };
        if next != age
            && let Some(id) =
                self.native_state_with_property(self.block_state(base), "age", &next.to_string())
        {
            self.native_set_block(ticks, [base.x, base.y, base.z], id, 3);
        }
        if let Some(value) = panicle.filter(|_| panicle != top)
            && let Some(default) = self.registry.default_state(PANICLE)
            && let Some(id) = self.native_state_with_property(default, "age", &value.to_string())
        {
            // The lower block's updateShape sets supporting when the top appears.
            self.native_set_block(ticks, [upper.x, upper.y, upper.z], id, 2);
        }
    }

    pub(super) fn fd_try_climb(&mut self, ticks: &mut Ticks, p: BlockPos, stem: &str) {
        let at = |dy| {
            self.native_state_block(self.world.block(p.x, p.y + dy, p.z))
                .unwrap_or("")
        };
        let target = self.fd_tomato_target(p.offset(0, 1, 0)).0;
        let source = rope_source(at(1)).unwrap_or("farmersdelight");
        if tomato_can_climb(target, stem, at(-1), at(-2))
            && let Some(base) = self.registry.default_state(HANGING)
            && let Some(top) = self
                .native_state_with_property(base, "rope_source", source)
                .or_else(|| (source == "farmersdelight").then_some(base))
        {
            self.native_set_block(ticks, [p.x, p.y + 1, p.z], top, 3);
        }
    }

    fn fd_feed_tomato(&mut self, ticks: &mut Ticks, mut p: BlockPos) {
        loop {
            let state = self.block_state(p);
            let Some(crop) = self.registry.state(state) else {
                return;
            };
            let name = crop.name.as_str();
            let age = self.fd_plant(p).1;
            let migrating = name == VINE
                && crop
                    .properties
                    .get("ropelogged")
                    .is_some_and(|v| v == "true");
            let next = if migrating {
                Some((HANGING, age))
            } else {
                let roll = self.world.random.next_int_bound(4).unwrap() as u8;
                tomato_stage(name, age, if name == BUD { 1 + roll } else { 1 + roll / 2 })
            };
            if let Some((new_name, new_age)) = next {
                let base = if new_name == name {
                    Some(state)
                } else {
                    self.registry.default_state(new_name)
                };
                if let Some(id) = base
                    .and_then(|b| self.native_state_with_property(b, "age", &new_age.to_string()))
                    && self.native_set_block(ticks, [p.x, p.y, p.z], id, 3)
                    && name != BUD
                    && !migrating
                    && self.world.random.next_float() < 0.3
                {
                    self.fd_try_climb(ticks, p, name);
                }
                return;
            }
            // Overflow goes to the rope or hanging plant above. Java checks the
            // upper state at the current position, so the scan includes it.
            let upper = BlockPos::new(p.x, p.y + 1, p.z);
            let above = self.fd_tomato_target(upper);
            if above.0 == ROPE {
                self.fd_try_climb(ticks, p, name);
                return;
            }
            if above.0 != HANGING
                || !tomato_can_bonemeal(
                    HANGING,
                    above.1,
                    [above, self.fd_tomato_target(p.offset(0, 2, 0))],
                )
            {
                return;
            }
            p = upper;
        }
    }

    pub(super) fn fd_boost_plants(&mut self, ticks: &mut Ticks, p: BlockPos) {
        // One draw for both sides together. A disabled boost consumes no RNG.
        let chance = self.delight.boost_chance;
        if chance == 0.0 || f64::from(self.world.random.next_float()) > chance {
            return;
        }
        for dy in [1, -1] {
            let pos = BlockPos::new(p.x, p.y + dy, p.z);
            let state = self.block_state(pos);
            let Some(name) = self.native_state_block(state) else {
                continue;
            };
            if self
                .items
                .block_in_tag("farmersdelight:planted_from_below", name)
                != (dy < 0)
                || self
                    .items
                    .block_in_tag("farmersdelight:unaffected_by_rich_soil", name)
            {
                continue;
            }
            let b = self.behaviours;
            let check = b.is_valid_bonemeal_target(self, pos, false);
            if check.is_valid() && self.crop_grow_pre(pos, state, true) {
                b.apply_checked_bonemeal(self, ticks, pos, check);
                // RichSoilBoostParticlesPayload has no item-use sound.
                self.native_send_particles(
                    &ParticleOptions::simple(ParticleType::HappyVillager),
                    None,
                    [
                        f64::from(pos.x) + 0.5,
                        f64::from(pos.y) + 0.5,
                        f64::from(pos.z) + 0.5,
                    ],
                    [0.25; 3],
                    0.02,
                    15,
                );
                self.crop_grow_post(pos, state);
                return;
            }
        }
    }
}
