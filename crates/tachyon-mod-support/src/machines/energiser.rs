//! A New Age energiser pays for a recipe or charges a belt item directly.
//! Only recipe payments may be refunded when a belt is interrupted.
use super::Recipes;
use crate::industry::{Mode, Product, Recipe};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

mod capacitor;
mod connector;
pub use capacitor::Capacitor;
pub use connector::{ConnectorData, ConnectorState, EnergyFace};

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
        self.distribute(targets, |target, offered| {
            let mut left = offered;
            for &path in target.paths {
                if left == 0 {
                    break;
                }
                let Some(limit) = path_limit(wires, path) else {
                    continue;
                };
                let accepted = deliver(target.machine, left.min(limit), wires, path);
                if accepted == 0 {
                    break;
                }
                left -= accepted;
            }
            offered - left
        })
    }

    /// Include all consumers in server order. As in ElectricalNetwork.insert,
    /// a source also registered as a consumer counts in the initial share but
    /// never receives its own offer.
    pub fn transfer_network(
        &mut self,
        graph: &mut ConnectorGraph,
        source: usize,
        targets: &mut [(usize, &mut Energiser)],
        max_depth: usize,
    ) -> u64 {
        self.distribute(targets, |(destination, machine), offered| {
            let mut left = offered;
            while left > 0 && machine.stored < machine.tier.capacity() {
                let Some((path, limit)) = graph.route(source, *destination, max_depth) else {
                    break;
                };
                left -= deliver(machine, left.min(limit), &mut graph.remaining, &path);
            }
            offered - left
        })
    }

    fn distribute<T>(
        &mut self,
        targets: &mut [T],
        mut send: impl FnMut(&mut T, u64) -> u64,
    ) -> u64 {
        if targets.is_empty() {
            return 0;
        }
        let offered = self.remaining;
        let share = offered.div_ceil(targets.len() as u64);
        while self.remaining > 0 {
            let before = self.remaining;
            for target in &mut *targets {
                if self.remaining == 0 {
                    break;
                }
                let accepted = send(target, share.min(self.remaining));
                *self.stored -= accepted;
                self.remaining -= accepted;
            }
            if before == self.remaining {
                break;
            }
        }
        offered - self.remaining
    }
}

fn deliver(machine: &mut Energiser, offered: u64, wires: &mut [u64], path: &[usize]) -> u64 {
    let accepted = machine.insert(offered);
    for &wire in path {
        wires[wire] -= accepted;
    }
    accepted
}

/// Both ends point to the same wire allowance. Reuse the graph across all
/// pulls in one network tick.
#[derive(Default, Debug)]
pub struct ConnectorGraph {
    positions: BTreeMap<[i32; 3], usize>,
    neighbours: BTreeMap<usize, Vec<(usize, usize)>>,
    networks: BTreeMap<usize, usize>,
    capacity: Vec<u64>,
    remaining: Vec<u64>,
}

impl ConnectorGraph {
    /// Register each pair once in host traversal order using `wire_conductivity`.
    pub fn connect(&mut self, a: usize, b: usize, conductivity: u64) -> bool {
        if a == b
            || self
                .neighbours
                .get(&a)
                .is_some_and(|links| links.iter().any(|&(to, _)| to == b))
        {
            return false;
        }
        self.networks.clear();
        let wire = self.capacity.len();
        self.capacity.push(conductivity);
        self.remaining.push(conductivity);
        self.neighbours.entry(a).or_default().push((b, wire));
        self.neighbours.entry(b).or_default().push((a, wire));
        true
    }

    // ElectricalNetwork.addNode follows the loaded wires. A dimension may
    // contain independent networks, each with its own consumer count. Keep
    // saturated wires in their network until the topology itself changes.
    fn index_networks(&mut self) {
        if !self.networks.is_empty() {
            return;
        }
        let mut pending = Vec::new();
        for &root in self.neighbours.keys() {
            if self.networks.contains_key(&root) {
                continue;
            }
            self.networks.insert(root, root);
            pending.push(root);
            while let Some(node) = pending.pop() {
                for &(other, _) in &self.neighbours[&node] {
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        self.networks.entry(other)
                    {
                        entry.insert(root);
                        pending.push(other);
                    }
                }
            }
        }
    }

    /// NetworkPathManager.tick replenishes all wires after the last pull.
    pub fn finish_tick(&mut self) {
        self.remaining.copy_from_slice(&self.capacity);
    }

    // NetworkPathManager.findConductiblePath uses breadth-first traversal.
    // Skip exhausted wires before marking a neighbour visited so a longer
    // working route can reach it when the shortest path saturates.
    fn route(&self, source: usize, target: usize, max_depth: usize) -> Option<(Vec<usize>, u64)> {
        if source == target || !self.neighbours.contains_key(&target) {
            return None;
        }
        let mut parent = BTreeMap::new();
        let mut queue = VecDeque::from([(source, 0)]);
        while let Some((node, depth)) = queue.pop_front() {
            if depth >= max_depth {
                break;
            }
            for &(next, wire) in self.neighbours.get(&node)? {
                if next == source || self.remaining[wire] == 0 || parent.contains_key(&next) {
                    continue;
                }
                parent.insert(next, (node, wire));
                if next == target {
                    let mut path = Vec::with_capacity(depth + 1);
                    let mut limit = u64::MAX;
                    let mut cursor = target;
                    while cursor != source {
                        let (previous, edge) = parent[&cursor];
                        path.push(edge);
                        limit = limit.min(self.remaining[edge]);
                        cursor = previous;
                    }
                    return Some((path, limit));
                }
                queue.push_back((next, depth + 1));
            }
        }
        None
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
    /// Release the charged item unchanged and request completion particles.
    CapacitorFull,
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

/// Serde view of the block entity. Preserve unrelated kinetic and visual data.
#[derive(Serialize, Deserialize)]
pub struct EnergiserData {
    #[serde(default, rename = "Energy")]
    stored: u64,
    #[serde(default)]
    charged: u64,
    #[serde(default)]
    needed: u64,
    #[serde(
        default,
        rename = "tachyon:energising",
        skip_serializing_if = "Option::is_none"
    )]
    binding: Option<Binding>,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

// New Age persists the payment but not the identity of the belt stack.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    stack: Product,
    result: String,
    timeout: u8,
}

impl EnergiserData {
    fn check_recipe_mode(&self) -> Result<(), String> {
        if self.capacitor_timeout()?.is_some() {
            return Err("capacitor item requires a block tick".into());
        }
        Ok(())
    }

    /// Consume unbound imported credit once. Commit the updated data and
    /// any overflow returned to the host together.
    pub fn restore(
        &mut self,
        block: &str,
        recipes: &Recipes,
        item_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<(Energiser, u64), String> {
        self.check_recipe_mode()?;
        let (machine, overflow) = self.read_recipe(block, recipes, item_tag)?;
        self.write_machine(&machine);
        Ok((machine, overflow))
    }

    fn read_recipe(
        &self,
        block: &str,
        recipes: &Recipes,
        item_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<(Energiser, u64), String> {
        let tier = Tier::from_block(block).ok_or("unknown energiser block")?;
        if self.needed > 99 * u64::from(u32::MAX) || self.charged > self.needed {
            return Err("invalid energiser block charge".into());
        }
        let batch = if let Some(binding) = &self.binding {
            let amount = u64::from(binding.stack.amount);
            if !(1..=99).contains(&amount) || !self.needed.is_multiple_of(amount) {
                return Err("invalid energiser block batch".into());
            }
            Some(SavedCharge {
                stack: binding.stack.clone(),
                result: binding.result.clone(),
                per_item: u32::try_from(self.needed / amount)
                    .map_err(|_| "invalid energiser block cost")?,
                charged: self.charged,
                timeout: binding.timeout,
            })
        } else {
            None
        };
        let (mut machine, mut overflow) = Energiser::restore_snapshot(
            Snapshot {
                stored: self.stored,
                batch,
            },
            tier,
            recipes,
            item_tag,
        )?;
        if self.binding.is_none() {
            overflow = self.charged - machine.insert(self.charged);
        }
        Ok((machine, overflow))
    }

    pub fn update(&mut self, machine: &Energiser) -> Result<(), String> {
        self.check_recipe_mode()?;
        self.write_machine(machine);
        Ok(())
    }

    fn write_machine(&mut self, machine: &Energiser) {
        self.stored = machine.stored;
        self.charged = 0;
        self.needed = 0;
        self.binding = machine.batch.as_ref().map(|batch| {
            self.charged = batch.charged;
            self.needed = u64::from(batch.recipe.energy()) * u64::from(batch.stack.amount);
            Binding {
                stack: batch.stack.clone(),
                result: batch.recipe.products()[0].id.clone(),
                timeout: batch.timeout,
            }
        });
    }
}

/// Include idle machines so they can refill and count down interrupted batches.
/// Supply an `EnergyFace` to `bind_energisers`, or a graph index directly.
pub struct EnergiserBlock<'a, C = usize> {
    pub connector: C,
    pub block: &'a str,
    pub data: &'a mut EnergiserData,
    pub rpm: f32,
    pub belt: Option<&'a mut Product>,
    /// Live energy storage of that exact stack, when the host exposes one.
    pub capacitor: Option<Capacitor<'a>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct BlockTick<C = usize> {
    pub connector: C,
    /// Surplus from an invalidated recipe or imported credit. Belt
    /// cancellation reports its own surplus in `charge`.
    pub restored_overflow: u64,
    pub charge: ChargeTick,
}

impl ConnectorGraph {
    /// CreateNewAgeNeoForge runs its network at LevelTickEvent.Pre, before
    /// block entities. Check all records before changing energy or stacks.
    /// Results follow the supplied block order. A block bound to `None`
    /// still consumes local energy and times out interrupted belt charges.
    pub fn tick_energisers<C: Copy + Into<Option<usize>>>(
        &mut self,
        recipes: &Recipes,
        sources: &mut [(usize, PullSource<'_>)],
        blocks: &mut [EnergiserBlock<'_, C>],
        max_depth: usize,
        speed_multiplier: f64,
        item_tag: impl Fn(&str, &str) -> bool,
        stack_limit: impl Fn(&str) -> u32,
    ) -> Result<Vec<BlockTick<C>>, String> {
        let mut machines = Vec::with_capacity(blocks.len());
        let mut seen = std::collections::BTreeSet::new();
        for block in &*blocks {
            if let Some(index) = block.connector.into()
                && !seen.insert(index)
            {
                return Err("duplicate energiser connector".into());
            }
            machines.push(block.read_for_tick(recipes, &item_tag)?);
        }
        self.index_networks();
        let mut networks = BTreeMap::new();
        for (block, (machine, _, _)) in blocks.iter().zip(&mut machines) {
            if let Some(index) = block.connector.into()
                && let Some(&network) = self.networks.get(&index)
            {
                networks
                    .entry(network)
                    .or_insert_with(Vec::new)
                    .push((index, machine));
            }
        }
        for (connector, source) in sources {
            if let Some(network) = self.networks.get(connector)
                && let Some(targets) = networks.get_mut(network)
            {
                source.transfer_network(self, *connector, targets, max_depth);
            }
        }
        self.finish_tick();
        let mut results = Vec::with_capacity(blocks.len());
        for (block, (mut machine, restored_overflow, timeout)) in blocks.iter_mut().zip(machines) {
            let charge = block
                .tick_capacitor(&mut machine, timeout, speed_multiplier)
                .unwrap_or_else(|| {
                    let charge = machine.tick(
                        recipes,
                        block.rpm,
                        speed_multiplier,
                        block.belt.as_deref_mut(),
                        &item_tag,
                        &stack_limit,
                    );
                    block.data.write_machine(&machine);
                    charge
                });
            results.push(BlockTick {
                connector: block.connector,
                restored_overflow,
                charge,
            });
        }
        Ok(results)
    }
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
        Self::restore_snapshot(state, tier, recipes, item_tag)
    }

    fn restore_snapshot(
        state: Snapshot,
        tier: Tier,
        recipes: &Recipes,
        item_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<(Self, u64), String> {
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
    fn a_saturated_shortcut_reroutes_within_depth_and_shares_capacity_in_reverse() {
        let mut graph = ConnectorGraph::default();
        for (a, b, capacity) in [
            (0, 1, 60),
            (1, 2, 70),
            (0, 2, 20),
            (0, 3, 90),
            (3, 4, 90),
            (4, 2, 90),
        ] {
            assert!(graph.connect(a, b, capacity));
        }
        assert!(!graph.connect(2, 0, 20));
        let mut first = Energiser::new(Tier::Basic);
        let mut second = Energiser::new(Tier::Basic);
        let mut forward = 50;
        let mut reverse = 100;
        let mut source = PullSource::new(&mut forward, "pull", 50);
        assert_eq!(
            source.transfer_network(&mut graph, 0, &mut [(0, &mut first), (2, &mut second)], 2),
            50
        );
        // The direct link used its 20 first, then the two-hop route took 30.
        let mut back = PullSource::new(&mut reverse, "pull", 100);
        assert_eq!(
            back.transfer_network(&mut graph, 2, &mut [(0, &mut first)], 1),
            0
        );
        assert_eq!(
            back.transfer_network(&mut graph, 2, &mut [(0, &mut first)], 2),
            30
        );
        assert_eq!(
            back.transfer_network(&mut graph, 2, &mut [(0, &mut first)], 3),
            70
        );
        assert_eq!(
            (forward, reverse, first.stored(), second.stored()),
            (0, 0, 100, 50)
        );
        graph.finish_tick();
        let mut next = 50;
        let mut source = PullSource::new(&mut next, "pull", 50);
        assert_eq!(
            source.transfer_network(&mut graph, 0, &mut [(2, &mut second)], 1),
            20
        );
        assert_eq!((next, second.stored()), (30, 70));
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
    fn a_network_tick_validates_all_blocks_then_routes_both_sources_before_charging() {
        let mut graph = ConnectorGraph::default();
        graph.connect(0, 1, 60);
        graph.connect(2, 0, 80);
        let recipes = recipes();
        let mut data: EnergiserData = serde_json::from_str("{}").unwrap();
        let mut invalid: EnergiserData = serde_json::from_str(r#"{"Energy":10001}"#).unwrap();
        let mut held = bottles();
        let mut first = 30;
        let mut second = 100;
        let block = "create_new_age:basic_energiser";
        let mut blocks: [EnergiserBlock<'_>; 2] = [
            EnergiserBlock {
                connector: 1,
                block,
                data: &mut data,
                rpm: 250.0,
                belt: Some(&mut held),
                capacitor: None,
            },
            EnergiserBlock {
                connector: 3,
                block,
                data: &mut invalid,
                rpm: 0.0,
                belt: None,
                capacitor: None,
            },
        ];
        for tick in 0..2 {
            let mut sources = [
                (0, PullSource::new(&mut first, "pull", 100)),
                (2, PullSource::new(&mut second, "pull", 100)),
            ];
            if tick == 0 {
                assert!(
                    graph
                        .tick_energisers(
                            &recipes,
                            &mut sources,
                            &mut blocks,
                            24,
                            1.0,
                            |_, _| false,
                            |_| 64
                        )
                        .is_err()
                );
            }
            let outcome = graph
                .tick_energisers(
                    &recipes,
                    &mut sources,
                    &mut blocks[..1],
                    24,
                    1.0,
                    |_, _| false,
                    |_| 64,
                )
                .unwrap();
            if tick == 0 {
                assert_eq!(
                    outcome[0].charge,
                    ChargeTick::Holding {
                        charged: 60,
                        needed: 100
                    }
                );
                assert_eq!((first, second), (0, 70));
            } else {
                assert_eq!(outcome[0].charge, ChargeTick::Converted);
            }
        }
        assert_eq!(held.id, "minecraft:experience_bottle");
        assert_eq!((first, second, data.stored, data.charged), (0, 10, 20, 0));
    }

    #[test]
    fn block_energy_resumes_one_belt_charge_and_keeps_unrelated_fields() {
        let block = "create_new_age:basic_energiser";
        let recipes = recipes();
        let mut data: EnergiserData =
            serde_json::from_str(r#"{"Energy":110,"Speed":-125,"capacitorMode":0}"#).unwrap();
        let (mut machine, _) = data.restore(block, &recipes, |_, _| false).unwrap();
        let mut held = bottles();
        let mut step = |machine: &mut Energiser| {
            machine.tick(&recipes, 130.0, 1.0, Some(&mut held), |_, _| false, |_| 64)
        };
        assert_eq!(
            step(&mut machine),
            ChargeTick::Holding {
                charged: 52,
                needed: 100
            }
        );
        data.update(&machine).unwrap();
        let saved = serde_json::to_value(data).unwrap();
        assert_eq!(saved["Energy"], 58);
        assert_eq!(saved["charged"], 52);
        assert_eq!(saved["needed"], 100);
        let mut data: EnergiserData = serde_json::from_value(saved).unwrap();
        let (mut resumed, overflow) = data.restore(block, &recipes, |_, _| false).unwrap();
        assert_eq!(overflow, 0);
        assert_eq!(step(&mut resumed), ChargeTick::Converted);
        data.update(&resumed).unwrap();
        let saved = serde_json::to_value(data).unwrap();
        assert_eq!(saved["Energy"], 10);
        assert_eq!(saved["Speed"], -125);
        assert_eq!(saved["charged"], 0);
        assert!(saved.get("tachyon:energising").is_none());
    }

    #[test]
    fn imported_credit_refunds_once_but_a_capacitor_never_credits_the_machine() {
        let block = "create_new_age:basic_energiser";
        let recipes = recipes();
        let mut data: EnergiserData =
            serde_json::from_str(r#"{"Energy":9990,"charged":50,"needed":100}"#).unwrap();
        let (machine, overflow) = data.restore(block, &recipes, |_, _| false).unwrap();
        assert_eq!((machine.stored(), overflow), (10_000, 40));
        assert_eq!(data.restore(block, &recipes, |_, _| false).unwrap().1, 0);
        for key in ["capacitorMode", "capacitorModer"] {
            let original = serde_json::json!({"Energy":1,"charged":99,"needed":100,(key):true});
            let mut data: EnergiserData = serde_json::from_value(original.clone()).unwrap();
            assert!(data.restore(block, &recipes, |_, _| false).is_err());
            assert_eq!(serde_json::to_value(data).unwrap(), original);
        }
    }

    #[test]
    fn capacitor_uses_the_live_item_after_reload_and_only_debits_accepted_energy() {
        let recipes = recipes();
        let mut graph = ConnectorGraph::default();
        graph.connect(0, 1, 30);
        let mut source = 110;
        let mut stored = 23;
        let mut held = bottles();
        let mut saved = serde_json::json!({"Speed": -120});
        // The stack also matches a recipe. On entry the capability takes
        // precedence. Later ticks hit the item, shaft and capacity limits.
        for (tick, (limit, expected, buffer)) in
            [(100, 23, 30), (11, 34, 49), (100, 82, 31), (100, 100, 33)]
                .into_iter()
                .enumerate()
        {
            let mut data: EnergiserData = serde_json::from_value(saved).unwrap();
            let mut blocks: [EnergiserBlock<'_>; 1] = [EnergiserBlock {
                connector: 1,
                block: "create_new_age:basic_energiser",
                data: &mut data,
                rpm: -120.0,
                belt: Some(&mut held),
                capacitor: Some(Capacitor {
                    stored: &mut stored,
                    capacity: 100,
                    max_insert: limit,
                }),
            }];
            let results = graph
                .tick_energisers(
                    &recipes,
                    &mut [(0, PullSource::new(&mut source, "pull", 110))],
                    &mut blocks,
                    1,
                    1.0,
                    |_, _| false,
                    |_| 64,
                )
                .unwrap();
            assert_eq!(results[0].restored_overflow, 0);
            assert_eq!(held, bottles());
            assert_eq!((stored, data.stored), (expected, buffer));
            assert_eq!(source + stored + data.stored, 133);
            saved = serde_json::to_value(data).unwrap();
            assert_eq!(saved["Speed"], -120);
            if tick == 3 {
                assert_eq!(results[0].charge, ChargeTick::CapacitorFull);
                assert_eq!(saved["charged"], 0);
                assert_eq!(saved["needed"], 0);
                assert_eq!(saved["capacitorMode"], false);
                assert!(saved.get("tachyon:capacitor_timeout").is_none());
            } else {
                assert_eq!(
                    results[0].charge,
                    ChargeTick::Holding {
                        charged: expected,
                        needed: 100
                    }
                );
                assert_eq!(saved["charged"], expected);
                assert_eq!(saved["capacitorMode"], true);
                assert!(saved.get("tachyon:energising").is_none());
            }
        }
    }

    #[test]
    fn full_item_allows_a_recipe_but_new_capacity_settles_that_payment_first() {
        let mut graph = ConnectorGraph::default();
        let mut data: EnergiserData = serde_json::from_str(r#"{"Energy":120}"#).unwrap();
        let mut held = bottles();
        let mut stored = 80;
        let recipes = recipes();
        for (capacity, expected, buffer) in [
            (
                80,
                ChargeTick::Holding {
                    charged: 48,
                    needed: 100,
                },
                72,
            ),
            (100, ChargeTick::Cancelled { overflow: 0 }, 120),
            (
                100,
                ChargeTick::Holding {
                    charged: 80,
                    needed: 100,
                },
                120,
            ),
        ] {
            let mut blocks: [EnergiserBlock<'_>; 1] = [EnergiserBlock {
                connector: 1,
                block: "create_new_age:basic_energiser",
                data: &mut data,
                rpm: 120.0,
                belt: Some(&mut held),
                capacitor: Some(Capacitor {
                    stored: &mut stored,
                    capacity,
                    max_insert: 100,
                }),
            }];
            let result = graph
                .tick_energisers(&recipes, &mut [], &mut blocks, 1, 1.0, |_, _| false, |_| 64)
                .unwrap();
            assert_eq!(result[0].charge, expected);
            assert_eq!((stored, data.stored), (80, buffer));
            assert_eq!(held, bottles());
        }
    }

    #[test]
    fn interrupted_capacitor_forgets_progress_without_refunding_the_item() {
        let mut saved =
            serde_json::json!({"Energy":7,"capacitorModer":1,"charged":91,"needed":100});
        let mut graph = ConnectorGraph::default();
        let recipes = recipes();
        for tick in 1..=11 {
            let mut data: EnergiserData = serde_json::from_value(saved).unwrap();
            let mut blocks: [EnergiserBlock<'_>; 1] = [EnergiserBlock {
                connector: 1,
                block: "create_new_age:basic_energiser",
                data: &mut data,
                rpm: 120.0,
                belt: None,
                capacitor: None,
            }];
            let result = graph
                .tick_energisers(&recipes, &mut [], &mut blocks, 1, 1.0, |_, _| false, |_| 64)
                .unwrap();
            assert_eq!(result[0].restored_overflow, 0);
            assert_eq!(data.stored, 7);
            assert_eq!(data.charged, if tick < 10 { 91 } else { 0 });
            saved = serde_json::to_value(data).unwrap();
        }
        assert_eq!(saved["capacitorMode"], false);
        assert!(saved.get("capacitorModer").is_none());
    }

    #[test]
    fn invalid_capacitors_cannot_spend_a_network_pull() {
        use serde_json::json;
        let mut graph = ConnectorGraph::default();
        graph.connect(0, 1, 60);
        let recipes = recipes();
        for (original, start) in [
            (json!({"capacitorMode":true,"capacitorModer":0}), 1),
            (json!({"capacitorMode":2}), 1),
            (
                json!({"capacitorMode":true,"tachyon:capacitor_timeout":0}),
                1,
            ),
            (
                json!({"capacitorMode":true,"tachyon:energising":{"stack":{"id":"minecraft:glass_bottle","amount":2},"result":"minecraft:experience_bottle","timeout":10}}),
                1,
            ),
            (json!({}), 101),
        ] {
            let mut original = original;
            original["Energy"] = json!(2);
            original["charged"] = json!(5);
            original["needed"] = json!(100);
            let mut data: EnergiserData = serde_json::from_value(original.clone()).unwrap();
            let mut source = 60;
            let mut held = bottles();
            let mut stored = start;
            let mut blocks: [EnergiserBlock<'_>; 1] = [EnergiserBlock {
                connector: 1,
                block: "create_new_age:basic_energiser",
                data: &mut data,
                rpm: 120.0,
                belt: Some(&mut held),
                capacitor: Some(Capacitor {
                    stored: &mut stored,
                    capacity: 100,
                    max_insert: 100,
                }),
            }];
            assert!(
                graph
                    .tick_energisers(
                        &recipes,
                        &mut [(0, PullSource::new(&mut source, "pull", 60))],
                        &mut blocks,
                        1,
                        1.0,
                        |_, _| false,
                        |_| 64
                    )
                    .is_err()
            );
            assert_eq!((source, stored, held), (60, start, bottles()));
            assert_eq!(serde_json::to_value(data).unwrap(), original);
        }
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

    #[test]
    fn saved_connections_route_only_loaded_endpoints_and_charge_the_belt_once() {
        use serde_json::json;
        let entry = |x: i32, links: serde_json::Value| {
            json!({
                "id":"create_new_age:electrical_connector", "x":x, "y":64, "z":-9,
                "connections":links, "Keep":42
            })
        };
        let saved = json!([
            entry(-3, json!([{"position":[1,64,-9], "wire":"COPPER"}])),
            entry(7, json!([])),
            entry(
                1,
                json!([{"position":[-3,64,-9], "wire":"COPPER"},
                            {"position":[7,64,-9], "wire":"OVERCHARGED_GOLD"}])
            )
        ]);
        let nodes: Vec<ConnectorData> = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(nodes[0].supporting_position("up"), Some([-3, 63, -9]));
        assert_eq!(nodes[1].supporting_position("east"), Some([6, 64, -9]));
        let recipes = recipes();
        let mut data: EnergiserData = serde_json::from_value(json!({})).unwrap();
        let mut held = bottles();
        let mut stored = 2000;
        let mut tick = |nodes: &[ConnectorData]| {
            let mut graph = ConnectorGraph::from_connectors(nodes, 0.5).unwrap();
            let mut targets: [EnergiserBlock<'_>; 1] = [EnergiserBlock {
                connector: 1,
                block: "create_new_age:basic_energiser",
                data: &mut data,
                rpm: 250.0,
                belt: Some(&mut held),
                capacitor: None,
            }];
            graph
                .tick_energisers(
                    &recipes,
                    &mut [(0, PullSource::new(&mut stored, "pull", 2000))],
                    &mut targets,
                    2,
                    1.0,
                    |_, _| false,
                    |_| 64,
                )
                .unwrap()
                .remove(0)
                .charge
        };
        // Loading the two endpoint chunks first cannot route through the missing relay.
        assert_eq!(
            tick(&nodes[..2]),
            ChargeTick::Holding {
                charged: 0,
                needed: 100
            }
        );
        assert_eq!(tick(&nodes), ChargeTick::Converted);
        assert_eq!(
            held,
            Product {
                id: "minecraft:experience_bottle".into(),
                amount: 2
            }
        );
        assert_eq!(stored, 1488);
        assert_eq!(serde_json::to_value(data).unwrap()["Energy"], 412);
        assert_eq!(serde_json::to_value(nodes).unwrap(), saved);
    }

    #[test]
    fn live_faces_route_only_pull_energy_to_an_inert_energiser() {
        let nodes: Vec<ConnectorData> = serde_json::from_str(
            r#"[
            {"id":"create_new_age:electrical_connector","x":8,"y":65,"z":2,"connections":[]},
            {"id":"create_new_age:electrical_connector","x":3,"y":64,"z":2,
             "connections":[{"position":[8,65,2],"wire":"COPPER"}]}
        ]"#,
        )
        .unwrap();
        let mut graph = ConnectorGraph::from_connectors(&nodes, 1.0).unwrap();
        let recipes = recipes();
        let mut stored = 300;
        let mut data: EnergiserData = serde_json::from_str("{}").unwrap();
        let mut held = bottles();
        for (mode, face, expected) in [
            ("pull", "west", 0),
            ("inert", "east", 0),
            ("pull", "east", 150),
        ] {
            // World state traversal is independent of the saved node order.
            let states = [
                ConnectorState {
                    position: [3, 64, 2],
                    mode,
                    facing: "east",
                },
                ConnectorState {
                    position: [8, 65, 2],
                    mode: "inert",
                    facing: "up",
                },
            ];
            let source = EnergyFace {
                position: [2, 64, 2],
                face,
            };
            let block = EnergiserBlock {
                connector: EnergyFace {
                    position: [8, 64, 2],
                    face: "up",
                },
                block: "create_new_age:basic_energiser",
                data: &mut data,
                rpm: 250.0,
                belt: Some(&mut held),
                capacitor: None,
            };
            let (mut sources, mut blocks) = graph
                .bind_energisers(&states, [(source, &mut stored, 150)], [block])
                .unwrap();
            let results = graph
                .tick_energisers(
                    &recipes,
                    &mut sources,
                    &mut blocks,
                    1,
                    1.0,
                    |_, _| false,
                    |_| 64,
                )
                .unwrap();
            assert_eq!(results.len(), 1);
            assert_eq!(nodes[results[0].connector.unwrap()].position(), [8, 65, 2]);
            assert_eq!(stored, 300 - expected);
            if expected == 0 {
                assert_eq!(held, bottles());
                assert_eq!((data.stored, data.charged), (0, 0));
            } else {
                assert_eq!(results[0].charge, ChargeTick::Converted);
                assert_eq!(held.id, "minecraft:experience_bottle");
                assert_eq!((held.amount, data.stored, data.charged), (2, 50, 0));
            }
        }
    }

    #[test]
    fn disconnected_energisers_process_local_energy_and_refund_interrupted_work_once() {
        let mut graph = ConnectorGraph::from_connectors(&[], 1.0).unwrap();
        let recipes = recipes();
        let mut released: EnergiserData = serde_json::from_str(r#"{"Energy":70}"#).unwrap();
        let mut running: EnergiserData = serde_json::from_str(r#"{"Energy":120}"#).unwrap();
        let mut source = 200;
        let mut first = bottles();
        let mut second = bottles();
        let face = |x| EnergyFace {
            position: [x, 64, 0],
            face: "up",
        };
        for tick in 0..=11 {
            let blocks = [
                EnergiserBlock {
                    connector: face(1),
                    block: "create_new_age:basic_energiser",
                    data: &mut released,
                    rpm: 125.0,
                    belt: (tick == 0).then_some(&mut first),
                    capacitor: None,
                },
                EnergiserBlock {
                    connector: face(2),
                    block: "create_new_age:basic_energiser",
                    data: &mut running,
                    rpm: 250.0,
                    belt: (tick == 0).then_some(&mut second),
                    capacitor: None,
                },
            ];
            let (mut pulls, mut machines) = graph
                .bind_energisers(&[], [(face(3), &mut source, 200)], blocks)
                .unwrap();
            let results = graph
                .tick_energisers(
                    &recipes,
                    &mut pulls,
                    &mut machines,
                    24,
                    1.0,
                    |_, _| false,
                    |_| 64,
                )
                .unwrap();
            assert_eq!(results.len(), 2);
            assert!(results.iter().all(|r| r.connector.is_none()));
            assert_eq!(source, 200);
            if tick == 0 {
                assert_eq!(
                    results[0].charge,
                    ChargeTick::Holding {
                        charged: 48,
                        needed: 100
                    }
                );
                assert_eq!(results[1].charge, ChargeTick::Converted);
                assert_eq!(second.id, "minecraft:experience_bottle");
            } else if tick == 10 {
                assert_eq!(results[0].charge, ChargeTick::Cancelled { overflow: 0 });
            } else {
                assert_eq!(results[0].charge, ChargeTick::Idle);
            }
            assert_eq!(released.stored, if tick < 10 { 22 } else { 70 });
        }
        assert_eq!(first, bottles());
        assert_eq!((running.stored, released.charged), (20, 0));
    }

    #[test]
    fn each_network_shares_only_with_its_own_consumers_and_reindexes_after_a_join() {
        let mut graph = ConnectorGraph::default();
        graph.connect(0, 1, 100);
        graph.connect(0, 2, 100);
        graph.connect(3, 4, 100);
        let mut stores: [EnergiserData; 3] =
            std::array::from_fn(|_| serde_json::from_str("{}").unwrap());
        let mut source = 180;
        let mut isolated = 60;
        for (depth, expected, left) in [
            (0, [0, 0, 0], 180),
            (2, [45, 45, 0], 90),
            (2, [75, 75, 30], 0),
        ] {
            let mut blocks: Vec<EnergiserBlock<'_>> = [1, 2, 4]
                .into_iter()
                .zip(&mut stores)
                .map(|(connector, data)| EnergiserBlock {
                    connector,
                    block: "create_new_age:basic_energiser",
                    data,
                    rpm: 0.0,
                    belt: None,
                    capacitor: None,
                })
                .collect();
            graph
                .tick_energisers(
                    &Recipes::default(),
                    &mut [
                        (0, PullSource::new(&mut source, "pull", 90)),
                        (5, PullSource::new(&mut isolated, "pull", 60)),
                    ],
                    &mut blocks,
                    depth,
                    1.0,
                    |_, _| false,
                    |_| 64,
                )
                .unwrap();
            assert_eq!(stores.each_ref().map(|data| data.stored), expected);
            assert_eq!((source, isolated), (left, 60));
            if left == 90 {
                assert!(graph.connect(0, 3, 100));
            }
        }
    }

    #[test]
    fn ambiguous_live_storage_or_invalid_state_cannot_spend_energy() {
        let nodes: Vec<ConnectorData> = serde_json::from_str(
            r#"[
            {"id":"create_new_age:electrical_connector","x":2,"y":0,"z":0,"connections":[]},
            {"id":"create_new_age:electrical_connector","x":0,"y":0,"z":0,"connections":[]}
        ]"#,
        )
        .unwrap();
        let graph = ConnectorGraph::from_connectors(&nodes, 1.0).unwrap();
        let state = ConnectorState {
            position: [2, 0, 0],
            mode: "pull",
            facing: "east",
        };
        let port = EnergyFace {
            position: [1, 0, 0],
            face: "east",
        };
        let mut stored = 83;
        for other in [
            state,
            ConnectorState {
                position: [0, 0, 0],
                facing: "west",
                ..state
            },
            ConnectorState {
                position: [0, 0, 0],
                mode: "push",
                ..state
            },
            ConnectorState {
                position: [0, 0, 0],
                facing: "invalid",
                ..state
            },
            ConnectorState {
                position: [4, 0, 0],
                ..state
            },
        ] {
            assert!(
                graph
                    .bind_energisers(&[state, other], [(port, &mut stored, 80)], [])
                    .is_err()
            );
        }
        let mut data: EnergiserData = serde_json::from_str(r#"{"Energy":8}"#).unwrap();
        let block = EnergiserBlock {
            connector: port,
            block: "create_new_age:basic_energiser",
            data: &mut data,
            rpm: 0.0,
            belt: None,
            capacitor: None,
        };
        assert!(
            graph
                .bind_energisers(&[state], [(port, &mut stored, 80)], [block])
                .is_err()
        );
        assert_eq!((stored, data.stored), (83, 8));
    }

    #[test]
    fn connector_load_rejects_ambiguous_topology_and_unknown_wire_names() {
        use serde_json::json;
        let node = |x: i32, dest: i32, wire: &str| {
            json!({
                "id":"create_new_age:electrical_connector", "x":x,"y":0,"z":0,
                "connections":[{"position":[dest,0,0], "wire":wire}]
            })
        };
        let first = node(0, 1, "COPPER");
        for invalid in [
            node(0, 2, "COPPER"),
            node(1, 1, "COPPER"),
            node(1, 0, "OVERCHARGED_IRON"),
        ] {
            let nodes: Vec<ConnectorData> =
                serde_json::from_value(json!([first, invalid])).unwrap();
            assert!(ConnectorGraph::from_connectors(&nodes, 1.0).is_err());
        }
        assert!(
            serde_json::from_value::<ConnectorData>(node(0, 1, "create_new_age:copper_wire"))
                .is_err()
        );
    }
}
