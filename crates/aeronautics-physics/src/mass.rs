//! Rigid-body mass, center of mass, and moment of inertia from contraption blocks.

use rapier3d_f64::glamx::{DMat3, DVec3};
use rapier3d_f64::prelude::MassProperties as RapierMass;

use crate::catalog::{self, TireKind};
use crate::math::{Facing, Pos, Vec3};

/// Runtime projection of a vessel's saved state. Cargo owns the original properties and NBT.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Machine {
    /// Aviate equipment projected from block entity data, rebuilt on load.
    pub rotor: Option<crate::aviate::Rotor>,
    pub motor_curve: Option<[u8; 16]>,
    /// Remaining piston-engine capacity after thermal derating.
    pub engine_power: Option<f32>,
    /// Projected from the edge insert on a reinforced Aviate wing.
    pub wing_radiator: bool,
    /// Contact normal and strength available to a comparator, never a direct power source.
    pub torsion_reading: Option<([i32; 3], u8)>,
    pub properties: Vec<(String, String)>,
    /// Cached local selection bounds when they differ from physical collision.
    pub outline: Option<Vec<[f32; 6]>>,
    pub target: Option<i32>,
    pub signal: u8,
    /// Outgoing weak power per local face, ordered like `create_kinetics::Dir::ALL`.
    /// A zero on one face is independent of neighbouring sources and of the other faces.
    pub face_power: Option<[u8; 6]>,
    pub crank_ticks: i32,
    pub backwards: bool,
    pub modifier: i32,
    pub turn_angle: Option<create_kinetics::TurnAngle>,
    pub generated: f32,
    /// Fraction of a Create Submarines ballast tank capacity filled with water.
    pub ballast_fill: f64,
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
    /// Local piston travel survives suspension, unloading and reassembly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dock: Option<crate::docking::Travel>,
    /// Whether the captured block can pass a comparator reading from the next cell.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub comparator_conductor: bool,
    /// Burner heat level (`0..=15`) when `role == BlockRole::Burner`.
    pub heat: u8,
    /// Mounted tire on `offroad:wheel_mount`.
    pub tire: Option<TireKind>,
    /// Local collision boxes of the captured state. None is the common full cube;
    /// an explicitly empty list is a non-colliding state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Vec<[f32; 6]>>,
    /// Wheel suspension strength divided by ten. Zero selects the default strength of ten.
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
            dock: None,
            comparator_conductor: false,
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
    /// For asymmetric hulls only. Rebuilt from the blocks on load. Rapier's
    /// body origin is the centre of mass, not the hull's grid origin.
    #[serde(skip)]
    principal: Option<RapierMass>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
}

impl Default for MassProperties {
    fn default() -> Self {
        Self {
            total_mass: 100.0,
            center_of_mass: [0.5, 0.5, 0.5],
            inertia_diag: [100.0, 100.0, 100.0],
            principal: None,
            bounds_min: [0.0, 0.0, 0.0],
            bounds_max: [1.0, 1.0, 1.0],
        }
    }
}

impl MassProperties {
    pub(crate) fn rapier_mass(&self) -> RapierMass {
        self.principal.unwrap_or_else(|| {
            RapierMass::new(DVec3::ZERO, self.total_mass, self.inertia_diag.into())
        })
    }

    pub(crate) fn moments(&self) -> Vec3 {
        self.principal
            .map_or(self.inertia_diag, |p| p.principal_inertia().to_array())
    }

    /// Body-local change in angular velocity from an angular impulse.
    pub fn angular_response(&self, impulse: Vec3) -> Vec3 {
        let Some(p) = self.principal else {
            return [0, 1, 2].map(|i| impulse[i] / self.inertia_diag[i]);
        };
        let axes = p.principal_inertia_local_frame;
        let local = axes.conjugate() * DVec3::from(impulse);
        (axes * (local * p.inv_principal_inertia)).to_array()
    }

    /// Body-local torque required by a controller targeting an angular acceleration.
    pub(crate) fn torque_for_acceleration(&self, acceleration: Vec3) -> Vec3 {
        let Some(p) = self.principal else {
            return [0, 1, 2].map(|i| acceleration[i] * self.inertia_diag[i]);
        };
        let axes = p.principal_inertia_local_frame;
        let local = axes.conjugate() * DVec3::from(acceleration);
        (axes * (local * p.principal_inertia())).to_array()
    }
}

/// Computes mass, center of mass, full inertia tensor, and local bounding box.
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
    // The integrator's minimum mass must not shift lightweight parts toward
    // the origin. Nonempty assemblies contain only positive block masses.
    let com = weighted_pos.map(|moment| moment / total_mass);

    // Unit cube box inertia around its own center is m / 6, plus m * d^2 parallel axis term.
    let mut inertia = [0.0_f64; 3];
    let (mut xy, mut xz, mut yz) = (0., 0., 0.);
    for cell in blocks {
        let m = catalog::classify(&cell.id).mass_kg;
        let dx = f64::from(cell.local[0]) + 0.5 - com[0];
        let dy = f64::from(cell.local[1]) + 0.5 - com[1];
        let dz = f64::from(cell.local[2]) + 0.5 - com[2];
        let self_i = m / 6.0;
        inertia[0] += self_i + m * (dy * dy + dz * dz);
        inertia[1] += self_i + m * (dx * dx + dz * dz);
        inertia[2] += self_i + m * (dx * dx + dy * dy);
        xy -= m * dx * dy;
        xz -= m * dx * dz;
        yz -= m * dy * dz;
    }

    // Clamp in principal space so a thin diagonal strut has the same spin
    // limit as an axis-aligned strut. Ignore roundoff on symmetric hulls.
    let min_i = safe_mass * 0.5;
    let tolerance = inertia.into_iter().fold(0., f64::max) * 1e-12;
    let principal = if xy.abs().max(xz.abs()).max(yz.abs()) <= tolerance {
        inertia = inertia.map(|moment| moment.max(min_i));
        None
    } else {
        let tensor = DMat3::from_cols(
            DVec3::new(inertia[0], xy, xz),
            DVec3::new(xy, inertia[1], yz),
            DVec3::new(xz, yz, inertia[2]),
        );
        let mut p = RapierMass::with_inertia_matrix(DVec3::ZERO, safe_mass, tensor);
        let moments = p.principal_inertia();
        if moments.min_element() < min_i {
            p.inv_principal_inertia = moments.max(DVec3::splat(min_i)).recip();
            let adjusted = p.reconstruct_inertia_matrix();
            inertia = [adjusted.x_axis.x, adjusted.y_axis.y, adjusted.z_axis.z];
        }
        Some(p)
    };

    MassProperties {
        total_mass: safe_mass,
        center_of_mass: com,
        inertia_diag: inertia,
        principal,
        bounds_min: bmin,
        bounds_max: bmax,
    }
}
