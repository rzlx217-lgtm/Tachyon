//! Enchantment Industry 2.4.2 Experience Lantern. The server selects entities
//! intersecting the block box inflated by 0.5 and routes pipes at its back.
use crate::industry::{Output, Product};

pub(super) const XP: &str = "create_enchantment_industry:experience";

/// The host supplies spendable XP points, not levels or the lifetime counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerXp {
    pub alive: bool,
    pub spectator: bool,
    pub points: u32,
}

#[derive(Debug)]
pub struct ExperienceLantern {
    stored: u32,
    capacity: u32,
    rate: u32,
}

impl Default for ExperienceLantern {
    fn default() -> Self {
        Self {
            stored: 0,
            capacity: 1_000,
            rate: 50,
        }
    }
}

impl ExperienceLantern {
    /// Only the amount is persistent. Restore it against the server's active
    /// CEIFluidsConfig. Reject a capacity decrease rather than discarding XP.
    pub fn restore(stored: u32, capacity: u32, rate: u32) -> Option<Self> {
        (stored <= capacity
            && (100..=i32::MAX as u32).contains(&capacity)
            && (1..=i32::MAX as u32).contains(&rate))
        .then_some(Self {
            stored,
            capacity,
            rate,
        })
    }

    pub fn stored(&self) -> u32 {
        self.stored
    }

    /// Match onFluidStackChanged's single-precision division before truncation.
    pub fn light(&self) -> u8 {
        (self.stored as f32 / self.capacity as f32 * 15.0) as u8
    }

    fn take(&mut self, points: &mut u32, limit: u32) -> u32 {
        let moved = (*points).min(limit).min(self.capacity - self.stored);
        *points -= moved;
        self.stored += moved;
        moved
    }

    /// Call once per server tick with players and orb values in query order.
    /// Commit the updated balances and discard zero-value orbs with the tank.
    /// The player cap does not apply to orbs. One XP point equals one mB.
    pub fn tick(&mut self, game_time: u64, players: &mut [PlayerXp], orbs: &mut [u32]) -> u32 {
        if !game_time.is_multiple_of(10) || self.stored == self.capacity {
            return 0;
        }
        let before = self.stored;
        for player in players {
            if player.alive && !player.spectator {
                self.take(&mut player.points, self.rate);
                if self.stored == self.capacity {
                    return self.stored - before;
                }
            }
        }
        for orb in orbs {
            self.take(orb, u32::MAX);
            if self.stored == self.capacity {
                break;
            }
        }
        self.stored - before
    }

    /// Move liquid XP directly from a host tank, including a grindstone's
    /// output. A non-XP fluid cannot enter even an empty lantern.
    pub fn fill_from(&mut self, source: &mut Output, limit: u32) -> u32 {
        let Some(fluid) = source.contents.as_mut() else {
            return 0;
        };
        if fluid.id != XP || fluid.amount > source.capacity {
            return 0;
        }
        let moved = self.take(&mut fluid.amount, limit);
        if moved > 0 && fluid.amount == 0 {
            source.contents = None;
        }
        moved
    }

    /// Debit only the amount accepted by a compatible destination.
    pub fn drain_into(&mut self, target: &mut Output, limit: u32) -> u32 {
        let amount = match &target.contents {
            Some(fluid) if fluid.id == XP => fluid.amount,
            Some(_) => return 0,
            None => 0,
        };
        let moved = self
            .stored
            .min(limit)
            .min(target.capacity.saturating_sub(amount));
        if moved > 0 {
            target
                .contents
                .get_or_insert_with(|| Product {
                    id: XP.into(),
                    amount: 0,
                })
                .amount += moved;
            self.stored -= moved;
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machines::{
        Recipes,
        grindstone::{GrindTick, Grindstone, GrindstoneDrive},
    };

    #[test]
    fn ten_tick_drain_caps_each_eligible_player_then_takes_partial_orbs() {
        let mut lamp = ExperienceLantern::restore(828, 1_000, 50).unwrap();
        let player = PlayerXp {
            alive: true,
            spectator: false,
            points: 80,
        };
        let mut players = [
            PlayerXp {
                alive: false,
                ..player
            },
            player,
            PlayerXp {
                spectator: true,
                ..player
            },
            PlayerXp {
                points: 7,
                ..player
            },
            player,
        ];
        let mut orbs = [60, 9, 1];
        assert_eq!(lamp.tick(19, &mut players, &mut orbs), 0);
        assert_eq!(lamp.tick(20, &mut players, &mut orbs), 172);
        assert_eq!(players.map(|p| p.points), [80, 30, 80, 0, 30]);
        assert_eq!(orbs, [0, 4, 1]);
        assert_eq!(lamp.light(), 15);
        assert_eq!(lamp.tick(30, &mut players, &mut orbs), 0);
        assert_eq!(lamp.stored(), 1_000);
    }

    #[test]
    fn near_full_lantern_charges_only_the_first_player_with_room() {
        let mut lamp = ExperienceLantern::restore(97, 100, 6).unwrap();
        let mut players = [PlayerXp {
            alive: true,
            spectator: false,
            points: 7,
        }; 2];
        let mut orbs = [20];
        assert_eq!(lamp.tick(0, &mut players, &mut orbs), 3);
        assert_eq!(players.map(|p| p.points), [4, 7]);
        assert_eq!(orbs, [20]);
    }

    #[test]
    fn grindstone_to_lantern_to_tank_preserves_xp_across_reload() {
        let mut recipes = Recipes::default();
        recipes.load("data/create_enchantment_industry/recipe/grinding/experience_block.json",
            br#"{"type":"create_enchantment_industry:grinding","ingredients":[{"item":"create:experience_block"}],
                 "results":[{"id":"create_enchantment_industry:experience","amount":27}]}"#, |_| true).unwrap();
        let mut block = Product {
            id: "create:experience_block".into(),
            amount: 1,
        };
        let mut tank = Output {
            contents: None,
            capacity: 1000,
        };
        let drive = GrindstoneDrive {
            drain_rpm: -24.0,
            wheel_rpm: 24.0,
            aligned: true,
        };
        assert_eq!(
            Grindstone::default().tick(&recipes, drive, &mut block, &mut tank, |_, _| false),
            GrindTick::Converted
        );
        let mut lamp = ExperienceLantern::restore(985, 1_000, 50).unwrap();
        assert_eq!(lamp.fill_from(&mut tank, 27), 15);
        assert_eq!(tank.contents.as_ref().unwrap().amount, 12);
        assert!(ExperienceLantern::restore(lamp.stored(), 999, 50).is_none());
        let mut lamp = ExperienceLantern::restore(lamp.stored(), 1_000, 50).unwrap();
        let mut target = Output {
            contents: Some(Product {
                id: "minecraft:water".into(),
                amount: 3,
            }),
            capacity: 500,
        };
        assert_eq!(lamp.drain_into(&mut target, 1000), 0);
        target.contents = None;
        assert_eq!(lamp.drain_into(&mut target, 900), 500);
        assert_eq!(
            target.contents.unwrap(),
            Product {
                id: XP.into(),
                amount: 500
            }
        );
        assert_eq!(lamp.light(), 7);
        assert_eq!(lamp.fill_from(&mut tank, 5), 5);
        assert_eq!(lamp.fill_from(&mut tank, 20), 7);
        assert!(tank.contents.is_none());
        assert_eq!(lamp.stored(), 512);
    }
}
