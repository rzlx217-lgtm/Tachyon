//! Rigid-body mass, center of mass, and moment of inertia from contraption blocks.

use crate::catalog::{self, TireKind};
use crate::math::{Facing, Pos, Vec3};

/// Runtime projection of a vessel's saved state. Cargo owns the original properties and NBT.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Machine {
    pub properties: Vec<(String, String)>,
    pub target: Option<i32>,
    pub signal: u8,
    pub crank_ticks: i32,
    pub backwards: bool,
    pub modifier: i32,
    pub generated: f32,
    /// Active press or mixer stroke, in the machine's own progress units.
    pub stroke: Option<(u16, u8)>,
    pub links: Vec<Pos>,
    /// Indices of the connected cutting face, rebuilt from the rigid hull on load.
    pub cutters: Vec<usize>,
}

impl Machine {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// A single block cell belonging to an assembled 6-DOF contraption.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BlockCell {
    #[serde(skip)]
    pub machine: Option<Box<Machine>>,
    pub local: Pos,
    pub id: String,
    pub facing: Facing,
    pub powered: bool,
    /// Burner heat level (`0..=15`) when `role == BlockRole::Burner`.
    pub heat: u8,
    /// Mounted tire on `offroad:wheel_mount`.
    pub tire: Option<TireKind>,
    /// Local collision boxes of the captured state. None is the common full cube;
    /// an explicitly empty list is a non-colliding state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Vec<[f32; 6]>>,
    /// Custom wheel suspension stiffness multiplier (`0.0` = default `1.0`, range `0.25..=3.0`).
    #[serde(default)]
    pub suspension_stiffness: f32,
    /// Custom steering wheel travel limit in degrees (`0.0` = default `45.0`, range `15.0..=180.0`).
    #[serde(default)]
    pub steering_limit_deg: f32,
    /// Analog cruise throttle trim for `simulated:throttle_lever` (`-1.0..=1.0`, `0.0` = neutral).
    #[serde(default)]
    pub throttle_level: f32,
    /// Custom minimum Y altitude threshold for `simulated:altitude_sensor` (default `64.0`, clamped `-64.0..=376.0`).
    #[serde(default)]
    pub altitude_min: f32,
    /// Whether the minimum altitude has been configured; keeps an explicit Y=0 distinct from the legacy default.
    #[serde(default)]
    pub altitude_min_set: bool,
    /// Custom maximum Y altitude threshold for `simulated:altitude_sensor` (default `256.0`, clamped `-64.0..=384.0`).
    #[serde(default)]
    pub altitude_max: f32,
    /// Whether the maximum altitude has been configured; keeps an explicit Y=0 distinct from the legacy default.
    #[serde(default)]
    pub altitude_max_set: bool,
    /// Custom max speed threshold in blocks/s for `simulated:velocity_sensor` (`0.0` = default `30.0`, range `2.0..=64.0`).
    #[serde(default)]
    pub velocity_max: f32,
    /// Per-key Redstone Link frequency item pair for `simulated:linked_typewriter`
    /// (index = keyboard key, `""` = empty slot). Trailing empty keys are trimmed on save.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub typewriter_frequencies: Vec<[String; 2]>,
    /// Typewriter keys currently held by a player with the screen open. Runtime only:
    /// never persisted, so a crash or logout cannot leave a key stuck down.
    #[serde(default, skip_serializing)]
    pub typewriter_pressed: Vec<u8>,
}

impl BlockCell {
    /// Convenience constructor for tests and assemblers.
    pub fn new(local: Pos, id: impl Into<String>, facing: Facing) -> Self {
        Self {
            machine: None,
            local,
            id: id.into(),
            facing,
            powered: false,
            heat: 0,
            tire: None,
            shape: None,
            suspension_stiffness: 0.0,
            steering_limit_deg: 0.0,
            throttle_level: 0.0,
            altitude_min: 0.0,
            altitude_min_set: false,
            altitude_max: 0.0,
            altitude_max_set: false,
            velocity_max: 0.0,
            typewriter_frequencies: Vec::new(),
            typewriter_pressed: Vec::new(),
        }
    }
}

/// Aggregate rigid-body mass distribution computed via the parallel-axis theorem.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MassProperties {
    pub total_mass: f64,
    pub center_of_mass: Vec3,
    pub inertia_diag: Vec3,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
}

impl Default for MassProperties {
    fn default() -> Self {
        Self {
            total_mass: 100.0,
            center_of_mass: [0.5, 0.5, 0.5],
            inertia_diag: [100.0, 100.0, 100.0],
            bounds_min: [0.0, 0.0, 0.0],
            bounds_max: [1.0, 1.0, 1.0],
        }
    }
}

/// Computes mass, center of mass, diagonal inertia tensor, and local bounding box.
pub fn compute_mass_properties(blocks: &[BlockCell]) -> MassProperties {
    if blocks.is_empty() {
        return MassProperties::default();
    }

    let mut total_mass = 0.0_f64;
    let mut weighted_pos = [0.0_f64; 3];
    let mut bmin = [f64::INFINITY; 3];
    let mut bmax = [f64::NEG_INFINITY; 3];

    for cell in blocks {
        let m = catalog::classify(&cell.id).mass_kg;
        let c = [
            f64::from(cell.local[0]) + 0.5,
            f64::from(cell.local[1]) + 0.5,
            f64::from(cell.local[2]) + 0.5,
        ];
        total_mass += m;
        for i in 0..3 {
            weighted_pos[i] += m * c[i];
            bmin[i] = bmin[i].min(f64::from(cell.local[i]));
            bmax[i] = bmax[i].max(f64::from(cell.local[i]) + 1.0);
        }
    }

    let safe_mass = total_mass.max(10.0);
    let com = [
        weighted_pos[0] / safe_mass,
        weighted_pos[1] / safe_mass,
        weighted_pos[2] / safe_mass,
    ];

    // Unit cube box inertia around its own center is m / 6, plus m * d^2 parallel axis term.
    let mut inertia = [0.0_f64; 3];
    for cell in blocks {
        let m = catalog::classify(&cell.id).mass_kg;
        let dx = f64::from(cell.local[0]) + 0.5 - com[0];
        let dy = f64::from(cell.local[1]) + 0.5 - com[1];
        let dz = f64::from(cell.local[2]) + 0.5 - com[2];
        let self_i = m / 6.0;
        inertia[0] += self_i + m * (dy * dy + dz * dz);
        inertia[1] += self_i + m * (dx * dx + dz * dz);
        inertia[2] += self_i + m * (dx * dx + dy * dy);
    }

    // Clamp minimum inertia so single-block contraptions never suffer singular spin spikes.
    let min_i = safe_mass * 0.5;
    inertia[0] = inertia[0].max(min_i);
    inertia[1] = inertia[1].max(min_i);
    inertia[2] = inertia[2].max(min_i);

    MassProperties {
        total_mass: safe_mass,
        center_of_mass: com,
        inertia_diag: inertia,
        bounds_min: bmin,
        bounds_max: bmax,
    }
}
