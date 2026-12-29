//! Charging one plain belt stack at a New Age energiser. Energy already
//! transferred into a batch remains accounted for when a belt is interrupted.
use super::Recipes;
use crate::industry::{Mode, Product, Recipe};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Basic,
    Advanced,
    Reinforced,
}

impl Tier {
    pub fn from_block(block: &str) -> Option<Self> {
        Some(match block {
            "create_new_age:basic_energiser" => Self::Basic,
            "create_new_age:advanced_energiser" => Self::Advanced,
            "create_new_age:reinforced_energiser" => Self::Reinforced,
            _ => return None,
        })
    }

    pub fn capacity(self) -> u64 {
        match self {
            Self::Basic => 10_000,
            Self::Advanced => 100_000,
            Self::Reinforced => 1_000_000,
        }
    }

    // EnergiserBlock.getStrength truncates before EnergiserBehaviour.eSpeed
    // multiplies by whole tens of absolute RPM.
    fn transfer(self, rpm: f32, multiplier: f64) -> u64 {
        if !rpm.is_finite() || !multiplier.is_finite() || multiplier <= 0.0 {
            return 0;
        }
        let strength = match self {
            Self::Basic => 4.0,
            Self::Advanced => 16.0,
            Self::Reinforced => 64.0,
        };
        let rate = (strength * multiplier) as i32;
        (rate as u64).saturating_mul((f64::from(rpm.abs()) * 0.1) as u64)
    }
}

/// WireType.getConductivity by dropped item. The host supplies one shared
/// allowance per undirected connection per tick.
pub fn wire_conductivity(item: &str, multiplier: f64) -> Option<u64> {
    let base = match item {
        "create_new_age:copper_wire" => 1024.0,
        "create_new_age:overcharged_iron_wire" => 2048.0,
        "create_new_age:overcharged_golden_wire" => 4096.0,
        "create_new_age:overcharged_diamond_wire" => 8192.0,
        _ => return None,
    };
    if !multiplier.is_finite() || multiplier < 0.0 {
        return None;
    }
    Some((base * multiplier) as i64 as u64)
}

/// Host-resolved routes in traversal order. Each route lists indices into
/// the shared wire allowances. Omit the source connector itself.
pub struct EnergiserTarget<'a> {
    pub machine: &'a mut Energiser,
    pub paths: &'a [&'a [usize]],
}

/// One source for a network tick. Keep this borrow across retries to avoid
/// spending the extraction limit twice.
pub struct PullSource<'a> {
    stored: &'a mut u64,
    remaining: u64,
}

impl<'a> PullSource<'a> {
    /// ElectricalNetwork.tick probes extractable energy without a debit.
    pub fn new(stored: &'a mut u64, mode: &str, max_extract: u64) -> Self {
        let remaining = if mode == "pull" {
            max_extract.min(*stored)
        } else {
            0
        };
        Self { stored, remaining }
    }

    /// ElectricalNetwork.insert divides the offer into rounded-up shares,
    /// then offers surplus again while any consumer makes progress.
    pub fn transfer(&mut self, wires: &mut [u64], targets: &mut [EnergiserTarget<'_>]) -> u64 {
        if targets.is_empty() {
            return 0;
        }
        let offered = self.remaining;
        let share = offered.div_ceil(targets.len() as u64);
        while self.remaining > 0 {
            let before = self.remaining;
            for target in &mut *targets {
                let mut available = share.min(self.remaining);
                for &path in target.paths {
                    if available == 0 {
                        break;
                    }
                    let Some(limit) = path_limit(wires, path) else {
                        continue;
                    };
                    let accepted = target.machine.insert(available.min(limit));
                    if accepted == 0 {
                        break;
                    }
                    for &wire in path {
                        wires[wire] -= accepted;
                    }
                    *self.stored -= accepted;
                    self.remaining -= accepted;
                    available -= accepted;
                }
            }
            if before == self.remaining {
                break;
            }
        }
        offered - self.remaining
    }
}

// Validate before inserting. A repeated wire would spend its capacity twice.
fn path_limit(wires: &[u64], path: &[usize]) -> Option<u64> {
    let mut limit = u64::MAX;
    for (i, &wire) in path.iter().enumerate() {
        let remaining = *wires.get(wire)?;
        if remaining == 0 || path[..i].contains(&wire) {
            return None;
        }
        limit = limit.min(remaining);
    }
    (!path.is_empty()).then_some(limit)
}

#[derive(Debug, PartialEq, Eq)]
pub enum ChargeTick {
    Idle,
    Holding {
        charged: u64,
        needed: u64,
    },
    Converted,
    /// The previous batch no longer matches. Return this amount to the
    /// host's network if the internal buffer couldn't accept the full refund.
    Cancelled {
        overflow: u64,
    },
}

#[derive(Debug)]
struct Charging {
    recipe: Arc<Recipe>,
    stack: Product,
    charged: u64,
    timeout: u8,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    stored: u64,
    batch: Option<SavedCharge>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedCharge {
    stack: Product,
    result: String,
    per_item: u32,
    charged: u64,
    timeout: u8,
}

#[derive(Debug)]
pub struct Energiser {
    tier: Tier,
    stored: u64,
    batch: Option<Charging>,
}

impl Energiser {
    pub fn new(tier: Tier) -> Self {
        Self {
            tier,
            stored: 0,
            batch: None,
        }
    }

    /// Persist the paid charge separately from the external belt inventory.
    /// The server owns the live recipe, tier and energy capacity.
    pub fn save(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&Snapshot {
            stored: self.stored,
            batch: self.batch.as_ref().map(|batch| SavedCharge {
                stack: batch.stack.clone(),
                result: batch.recipe.products()[0].id.clone(),
                per_item: batch.recipe.energy(),
                charged: batch.charged,
                timeout: batch.timeout,
            }),
        })
    }

    /// Return surplus energy to the host if the saved recipe was removed or
    /// changed and the local buffer cannot take the entire credit back.
    pub fn load(
        bytes: &[u8],
        tier: Tier,
        recipes: &Recipes,
        item_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<(Self, u64), String> {
        let state: Snapshot = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if state.stored > tier.capacity() {
            return Err("invalid energiser buffer".into());
        }
        let mut machine = Self {
            tier,
            stored: state.stored,
            batch: None,
        };
        let Some(batch) = state.batch else {
            return Ok((machine, 0));
        };
        if !(1..=99).contains(&batch.stack.amount)
            || !(1..=10).contains(&batch.timeout)
            || batch.charged >= u64::from(batch.per_item) * u64::from(batch.stack.amount)
        {
            return Err("invalid energiser charge".into());
        }
        let recipe = recipes.selected_machine(Mode::Energising, &batch.stack.id, item_tag);
        let Some(recipe) =
            recipe.filter(|r| r.energy() == batch.per_item && r.products()[0].id == batch.result)
        else {
            let overflow = batch.charged - machine.insert(batch.charged);
            return Ok((machine, overflow));
        };
        machine.batch = Some(Charging {
            recipe: Arc::clone(recipe),
            stack: batch.stack,
            charged: batch.charged,
            timeout: batch.timeout,
        });
        Ok((machine, 0))
    }

    /// Returns accepted energy. The caller keeps any surplus.
    pub fn insert(&mut self, offered: u64) -> u64 {
        let accepted = offered.min(self.tier.capacity() - self.stored);
        self.stored += accepted;
        accepted
    }

    pub fn stored(&self) -> u64 {
        self.stored
    }

    fn cancel(&mut self) -> ChargeTick {
        let Some(old) = self.batch.take() else {
            return ChargeTick::Idle;
        };
        ChargeTick::Cancelled {
            overflow: old.charged - self.insert(old.charged),
        }
    }

    /// A host replacing a held stack supplies that stack until conversion,
    /// then releases it. An absent stack or stopped shaft counts down the
    /// original ten-tick grace period before a refund.
    pub fn tick(
        &mut self,
        recipes: &Recipes,
        rpm: f32,
        speed_multiplier: f64,
        stack: Option<&mut Product>,
        item_tag: impl Fn(&str, &str) -> bool,
        stack_limit: impl Fn(&str) -> u32,
    ) -> ChargeTick {
        let Some(item) =
            stack.filter(|s| (1..=99).contains(&s.amount) && rpm.is_finite() && rpm != 0.0)
        else {
            if let Some(active) = &mut self.batch {
                active.timeout -= 1;
                if active.timeout == 0 {
                    return self.cancel();
                }
            }
            return ChargeTick::Idle;
        };
        let Some(recipe) = recipes.selected_machine(Mode::Energising, &item.id, item_tag) else {
            return self.cancel();
        };
        let output = &recipe.products()[0];
        if item.amount > stack_limit(&output.id)
            || self
                .batch
                .as_ref()
                .is_some_and(|active| !Arc::ptr_eq(recipe, &active.recipe) || *item != active.stack)
        {
            return self.cancel();
        }
        let batch = self.batch.get_or_insert_with(|| Charging {
            recipe: Arc::clone(recipe),
            stack: item.clone(),
            charged: 0,
            timeout: 10,
        });
        batch.timeout = 10;
        let needed = u64::from(recipe.energy()) * u64::from(item.amount);
        let transfer = self
            .tier
            .transfer(rpm, speed_multiplier)
            .min(self.stored)
            .min(needed - batch.charged);
        self.stored -= transfer;
        batch.charged += transfer;
        if batch.charged < needed {
            return ChargeTick::Holding {
                charged: batch.charged,
                needed,
            };
        }
        item.id.clone_from(&output.id);
        self.batch = None;
        ChargeTick::Converted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipes() -> Recipes {
        let mut recipes = Recipes::default();
        let path = "data/create_new_age/recipe/energising/glass_bottle.json";
        let data = br#"{"type":"create_new_age:energising","energy_needed":50,
            "ingredients":[{"item":"minecraft:glass_bottle"}],
            "results":[{"id":"minecraft:experience_bottle"}]}"#;
        assert!(recipes.load(path, data, |_| true).unwrap());
        recipes
    }

    fn bottles() -> Product {
        Product {
            id: "minecraft:glass_bottle".into(),
            amount: 2,
        }
    }

    #[test]
    fn shared_wires_limit_consumers_and_alternate_routes_take_the_surplus() {
        let mut first = Energiser::new(Tier::Basic);
        let mut second = Energiser::new(Tier::Basic);
        let mut stored = 4000;
        let mut wires = [
            wire_conductivity("create_new_age:copper_wire", 1.0).unwrap(),
            wire_conductivity("create_new_age:overcharged_iron_wire", 1.0).unwrap(),
            wire_conductivity("create_new_age:overcharged_golden_wire", 0.125).unwrap(),
        ];
        let mut targets = [
            EnergiserTarget {
                machine: &mut first,
                paths: &[&[0, 1]],
            },
            EnergiserTarget {
                machine: &mut second,
                paths: &[&[0], &[2]],
            },
        ];
        let mut source = PullSource::new(&mut stored, "pull", 1501);
        assert_eq!(source.transfer(&mut wires, &mut targets), 1501);
        assert_eq!(source.transfer(&mut wires, &mut targets), 0);
        assert_eq!((first.stored(), second.stored()), (751, 750));
        assert_eq!(wires, [0, 1297, 35]);
        assert_eq!(stored, 2499);
    }

    #[test]
    fn full_consumers_release_their_share_and_broken_routes_spend_nothing() {
        let mut first = Energiser::new(Tier::Basic);
        first.insert(9990);
        let mut second = Energiser::new(Tier::Basic);
        let mut stored = 200;
        let mut wires = [150, 120];
        let mut targets = [
            EnergiserTarget {
                machine: &mut first,
                paths: &[&[0]],
            },
            EnergiserTarget {
                machine: &mut second,
                paths: &[&[], &[0, 0], &[0, 2], &[1]],
            },
        ];
        let mut source = PullSource::new(&mut stored, "pull", u64::MAX);
        assert_eq!(source.transfer(&mut wires, &mut targets), 130);
        assert_eq!(source.transfer(&mut wires, &mut targets), 0);
        assert_eq!((first.stored(), second.stored()), (10_000, 120));
        assert_eq!(wires, [140, 0]);
        assert_eq!(stored, 70);
    }

    #[test]
    fn only_pull_debits_the_source_and_the_belt_spends_the_buffer_once() {
        let mut machine = Energiser::new(Tier::Basic);
        let mut stored = 100;
        let mut wires = [1024];
        let mut targets = [EnergiserTarget {
            machine: &mut machine,
            paths: &[&[0]],
        }];
        for (mode, accepted) in [("inert", 0), ("pull", 100)] {
            let mut source = PullSource::new(&mut stored, mode, 1024);
            assert_eq!(source.transfer(&mut wires, &mut targets), accepted);
        }
        let mut held = bottles();
        assert_eq!(
            machine.tick(
                &recipes(),
                250.0,
                1.0,
                Some(&mut held),
                |_, _| false,
                |_| 64
            ),
            ChargeTick::Converted
        );
        assert_eq!(held.id, "minecraft:experience_bottle");
        assert_eq!((stored, wires, machine.stored()), (0, [924], 0));
    }

    #[test]
    fn transfer_is_per_tier_and_conversion_charges_for_the_entire_belt_stack() {
        let recipes = recipes();
        for (block, charge) in [("basic", 4), ("advanced", 16), ("reinforced", 64)] {
            let tier = Tier::from_block(&format!("create_new_age:{block}_energiser")).unwrap();
            let mut machine = Energiser::new(tier);
            let mut held = bottles();
            assert_eq!(machine.insert(101), 101);
            for (rpm, amount) in [(9.0, 0), (-19.0, charge)] {
                assert_eq!(
                    machine.tick(&recipes, rpm, 1.0, Some(&mut held), |_, _| false, |_| 64),
                    ChargeTick::Holding {
                        charged: amount,
                        needed: 100
                    }
                );
                assert_eq!(held, bottles());
            }
            assert_eq!(
                machine.tick(&recipes, 256.0, 1.0, Some(&mut held), |_, _| false, |_| 64),
                ChargeTick::Converted
            );
            assert_eq!(
                held,
                Product {
                    id: "minecraft:experience_bottle".into(),
                    amount: 2
                }
            );
            assert_eq!(machine.stored(), 1);
        }
    }

    #[test]
    fn interruption_refunds_once_and_a_full_buffer_returns_the_excess() {
        let recipes = recipes();
        let mut machine = Energiser::new(Tier::Basic);
        assert_eq!(machine.insert(10_010), 10_000);
        let mut held = bottles();
        let mut tick = |machine: &mut Energiser, active: bool, limit| {
            machine.tick(
                &recipes,
                64.0,
                1.0,
                active.then_some(&mut held),
                |_, _| false,
                |_| limit,
            )
        };
        assert_eq!(tick(&mut machine, true, 1), ChargeTick::Idle);
        assert_eq!(
            tick(&mut machine, true, 64),
            ChargeTick::Holding {
                charged: 24,
                needed: 100
            }
        );
        assert_eq!(machine.insert(6), 6);
        for _ in 0..9 {
            assert_eq!(tick(&mut machine, false, 64), ChargeTick::Idle);
        }
        assert_eq!(
            tick(&mut machine, false, 64),
            ChargeTick::Cancelled { overflow: 6 }
        );
        assert_eq!(machine.stored(), 10_000);
        assert_eq!(tick(&mut machine, false, 64), ChargeTick::Idle);
        assert_eq!(held, bottles());
    }

    #[test]
    fn saved_energy_rebinds_only_to_an_equivalent_recipe() {
        let mut machine = Energiser::new(Tier::Basic);
        let mut held = bottles();
        machine.insert(100);
        machine.tick(
            &recipes(),
            128.0,
            1.0,
            Some(&mut held),
            |_, _| false,
            |_| 64,
        );
        let bytes = machine.save().unwrap();
        let (refunded, overflow) =
            Energiser::load(&bytes, Tier::Basic, &Recipes::default(), |_, _| false).unwrap();
        assert_eq!((refunded.stored(), overflow), (100, 0));
        let winners = recipes();
        let (mut resumed, overflow) =
            Energiser::load(&bytes, Tier::Basic, &winners, |_, _| false).unwrap();
        assert_eq!((resumed.stored(), overflow), (52, 0));
        assert_eq!(
            resumed.tick(&winners, 130.0, 1.0, Some(&mut held), |_, _| false, |_| 64),
            ChargeTick::Converted
        );
        assert_eq!(resumed.stored(), 0);
        assert_eq!(held.id, "minecraft:experience_bottle");
    }
}
