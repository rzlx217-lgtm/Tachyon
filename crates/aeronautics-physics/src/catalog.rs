//! Physical classification of `aeronautics:*`, `simulated:*`, `offroad:*`, `create:*` and vanilla blocks.

/// Built-in 1.3.3 TireLike components. The first four network IDs are
/// unchanged. The last six items supply a tire without consuming a separate rim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TireKind {
    Small,
    Standard,
    Large,
    Monstrous,
    CrushingWheel,
    WaterWheel,
    Flywheel,
    LargeWaterWheel,
    RockcuttingWheel,
    MechanicalRoller,
}

impl TireKind {
    pub const ALL: [Self; 10] = [
        Self::Small,
        Self::Standard,
        Self::Large,
        Self::Monstrous,
        Self::CrushingWheel,
        Self::WaterWheel,
        Self::Flywheel,
        Self::LargeWaterWheel,
        Self::RockcuttingWheel,
        Self::MechanicalRoller,
    ];

    pub fn from_item_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.item_id() == id)
    }

    pub fn item_id(self) -> &'static str {
        match self {
            Self::Small => "offroad:small_tire",
            Self::Standard => "offroad:tire",
            Self::Large => "offroad:large_tire",
            Self::Monstrous => "offroad:monstrous_tire",
            Self::CrushingWheel => "create:crushing_wheel",
            Self::WaterWheel => "create:water_wheel",
            Self::Flywheel => "create:flywheel",
            Self::LargeWaterWheel => "create:large_water_wheel",
            Self::RockcuttingWheel => "offroad:rockcutting_wheel",
            Self::MechanicalRoller => "create:mechanical_roller",
        }
    }

    /// Radius of the contact patch in blocks, separate from suspension travel.
    pub fn radius(self) -> f64 {
        match self {
            Self::Small => 0.75,
            Self::Standard => 0.96875,
            Self::Large => 1.25,
            Self::Monstrous => 2.,
            Self::CrushingWheel | Self::WaterWheel => 1.,
            Self::Flywheel => 1.375,
            Self::LargeWaterWheel => 2.4375,
            Self::RockcuttingWheel => 0.8,
            Self::MechanicalRoller => 0.7,
        }
    }

    /// Available spring travel is independent of the tire radius.
    pub const TRAVEL: f64 = 0.65;

    /// Distance to the ground at full droop, measured from the hub at rest.
    pub fn rest_length(self) -> f64 {
        self.radius() + Self::TRAVEL
    }

    /// Visual hub position relative to the mount's centre.
    pub fn suspension_extension(self, compression: f32) -> f32 {
        (Self::TRAVEL as f32 - compression).clamp(-0.45, Self::TRAVEL as f32)
    }

    /// Pilot throttle without a shaft uses Tachyon's drive tuning.
    pub fn max_drive_force(self) -> f64 {
        match self {
            Self::Small | Self::RockcuttingWheel | Self::MechanicalRoller => 5_500.,
            Self::Standard | Self::WaterWheel | Self::CrushingWheel => 9_500.,
            Self::Large | Self::Flywheel => 16_000.,
            Self::Monstrous | Self::LargeWaterWheel => 28_000.,
        }
    }
}

/// Functional role of a block inside a 6-DOF contraption.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockRole {
    /// Normal structural block.
    Hull,
    /// Airtight / hot-air balloon envelope fabric (`aeronautics:*_envelope`).
    Envelope,
    /// Adjustable or blaze heat source (`aeronautics:adjustable_burner`, `create:blaze_burner`).
    Burner,
    /// Anti-gravity block (`aeronautics:levitite`, `aeronautics:pearlescent_levitite`).
    Levitite,
    /// Forward/directional propeller thrust producer.
    Propeller,
    /// Gyroscopic stabilized propeller (adds attitude control authority).
    GyroPropeller,
    /// Steam jet vent (`aeronautics:steam_vent`).
    SteamVent,
    /// Aerodynamic wing/sail surface (`simulated:*_symmetric_sail`, `create:*_sail`, `create:sail_frame`).
    Sail,
    /// Portable combustion/rotational engine (`simulated:*_portable_engine`).
    Engine,
    /// Pilot helm (`simulated:steering_wheel`) or throttle (`simulated:throttle_lever`).
    Helm,
    /// Ground wheel mount (`offroad:wheel_mount`).
    WheelMount,
    /// Physics assembler core (`simulated:physics_assembler`).
    Assembler,
    /// Telemetry sensor (`simulated:altitude_sensor`, `simulated:velocity_sensor`).
    Sensor,
    /// Pilot seat (`create:*_seat`, `simulated:*_seat`).
    Seat,
}

/// Static physical metadata derived from a block's ID.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockMass {
    pub mass_kg: f64,
    pub drag_area: f64,
    pub buoyant_lift_n: f64,
    pub role: BlockRole,
}

/// Returns `true` if a block must never be absorbed into a flying/driving contraption.
pub fn is_unmovable(id: &str) -> bool {
    matches!(
        id,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:water"
            | "minecraft:lava"
            | "minecraft:bedrock"
            | "minecraft:obsidian"
            | "minecraft:crying_obsidian"
            | "minecraft:barrier"
            | "minecraft:end_portal"
            | "minecraft:end_portal_frame"
            | "minecraft:nether_portal"
            | "minecraft:command_block"
            | "minecraft:chain_command_block"
            | "minecraft:repeating_command_block"
            | "minecraft:structure_block"
            | "minecraft:jigsaw"
            | "minecraft:reinforced_deepslate"
    )
}

/// Returns `true` if `id` is any Create Aeronautics envelope block.
pub fn is_envelope(id: &str) -> bool {
    let Some(name) = id.strip_prefix("aeronautics:") else {
        return false;
    };
    name.ends_with("_envelope") || name.ends_with("_envelope_encased_shaft")
}

pub(crate) const SAIL_MASS_KG: f64 = 15.;

/// Returns `true` if `id` is an aerodynamic sail or wing block.
pub fn is_sail(id: &str) -> bool {
    if let Some(name) = id.strip_prefix("simulated:") {
        return name.ends_with("_symmetric_sail");
    }
    if let Some(name) = id.strip_prefix("create:") {
        return name.ends_with("_sail") || name == "sail_frame";
    }
    false
}

/// Returns `true` if `id` is a portable engine block.
pub fn is_engine(id: &str) -> bool {
    id.strip_prefix("simulated:")
        .is_some_and(|name| name.ends_with("_portable_engine"))
        || id == "create:creative_motor"
}

/// Returns `true` if `id` is a vehicle/contraption seat block.
pub fn is_seat(id: &str) -> bool {
    id == "create_quantum:rocket_cockpit"
        || id
            .strip_prefix("create:")
            .or_else(|| id.strip_prefix("simulated:"))
            .is_some_and(|name| name.ends_with("_seat"))
}

/// Computes physical properties for a block ID.
pub fn classify(id: &str) -> BlockMass {
    if is_envelope(id) {
        return BlockMass {
            mass_kg: 12.0,
            drag_area: 0.7,
            buoyant_lift_n: 0.0,
            role: BlockRole::Envelope,
        };
    }
    if is_sail(id) {
        return BlockMass {
            mass_kg: SAIL_MASS_KG,
            drag_area: 1.4,
            buoyant_lift_n: 0.0,
            role: BlockRole::Sail,
        };
    }
    if is_engine(id) {
        return BlockMass {
            mass_kg: 180.0,
            drag_area: 0.9,
            buoyant_lift_n: 0.0,
            role: BlockRole::Engine,
        };
    }
    if is_seat(id) {
        return BlockMass {
            mass_kg: 35.0,
            drag_area: 0.4,
            buoyant_lift_n: 0.0,
            role: BlockRole::Seat,
        };
    }
    match id {
        // Hollow sandwich panels, pressure glazing and hot structure. These are
        // passive loads. The rocket flight controller supplies the actual thrust.
        "create_quantum:hull_panel"
        | "create_quantum:rocket_fairing"
        | "create_quantum:heat_shield"
        | "create_quantum:thrust_frame"
        | "create_quantum:cabin_glass"
        | "create_quantum:crew_seat"
        | "create_quantum:heavy_thruster"
        | "create_quantum:engine_bell"
        | "create_quantum:pressure_chamber"
        | "create_quantum:interstage"
        | "create_quantum:payload_rack"
        | "create_quantum:booster_clamp"
        | "create_quantum:fuel_manifold"
        | "create_quantum:reaction_control_unit"
        | "create_quantum:landing_leg"
        | "create_quantum:thermal_radiator"
        | "create_quantum:navigation_beacon" => BlockMass {
            mass_kg: match id {
                "create_quantum:hull_panel" | "create_quantum:rocket_fairing" => 12.,
                "create_quantum:heat_shield" => 18.,
                "create_quantum:thrust_frame" => 22.,
                "create_quantum:cabin_glass" => 28.,
                "create_quantum:booster_clamp" => 45.,
                "create_quantum:interstage" => 60.,
                "create_quantum:payload_rack" => 32.,
                "create_quantum:crew_seat" => 35.,
                "create_quantum:heavy_thruster" => 480.,
                "create_quantum:engine_bell" => 90.,
                "create_quantum:fuel_manifold" => 80.,
                "create_quantum:reaction_control_unit" => 70.,
                "create_quantum:landing_leg" => 55.,
                "create_quantum:thermal_radiator" => 40.,
                "create_quantum:navigation_beacon" => 30.,
                _ => 240.,
            },
            drag_area: match id {
                "create_quantum:landing_leg" => 0.45,
                "create_quantum:thermal_radiator" => 0.8,
                "create_quantum:fuel_manifold" | "create_quantum:reaction_control_unit" => 0.2,
                _ => 0.12,
            },
            buoyant_lift_n: 0.,
            role: BlockRole::Hull,
        },
        "aeronautics:adjustable_burner" | "create:blaze_burner" => BlockMass {
            mass_kg: 95.0,
            drag_area: 0.8,
            buoyant_lift_n: 0.0,
            role: BlockRole::Burner,
        },
        "aeronautics:levitite" | "aeronautics:pearlescent_levitite" => BlockMass {
            mass_kg: 30.0,
            drag_area: 0.8,
            // Strong upward anti-gravity lift per block (~350 kg equivalent payload).
            buoyant_lift_n: 3_500.0,
            role: BlockRole::Levitite,
        },
        "aeronautics:propeller_bearing"
        | "aeronautics:wooden_propeller"
        | "aeronautics:andesite_propeller"
        | "aeronautics:smart_propeller" => BlockMass {
            mass_kg: 85.0,
            drag_area: 0.5,
            buoyant_lift_n: 0.0,
            role: BlockRole::Propeller,
        },
        "aeronautics:gyroscopic_propeller_bearing" => BlockMass {
            mass_kg: 110.0,
            drag_area: 0.5,
            buoyant_lift_n: 0.0,
            role: BlockRole::GyroPropeller,
        },
        "aeronautics:steam_vent" => BlockMass {
            mass_kg: 45.0,
            drag_area: 0.6,
            buoyant_lift_n: 0.0,
            role: BlockRole::SteamVent,
        },
        "simulated:steering_wheel" | "simulated:throttle_lever" => BlockMass {
            mass_kg: 25.0,
            drag_area: 0.35,
            buoyant_lift_n: 0.0,
            role: BlockRole::Helm,
        },
        "offroad:borehead_bearing" => BlockMass {
            mass_kg: 130.0,
            drag_area: 0.65,
            buoyant_lift_n: 0.0,
            role: BlockRole::Hull,
        },
        "offroad:wheel_mount" => BlockMass {
            mass_kg: 130.0,
            drag_area: 0.65,
            buoyant_lift_n: 0.0,
            role: BlockRole::WheelMount,
        },
        "simulated:physics_assembler" => BlockMass {
            mass_kg: 140.0,
            drag_area: 0.9,
            buoyant_lift_n: 0.0,
            role: BlockRole::Assembler,
        },
        "simulated:altitude_sensor" | "simulated:velocity_sensor" => BlockMass {
            mass_kg: 20.0,
            drag_area: 0.4,
            buoyant_lift_n: 0.0,
            role: BlockRole::Sensor,
        },
        "simulated:linked_typewriter" => BlockMass {
            mass_kg: 25.0,
            drag_area: 0.4,
            buoyant_lift_n: 0.0,
            role: BlockRole::Sensor,
        },
        _ => BlockMass {
            mass_kg: default_mass_kg(id),
            drag_area: 0.85,
            buoyant_lift_n: 0.0,
            role: BlockRole::Hull,
        },
    }
}

/// One ordinary solid block. Sable assigns this block one mass unit.
pub(crate) const DEFAULT_BLOCK_MASS_KG: f64 = 80.;

fn default_mass_kg(id: &str) -> f64 {
    if id.contains("netherite") || id.contains("anvil") || id.contains("iron_block") {
        450.0
    } else if id.contains("copper")
        || id.contains("brass")
        || id.contains("zinc")
        || id.contains("steel")
    {
        220.0
    } else if id.contains("stone")
        || id.contains("andesite")
        || id.contains("brick")
        || id.contains("deepslate")
    {
        160.0
    } else if id.contains("glass") || id.contains("window") {
        50.0
    } else if id.contains("wool")
        || id.contains("carpet")
        || id.contains("plank")
        || id.contains("wood")
        || id.contains("oak")
        || id.contains("spruce")
        || id.contains("birch")
    {
        45.0
    } else {
        DEFAULT_BLOCK_MASS_KG
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_create_and_simulated_seats() {
        assert!(is_seat("create:white_seat"));
        assert!(is_seat("create:red_seat"));
        assert_eq!(classify("create:white_seat").role, BlockRole::Seat);
        assert_eq!(classify("create:red_seat").role, BlockRole::Seat);
    }

    #[test]
    fn rocket_support_hardware_has_distinct_mass_and_drag_profiles() {
        assert_eq!(classify("create_quantum:fuel_manifold").mass_kg, 80.);
        assert_eq!(
            classify("create_quantum:reaction_control_unit").mass_kg,
            70.
        );
        assert!(
            classify("create_quantum:thermal_radiator").drag_area
                > classify("create_quantum:navigation_beacon").drag_area
        );
        assert!(
            classify("create_quantum:landing_leg").drag_area
                > classify("create_quantum:fuel_manifold").drag_area
        );
    }
}
