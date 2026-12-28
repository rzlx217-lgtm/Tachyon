//! Gimbal output follows local gravity. A landed sensor keeps the last saved readings.
use super::{CargoBlock, CreateState, RigidContraption, Text, sublevel::number};
use aeronautics_physics::{
    mass::Machine,
    math::{Quat, quat_rotate_inv},
};
use create_kinetics::{Axis, Dir};
use mod_api::{Compound, Tag};

pub(crate) const BLOCK: &str = "simulated:gimbal_sensor";
const PRIMARY: &str = "ScrollValue1";
const SECONDARY: &str = "ScrollValue2";
const DEFAULT_LIMIT: i32 = 45;

pub(crate) fn new_data() -> Compound {
    let mut data = Compound::from([
        (PRIMARY.into(), Tag::Int(DEFAULT_LIMIT)),
        (SECONDARY.into(), Tag::Int(DEFAULT_LIMIT)),
    ]);
    store(&mut data, [0.; 2], [0; 6]);
    data
}

// The setting on a side adjusts the pair of outputs perpendicular to that side.
pub(crate) fn uses_primary(axis: Axis, side: Dir) -> bool {
    side.axis() != Axis::Y && side.axis() != axis
}

fn setting_key(axis: Axis, side: Dir) -> &'static str {
    if uses_primary(axis, side) {
        PRIMARY
    } else {
        SECONDARY
    }
}

fn limit(data: &Compound, key: &str) -> i32 {
    number(data, key).unwrap_or(DEFAULT_LIMIT).clamp(-90, 90)
}

pub(crate) fn setting(data: &Compound, axis: Axis, side: Dir) -> i32 {
    limit(data, setting_key(axis, side))
}

pub(crate) fn configure(data: &mut Compound, axis: Axis, side: Dir, degrees: i32) -> bool {
    let degrees = degrees.clamp(-90, 90);
    let key = setting_key(axis, side);
    if limit(data, key) == degrees {
        return false;
    }
    data.insert(key.into(), Tag::Int(degrees));
    true
}

/// `face` points away from the sensor, toward the consumer.
pub(crate) fn signal(data: &Compound, face: Dir) -> u8 {
    let Some(Tag::Compound(powers)) = data.get(&"Powers".into()) else {
        return 0;
    };
    number(powers, face.name()).unwrap_or(0).clamp(0, 15) as u8
}

pub(super) fn project(machine: &mut Machine, data: &Compound) {
    machine.face_power = Some(Dir::ALL.map(|face| signal(data, face)));
    machine.target = Some(limit(data, PRIMARY));
    machine.modifier = limit(data, SECONDARY);
}

fn tilt(orientation: Quat) -> [f64; 2] {
    let [x, y, z] = quat_rotate_inv(orientation, [0., -1., 0.]);
    // Suppress the discontinuity near 180 degrees on each inverted axis independently.
    [z, x].map(|lateral| {
        if y < 0. || lateral * lateral > 0.001 {
            lateral.atan2(-y)
        } else {
            0.
        }
    })
}

fn strength(angle: f64, degrees: i32) -> u8 {
    if degrees == 0 {
        return 0;
    }
    let scale = f64::from(degrees).to_radians();
    (14.5 * angle / scale + 0.5).clamp(0., 15.) as u8
}

fn measure(data: &Compound, axis: Axis, [x_angle, z_angle]: [f64; 2]) -> [u8; 6] {
    let primary = limit(data, PRIMARY);
    let secondary = limit(data, SECONDARY);
    Dir::ALL.map(|face| {
        let angle = match face.axis() {
            Axis::Y => return signal(data, face),
            Axis::X => z_angle,
            Axis::Z => x_angle,
        };
        let limit = if face.axis() == axis {
            primary
        } else {
            secondary
        };
        strength(angle * f64::from(face.sign()), limit)
    })
}

fn store(data: &mut Compound, [x_angle, z_angle]: [f64; 2], powers: [u8; 6]) {
    data.insert("x_angle".into(), Tag::Double(x_angle.to_bits()));
    // The 1.3.3 writer uses the doubled z spelling for the saved Z angle.
    data.insert("zz_angle".into(), Tag::Double(z_angle.to_bits()));
    let mut saved = match data.remove(&"Powers".into()) {
        Some(Tag::Compound(powers)) => powers,
        _ => Compound::new(),
    };
    for (face, power) in Dir::ALL.into_iter().zip(powers) {
        saved.insert(face.name().into(), Tag::Int(i32::from(power)));
    }
    data.insert("Powers".into(), Tag::Compound(saved));
}

pub(super) fn tick(
    body: &RigidContraption,
    mut cargo: CargoBlock,
) -> Result<Option<CargoBlock>, Text> {
    let state = CreateState::parse(&cargo.state);
    let axis = state
        .get("axis")
        .and_then(Axis::from_name)
        .unwrap_or(Axis::X);
    let previous = cargo.data()?;
    let mut data = previous.clone().unwrap_or_else(new_data);
    let angles = tilt(body.orientation);
    let powers = measure(&data, axis, angles);
    store(&mut data, angles, powers);
    if previous.as_ref() == Some(&data) {
        return Ok(None);
    }
    cargo.replace_data(&data)?;
    Ok(Some(cargo))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aeronautics_physics::{BlockCell, Facing, math::quat_from_euler};

    #[test]
    fn level_yaw_and_inverted_dead_zone_do_not_drive_spurious_outputs() {
        for orientation in [
            quat_from_euler(1.5, 0., 0.),
            quat_from_euler(0., 179_f64.to_radians(), 0.),
            quat_from_euler(0., 0., -179_f64.to_radians()),
        ] {
            assert_eq!(tilt(orientation), [0., 0.]);
            assert_eq!(measure(&new_data(), Axis::X, tilt(orientation)), [0; 6]);
        }
        let [x, z] = tilt(quat_from_euler(0., 178_f64.to_radians(), 0.));
        assert!(x > 3.);
        assert_eq!(z, 0.);
    }

    #[test]
    fn pitch_and_roll_power_independent_faces_without_a_yaw_bias() {
        let d = 30_f64.to_radians();
        for (pitch, roll, face) in [
            (d, 0., Dir::South),
            (-d, 0., Dir::North),
            (0., d, Dir::West),
            (0., -d, Dir::East),
        ] {
            for yaw in [0., 1.5, -2.] {
                let mut expected = [0; 6];
                expected[face as usize] = 10;
                let angles = tilt(quat_from_euler(yaw, pitch, roll));
                assert_eq!(measure(&new_data(), Axis::Z, angles), expected);
            }
        }
    }

    #[test]
    fn signed_thresholds_reverse_disable_and_saturate_independently() {
        assert_eq!(strength(1_f64.to_radians(), 45), 0);
        assert_eq!(strength(2_f64.to_radians(), 45), 1);
        assert_eq!(strength(45_f64.to_radians(), 45), 15);
        assert_eq!(strength(130_f64.to_radians(), 45), 15);
        let mut data = new_data();
        let angles = [30_f64.to_radians(); 2];
        assert_eq!(setting(&data, Axis::X, Dir::North), 45);
        assert!(configure(&mut data, Axis::X, Dir::North, -120));
        assert!(!configure(&mut data, Axis::X, Dir::South, -90));
        assert_eq!(setting(&data, Axis::X, Dir::South), -90);
        assert_eq!(setting(&data, Axis::X, Dir::West), 45);
        assert_eq!(measure(&data, Axis::X, angles), [0, 0, 0, 10, 5, 0]);
        assert!(configure(&mut data, Axis::X, Dir::East, 0));
        assert_eq!(measure(&data, Axis::X, angles), [0, 0, 0, 0, 5, 0]);
        assert_eq!(measure(&data, Axis::Z, angles), [0, 0, 5, 0, 0, 0]);
    }

    #[test]
    fn axis_side_mapping_selects_and_saves_the_two_independent_limits() {
        let mut data = new_data();
        assert!(uses_primary(Axis::X, Dir::North));
        assert!(!uses_primary(Axis::X, Dir::East));
        assert!(configure(&mut data, Axis::X, Dir::North, -30));
        assert!(configure(&mut data, Axis::X, Dir::East, 75));
        assert_eq!(setting(&data, Axis::X, Dir::South), -30);
        assert_eq!(setting(&data, Axis::X, Dir::West), 75);
        let mut machine = Machine::default();
        project(&mut machine, &data);
        assert_eq!(machine.target, Some(-30));
        assert_eq!(machine.modifier, 75);
    }

    #[test]
    fn vessel_reading_roundtrips_as_ground_power_without_erasing_custom_data() {
        let cell = BlockCell::new([0; 3], BLOCK, Facing::North);
        let mut body = RigidContraption::from_blocks(1, [0.; 3], vec![cell]);
        body.orientation = quat_from_euler(0., 30_f64.to_radians(), 0.);
        let mut cargo: CargoBlock =
            serde_json::from_str(r#"{"state":"simulated:gimbal_sensor[axis=z]","nbt":null}"#)
                .unwrap();
        let mut data = new_data();
        data.insert("Custom".into(), Tag::Int(77));
        configure(&mut data, Axis::Z, Dir::East, -90);
        cargo.replace_data(&data).unwrap();
        let update = tick(&body, cargo).unwrap().unwrap();
        assert!(tick(&body, update.clone()).unwrap().is_none());
        let saved = update.data().unwrap().unwrap();
        assert_eq!(number(&saved, "Custom"), Some(77));
        assert_eq!(signal(&saved, Dir::North), 5);
        assert_eq!(signal(&saved, Dir::South), 0);
        assert_eq!(setting(&saved, Axis::Z, Dir::West), -90);
        assert!(matches!(
            saved.get(&"zz_angle".into()),
            Some(Tag::Double(_))
        ));
        let mut machine = Machine::default();
        project(&mut machine, &saved);
        assert_eq!(machine.face_power, Some([0, 0, 5, 0, 0, 0]));
    }
}
