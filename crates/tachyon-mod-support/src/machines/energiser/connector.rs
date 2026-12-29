//! New Age 1.2.0 AbstractElectricalConnector block entity data. The world
//! owns block-state properties, including `mode` and `facing`.
use super::{ConnectorGraph, EnergiserBlock, PullSource, wire_conductivity};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Live properties at the connector, independent of its saved connections.
#[derive(Clone, Copy, Debug)]
pub struct ConnectorState<'a> {
    pub position: [i32; 3],
    pub mode: &'a str,
    pub facing: &'a str,
}

/// The side on which a supporting block exposes its energy storage.
#[derive(Clone, Copy, Debug)]
pub struct EnergyFace<'a> {
    pub position: [i32; 3],
    pub face: &'a str,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ConnectorData {
    id: String,
    x: i32,
    y: i32,
    z: i32,
    connections: Vec<Connection>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Connection {
    position: [i32; 3],
    wire: Wire,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

// WireType.name() is saved in the compound, not the item registry id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Wire {
    Copper,
    OverchargedIron,
    OverchargedGold,
    OverchargedDiamond,
}

impl Wire {
    fn item(self) -> &'static str {
        match self {
            Self::Copper => "create_new_age:copper_wire",
            Self::OverchargedIron => "create_new_age:overcharged_iron_wire",
            Self::OverchargedGold => "create_new_age:overcharged_golden_wire",
            Self::OverchargedDiamond => "create_new_age:overcharged_diamond_wire",
        }
    }
}

impl ConnectorData {
    pub fn position(&self) -> [i32; 3] {
        [self.x, self.y, self.z]
    }

    /// ElectricalConnectorBlockEntity.getSupportingBlockPos steps opposite
    /// the facing. Look up the source or consumer on that block and face.
    pub fn supporting_position(&self, facing: &str) -> Option<[i32; 3]> {
        supporting_position(self.position(), facing)
    }
}

fn supporting_position([x, y, z]: [i32; 3], facing: &str) -> Option<[i32; 3]> {
    let [dx, dy, dz] = match facing {
        "down" => [0, 1, 0],
        "up" => [0, -1, 0],
        "north" => [0, 0, 1],
        "south" => [0, 0, -1],
        "west" => [1, 0, 0],
        "east" => [-1, 0, 0],
        _ => return None,
    };
    Some([x.checked_add(dx)?, y.checked_add(dy)?, z.checked_add(dz)?])
}

impl ConnectorGraph {
    /// Rebuild when loaded connectors or links change, once per dimension.
    /// Slice indices identify connectors in the results of `tick_energisers`.
    pub fn from_connectors(nodes: &[ConnectorData], multiplier: f64) -> Result<Self, &'static str> {
        if !multiplier.is_finite() || multiplier < 0.0 {
            return Err("invalid conductivity multiplier");
        }
        let mut positions = BTreeMap::new();
        for (index, node) in nodes.iter().enumerate() {
            if node.id != "create_new_age:electrical_connector" {
                return Err("invalid New Age connector id");
            }
            if positions.insert(node.position(), index).is_some() {
                return Err("duplicate New Age connector position");
            }
        }
        let mut graph = Self::default();
        let mut wires = BTreeMap::new();
        for (from, node) in nodes.iter().enumerate() {
            let mut seen = BTreeSet::new();
            for link in &node.connections {
                if !seen.insert(link.position) {
                    return Err("duplicate New Age wire endpoint");
                }
                // updateConnections defers absent endpoints. Keep their
                // original records intact for a later chunk load.
                let Some(&to) = positions.get(&link.position) else {
                    continue;
                };
                // connect() fills in both directions even for a one-sided
                // record. Reciprocal records share one conductivity budget.
                let key = (from.min(to), from.max(to));
                if let Some(previous) = wires.insert(key, link.wire) {
                    if previous != link.wire {
                        return Err("conflicting New Age wire types");
                    }
                    continue;
                }
                let capacity = wire_conductivity(link.wire.item(), multiplier)
                    .ok_or("invalid New Age conductivity")?;
                if !graph.connect(from, to, capacity) {
                    return Err("invalid New Age wire endpoints");
                }
            }
        }
        graph.positions = positions;
        Ok(graph)
    }

    /// Match live energy faces to a graph built with `from_connectors`.
    /// Supply one face per storage, in server traversal order. Each source
    /// gives its face, available energy and per-tick extraction limit. Pass
    /// the resulting sources and machines directly to `tick_energisers`.
    /// Unmatched sources remain untouched. Every machine retains its place
    /// in the input order, even when it has no connector on the given face.
    pub fn bind_energisers<'a>(
        &self,
        states: &[ConnectorState<'_>],
        sources: impl IntoIterator<Item = (EnergyFace<'a>, &'a mut u64, u64)>,
        blocks: impl IntoIterator<Item = EnergiserBlock<'a, EnergyFace<'a>>>,
    ) -> Result<
        (
            Vec<(usize, PullSource<'a>)>,
            Vec<EnergiserBlock<'a, Option<usize>>>,
        ),
        &'static str,
    > {
        let mut seen = BTreeSet::new();
        let mut supports = BTreeMap::new();
        for state in states {
            let &index = self
                .positions
                .get(&state.position)
                .ok_or("unloaded New Age connector")?;
            if !seen.insert(index) {
                return Err("duplicate New Age connector state");
            }
            if !matches!(state.mode, "pull" | "inert") {
                return Err("invalid New Age connector mode");
            }
            let position = supporting_position(state.position, state.facing)
                .ok_or("invalid New Age connector facing or position")?;
            // ElectricalNetwork skips connector block entities as storage.
            if self.positions.contains_key(&position) {
                continue;
            }
            // Keep ambiguous supports out of unrelated networks' way. Only
            // reject them if the host actually supplies storage there.
            supports
                .entry(position)
                .and_modify(|entry| *entry = None)
                .or_insert(Some((index, state.facing, state.mode)));
        }
        let mut occupied = BTreeSet::new();
        let mut resolve = |port: EnergyFace<'_>| {
            if !occupied.insert(port.position) {
                return Err("duplicate New Age energy storage");
            }
            match supports.get(&port.position).copied() {
                Some(None) => Err("ambiguous New Age supporting block"),
                Some(Some((index, facing, mode))) if facing == port.face => Ok(Some((index, mode))),
                _ => Ok(None),
            }
        };
        let mut pulls = Vec::new();
        for (port, stored, limit) in sources {
            if let Some((index, mode)) = resolve(port)? {
                pulls.push((index, PullSource::new(stored, mode, limit)));
            }
        }
        let mut machines = Vec::new();
        for block in blocks {
            machines.push(EnergiserBlock {
                connector: resolve(block.connector)?.map(|(index, _)| index),
                block: block.block,
                data: block.data,
                rpm: block.rpm,
                belt: block.belt,
                capacitor: block.capacitor,
            });
        }
        Ok((pulls, machines))
    }
}
