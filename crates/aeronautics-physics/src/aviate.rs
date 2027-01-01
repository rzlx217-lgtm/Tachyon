//! Create: Aviate 0.1.0-beta. Resolve the pack's Sable mass selectors before
//! applying Tachyon's fallback material heuristics. All names here are paths
//! inside create_aviate, never suffix matches against other mods.
use crate::catalog::{BlockMass, BlockRole, DEFAULT_BLOCK_MASS_KG};
use create_kinetics::belt::DYE_COLORS;

pub const MOTOR: &str = "create_aviate:redstone_motor";
pub const ENGINES: [&str; 7] = [
    "create_aviate:inline_engine",
    "create_aviate:a_bank_engine",
    "create_aviate:v_bank_engine",
    "create_aviate:boxer_engine",
    "create_aviate:radial_engine",
    "create_aviate:rotary_engine",
    "create_aviate:large_radial_engine",
];

/// Each row lists valid total cylinder counts from the engine model catalogue.
pub fn cylinders(id: &str) -> Option<&'static [u8]> {
    Some(match id.strip_prefix("create_aviate:")? {
        "inline_engine" => &[4, 6, 8],
        "a_bank_engine" | "v_bank_engine" => &[6, 12, 18],
        "boxer_engine" => &[2, 4, 6],
        "radial_engine" => &[3, 5, 7, 9, 10, 14, 15, 18, 21, 27, 28],
        "rotary_engine" => &[3, 5, 7, 9, 10, 14, 15, 18, 21, 27],
        "large_radial_engine" => &[5, 7, 9, 10, 14, 15, 18, 20, 21, 27, 28, 36],
        _ => return None,
    })
}

pub fn engine_rpm(signal: u8) -> i32 {
    [
        0, 16, 32, 48, 64, 80, 96, 112, 128, 148, 164, 184, 200, 220, 236, 256,
    ][usize::from(signal.min(15))]
}

pub fn engine_node(
    facing: create_kinetics::Dir,
    rpm: i32,
    cylinders: u8,
    power: f32,
) -> create_kinetics::Node {
    use create_kinetics::{Kind, Node, generators};
    let n = f32::from(cylinders);
    let rpm = rpm.clamp(-256, 256);
    let capacity = if rpm == 0 {
        0.
    } else {
        (128. * n + 5.5 * n * n) * 96. / rpm.unsigned_abs() as f32
    };
    Node {
        generated: generators::motor_speed(rpm, facing),
        capacity: capacity * power.clamp(0., 1.),
        ..Node::passive(Kind::Motor(facing))
    }
}
pub const HUB: &str = "create_aviate:propeller_mount";
pub const LARGE_HUB: &str = "create_aviate:large_propeller_hub";

pub fn hub_limit(id: &str) -> Option<usize> {
    match id {
        HUB => Some(5),
        LARGE_HUB => Some(8),
        _ => None,
    }
}

/// The source curve has 16 entries. A shortened saved curve has zeroes in
/// missing positions, while a new motor starts with eight RPM per level.
pub fn motor_curve(saved: Option<&[i32]>) -> [u8; 16] {
    std::array::from_fn(|i| {
        saved.map_or(i as u8 * 8, |v| {
            v.get(i).copied().unwrap_or(0).clamp(0, 128) as u8
        })
    })
}

pub fn blade_units(id: &str, size: &str) -> Option<u8> {
    let name = id.strip_prefix("create_aviate:")?;
    let base = match name {
        "wooden_propeller_blade" => 1,
        "reinforced_propeller_blade" => 2,
        n if n
            .strip_suffix("_reinforced_propeller_blade")
            .is_some_and(|d| DYE_COLORS.contains(&d)) =>
        {
            2
        }
        _ => return None,
    };
    Some(
        base + match size {
            "small" => 0,
            "medium" => 1,
            "large" => 2,
            _ => return None,
        },
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BladeLayout {
    pub sizes: [u8; 16],
    pub rear: u8,
    pub pitch: i8,
}

/// Aggregated coefficients at a fixed blade pitch. Cargo owns the actual
/// item stacks. Empty or detached slots contribute neither drag nor stress.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rotor {
    pub layout: BladeLayout,
    pub thrust_per_rpm: f64,
    pub drag: f64,
    pub stress: f32,
}

impl Rotor {
    pub fn from_blades(sizes: &[u8], pitch: i32) -> Self {
        let angle = f64::from(pitch.clamp(-90, 90));
        let ratio = angle.abs() / 90.;
        let thrust = if angle.abs() == 90. {
            0.
        } else {
            (2. * angle).to_radians().sin() / 256.
        };
        let drag = ((52. * ratio - 42.) * ratio + 10.).max(0.);
        let mut rotor = Self::default();
        if !sizes.is_empty() {
            rotor.layout.pitch = angle as i8;
            rotor.layout.rear = sizes.len().min(8) as u8;
            for (dst, size) in rotor.layout.sizes.iter_mut().zip(sizes) {
                *dst = (*size).min(4);
            }
        }
        for &size in sizes.iter().take(16).filter(|&&size| size > 0) {
            let index = usize::from(size.min(4) - 1);
            let peak = [200., 400., 550., 600.][index];
            rotor.thrust_per_rpm += peak * thrust;
            rotor.drag += drag * peak / 200.;
            rotor.stress += ((32u32 << index) as f64 * (0.4 + 0.6 * ratio)) as f32;
        }
        rotor
    }
}

pub(crate) fn paper(name: &str) -> bool {
    name == "paper_envelope"
        || name
            .strip_suffix("_paper_envelope")
            .is_some_and(|d| DYE_COLORS.contains(&d))
}

fn catwalk(name: &str) -> bool {
    name == "catwalk"
        || name.strip_suffix("_catwalk").is_some_and(|d| {
            DYE_COLORS.contains(&d)
                || matches!(
                    d,
                    "maroon"
                        | "rose"
                        | "coral"
                        | "indigo"
                        | "navy"
                        | "slate"
                        | "olive"
                        | "amber"
                        | "beige"
                        | "teal"
                        | "mint"
                        | "aqua"
                        | "verdant"
                        | "forest"
                        | "ginger"
                        | "tan"
                )
        })
}

pub(crate) fn wing(name: &str) -> bool {
    matches!(
        name,
        "reinforced_wing" | "copycat_reinforced_wing" | "symmetric_wing" | "copycat_symmetric_wing"
    )
}

pub(crate) fn symmetric(id: &str) -> bool {
    matches!(
        id,
        "create_aviate:symmetric_wing" | "create_aviate:copycat_symmetric_wing"
    )
}

/// One Sable mass unit is one ordinary hull block. Aerodynamic areas use the
/// same calibration as other Tachyon surfaces, independent of mass.
pub(crate) fn properties(name: &str) -> Option<BlockMass> {
    let (units, role, drag_area) = match name {
        n if wing(n) => (0.25, BlockRole::Sail, 1.4),
        "pilot_seat" => (0.3, BlockRole::Seat, 0.4),
        "propeller_mount" => (0.4, BlockRole::Propeller, 0.5),
        "large_propeller_hub" => (0.6, BlockRole::Propeller, 0.5),
        n => (
            match n {
                "parachute_canopy" => 0.02,
                "wire_hook" => 0.05,
                "beacon_light" | "skywriter_nozzle" | "strut_mount" | "tailskid"
                | "tiny_cable_spool" => 0.1,
                n if catwalk(n) => 0.15,
                "airframe_structure"
                | "cable_bearing"
                | "cable_spool"
                | "cargo_parachute"
                | "simulated_cable_bearing"
                | "skywriter"
                | "tailwheel" => 0.2,
                "steerable_tailwheel" => 0.25,
                "flat_control_panel" | "fuel_drum" | "landing_gear_wheel" | "redstone_motor"
                | "tanker_saddle" => 0.3,
                "big_tailwheel" => 0.35,
                "radiator" | "tanker_shell" => 0.4,
                "aircraft_machine_gun" => 0.5,
                "landing_gear" | "wing_radiator" => 0.6,
                "rotary_engine" | "tanker" => 1.,
                "radial_engine" => 1.5,
                "boxer_engine" => 2.,
                "turboprop_engine" => 2.5,
                "inline_engine" => 3.,
                "a_bank_engine" | "v_bank_engine" => 4.5,
                "large_radial_engine" => 7.,
                _ => return None,
            },
            BlockRole::Hull,
            0.85,
        ),
    };
    Some(BlockMass {
        mass_kg: units * DEFAULT_BLOCK_MASS_KG,
        drag_area,
        buoyant_lift_n: 0.,
        role,
    })
}

#[cfg(test)]
mod tests {
    use super::{HUB, MOTOR, Rotor, blade_units, motor_curve};
    use crate::mass::Machine;

    #[test]
    fn each_size_has_signed_thrust_even_drag_and_pitch_dependent_load() {
        for (size, peak) in [(1, 200.), (2, 400.), (3, 550.), (4, 600.)] {
            let forward = Rotor::from_blades(&[size], 45);
            let reverse = Rotor::from_blades(&[size], -45);
            assert_eq!(forward.thrust_per_rpm * 256., peak);
            assert_eq!(forward.thrust_per_rpm, -reverse.thrust_per_rpm);
            assert_eq!(forward.stress, reverse.stress);
            assert_eq!(forward.drag, reverse.drag);
            assert_eq!(forward.drag, 2. * peak / 200.);
            assert!(forward.stress > Rotor::from_blades(&[size], 0).stress);
            assert_eq!(Rotor::from_blades(&[size], 100).thrust_per_rpm, 0.);
        }
        assert_eq!(
            blade_units("create_aviate:cyan_reinforced_propeller_blade", "large"),
            Some(4)
        );
        assert_eq!(
            blade_units("create_aviate:wooden_propeller_blade", "small"),
            Some(1)
        );
        assert_eq!(blade_units("other:wooden_propeller_blade", "small"), None);
        assert_eq!(motor_curve(None)[15], 120);
        assert_eq!(&motor_curve(Some(&[-1, 175, 7]))[..4], &[0, 128, 7, 0]);
    }

    #[test]
    fn a_hub_requires_both_a_connected_source_and_installed_blades() {
        let mut blocks = [
            BlockCell::new([0; 3], MOTOR, Facing::East),
            BlockCell::new([1, 0, 0], HUB, Facing::East),
            BlockCell::new([0, 1, 0], "minecraft:redstone_block", Facing::Up),
        ];
        let fly = |cells: &[BlockCell]| {
            step_aero(
                64.,
                [0.; 3],
                IDENTITY_QUAT,
                [0.; 3],
                &compute_mass_properties(cells),
                cells,
                PilotInput {
                    throttle: 1.,
                    ..Default::default()
                },
            )
        };
        assert_eq!(fly(&blocks).total_thrust_n, 0.);
        blocks[1].machine = Some(Box::new(Machine {
            rotor: Some(Rotor::from_blades(&[1, 1], 45)),
            ..Default::default()
        }));
        assert_eq!(fly(&blocks[1..2]).total_thrust_n, 0.);
        assert_eq!(fly(&blocks[..2]).total_thrust_n, 0.);
        assert_eq!(
            crate::evaluate_onboard(&blocks, 64., 0.)
                .drives
                .get(&[1, 0, 0]),
            Some(&120.)
        );
        let forward = fly(&blocks);
        assert!(forward.force_world[0] > 0.);
        blocks[1].machine.as_mut().unwrap().rotor = Some(Rotor::from_blades(&[1, 1], -45));
        assert_eq!(fly(&blocks).force_world[0], -forward.force_world[0]);
        blocks[0].facing = Facing::West;
        assert_eq!(fly(&blocks).total_thrust_n, 0.);
    }
    use super::DYE_COLORS;
    use crate::{
        BlockCell, BlockRole, Facing, IDENTITY_QUAT, PilotInput, classify, compute_mass_properties,
        detect_balloons, is_seat, step_aero,
    };

    #[test]
    fn mass_rules_preserve_the_center_of_a_light_part_and_an_offset_engine() {
        let hook = BlockCell::new([5, 3, -7], "create_aviate:wire_hook", Facing::Up);
        assert_eq!(
            compute_mass_properties(&[hook]).center_of_mass,
            [5.5, 3.5, -6.5]
        );
        let parts = [
            BlockCell::new([0; 3], "create_aviate:pilot_seat", Facing::North),
            BlockCell::new([6, 0, 0], "create_aviate:radial_engine", Facing::North),
        ];
        let props = compute_mass_properties(&parts);
        assert_eq!(props.total_mass, 144.);
        assert_eq!(props.center_of_mass, [5.5, 0.5, 0.5]);
        assert!(is_seat(&parts[0].id));
        assert!(!is_seat("other:pilot_seat"));
        assert_eq!(classify("create_aviate:maroon_catwalk").mass_kg, 12.);
        assert_eq!(classify("create_aviate:fake_catwalk").mass_kg, 80.);
    }

    #[test]
    fn paper_skin_closes_a_pocket_with_or_without_dye() {
        let mut blocks = vec![BlockCell::new(
            [0; 3],
            "aeronautics:adjustable_burner",
            Facing::Up,
        )];
        for p in [[0, 2, 0], [1, 1, 0], [-1, 1, 0], [0, 1, 1], [0, 1, -1]] {
            blocks.push(BlockCell::new(
                p,
                "create_aviate:paper_envelope",
                Facing::Up,
            ));
        }
        assert_eq!(detect_balloons(&blocks)[0].volume, 1);
        for dye in DYE_COLORS {
            blocks[1].id = format!("create_aviate:{dye}_paper_envelope");
            assert_eq!(detect_balloons(&blocks)[0].volume, 1);
        }
        blocks[1].id = "create_aviate:fake_paper_envelope".into();
        assert!(detect_balloons(&blocks).is_empty());
    }

    #[test]
    fn symmetric_wings_resist_crossflow_without_camber_and_copycats_match() {
        for prefix in ["", "copycat_"] {
            for kind in ["symmetric", "reinforced"] {
                let id = format!("create_aviate:{prefix}{kind}_wing");
                assert_eq!(classify(&id).role, BlockRole::Sail);
                let parts = [BlockCell::new([0; 3], id, Facing::Up)];
                let mass = compute_mass_properties(&parts);
                assert_eq!(mass.total_mass, 20.);
                let fly = |velocity| {
                    step_aero(
                        64.,
                        velocity,
                        IDENTITY_QUAT,
                        [0.; 3],
                        &mass,
                        &parts,
                        PilotInput::default(),
                    )
                };
                assert!(fly([0., 3., 0.]).force_world[1] < 0.);
                assert_eq!(fly([0., 0., -8.]).wing_lift_n > 0., kind == "reinforced");
            }
        }
    }
}
