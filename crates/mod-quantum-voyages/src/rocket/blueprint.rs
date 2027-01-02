//! Flight hardware and envelope. Airframes are discovered in the world.
pub type Pos = [i32; 3];
pub const COMPUTER: &str = "create_quantum:flight_computer";
pub const SEAT: &str = "create_quantum:crew_seat";
pub const HEAVY: &str = "create_quantum:heavy_thruster";
pub const BELL: &str = "create_quantum:engine_bell";
pub const FUEL_MANIFOLD: &str = "create_quantum:fuel_manifold";
pub const RCS: &str = "create_quantum:reaction_control_unit";
pub const LANDING_LEG: &str = "create_quantum:landing_leg";
pub const RADIATOR: &str = "create_quantum:thermal_radiator";
pub const BEACON: &str = "create_quantum:navigation_beacon";
pub fn engine(id: &str) -> bool {
    matches!(id, super::ENGINE | HEAVY)
}
pub const HATCH: &str = "create_quantum:boarding_hatch";
pub const CHAMBER: &str = "create_quantum:pressure_chamber";
pub const PANEL: &str = "create_quantum:hull_panel";
pub const SLOPE: &str = "create_quantum:rocket_fairing";
pub const BLACK: &str = "create_quantum:heat_shield";
pub const FRAME: &str = "create_quantum:thrust_frame";
pub const GLASS: &str = "create_quantum:cabin_glass";
pub const JOINT: &str = "create_quantum:booster_clamp";
pub const INTERSTAGE: &str = "create_quantum:interstage";
pub const RACK: &str = "create_quantum:payload_rack";
pub fn payload(id: &str) -> bool {
    id.strip_prefix("minecraft:")
        .is_some_and(|s| s == "shulker_box" || s.ends_with("_shulker_box"))
}
pub const RADIUS: i32 = 7;
/// The tallest allowed nose can sit 43 blocks above the cockpit in orbit.
/// Retain two empty sections above the old sky limit, keeping ground at Y=64.
pub const SPACE_HEIGHT: i32 = 192;
pub const ORBIT: &str = "create_quantum:orbit";
pub const DOCK: Pos = [8, 64, 8];
pub const PARK: Pos = [8, 128, 8];
pub const BERTH: Pos = [8, 64, -24];
pub const CLIMB: i32 = 144;
// Existing Moon and Belt saves have a 192-block world height.
pub const VACUUM_CLIMB: i32 = 64;
pub const DESCENT: i32 = 28;
pub const START_DELAY: u16 = 160;

/// Blocks that carry fuel between the tanks and the pressure chambers.
pub fn feeds(id: &str) -> bool {
    matches!(id, CHAMBER | FRAME | JOINT | FUEL_MANIFOLD | super::TANK)
}

/// Fastest soft contact in metres per second. Up to four legs absorb more.
pub fn touchdown_limit(legs: usize) -> f64 {
    3. + 0.75 * legs.min(4) as f64
}

pub fn structural(id: &str) -> bool {
    matches!(
        id,
        PANEL
            | SLOPE
            | BLACK
            | FRAME
            | GLASS
            | JOINT
            | CHAMBER
            | COMPUTER
            | HATCH
            | SEAT
            | HEAVY
            | BELL
            | FUEL_MANIFOLD
            | RCS
            | LANDING_LEG
            | RADIATOR
            | BEACON
            | INTERSTAGE
            | RACK
    )
}

/// Passive building materials travel when the Aeronautics scanner reached
/// them through glue. They never auto-latch to the rocket or to the pad.
/// Only inert, full blocks are allowed across dimension boundaries.
pub fn cladding(id: &str) -> bool {
    match id.split_once(':') {
        Some(("create", name)) => matches!(
            name,
            "andesite_casing"
                | "brass_casing"
                | "copper_casing"
                | "railway_casing"
                | "industrial_iron_block"
                | "brass_block"
                | "zinc_block"
                | "framed_glass"
                | "horizontal_framed_glass"
                | "vertical_framed_glass"
        ),
        Some(("minecraft", name)) => {
            matches!(
                name,
                "stone"
                    | "smooth_stone"
                    | "polished_andesite"
                    | "polished_blackstone"
                    | "polished_basalt"
                    | "smooth_basalt"
                    | "blackstone"
                    | "stone_bricks"
                    | "deepslate_tiles"
                    | "deepslate_bricks"
                    | "polished_deepslate"
                    | "glass"
                    | "tinted_glass"
                    | "sea_lantern"
                    | "iron_block"
                    | "quartz_block"
                    | "smooth_quartz"
                    | "quartz_pillar"
                    | "quartz_bricks"
                    | "calcite"
                    | "terracotta"
                    | "copper_block"
                    | "waxed_copper_block"
                    | "exposed_copper"
                    | "weathered_copper"
                    | "oxidized_copper"
                    | "waxed_exposed_copper"
                    | "waxed_weathered_copper"
                    | "waxed_oxidized_copper"
                    | "cut_copper"
            ) || [
                "_stained_glass",
                "_concrete",
                "_terracotta",
                "_planks",
                "_wool",
                "_cut_copper",
            ]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        }
        _ => false,
    }
}

pub fn at(pad: Pos, local: Pos) -> Pos {
    [0, 1, 2].map(|i| pad[i] + local[i])
}

pub fn base(pos: Pos, offset: Pos) -> Pos {
    [0, 1, 2].map(|i| pos[i] - offset[i])
}
