//! New Age 1.2.0 AbstractElectricalConnector block entity data. The world
//! owns block-state properties, including `mode` and `facing`.
use super::{ConnectorGraph, wire_conductivity};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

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
    /// ElectricalConnectorBlockEntity.getSupportingBlockPos steps opposite
    /// the facing. Look up the source or consumer on that block and face.
    pub fn supporting_position(&self, facing: &str) -> Option<[i32; 3]> {
        let [dx, dy, dz] = match facing {
            "down" => [0, 1, 0],
            "up" => [0, -1, 0],
            "north" => [0, 0, 1],
            "south" => [0, 0, -1],
            "west" => [1, 0, 0],
            "east" => [-1, 0, 0],
            _ => return None,
        };
        Some([
            self.x.checked_add(dx)?,
            self.y.checked_add(dy)?,
            self.z.checked_add(dz)?,
        ])
    }
}

impl ConnectorGraph {
    /// Rebuild when loaded connectors or links change, once per dimension.
    /// Slice indices are the connector ids for `tick_energisers`. Supply the
    /// live block-state `mode` when constructing each `PullSource`.
    pub fn from_connectors(nodes: &[ConnectorData], multiplier: f64) -> Result<Self, &'static str> {
        if !multiplier.is_finite() || multiplier < 0.0 {
            return Err("invalid conductivity multiplier");
        }
        let mut positions = BTreeMap::new();
        for (index, node) in nodes.iter().enumerate() {
            if node.id != "create_new_age:electrical_connector" {
                return Err("invalid New Age connector id");
            }
            if positions.insert([node.x, node.y, node.z], index).is_some() {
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
        Ok(graph)
    }
}
