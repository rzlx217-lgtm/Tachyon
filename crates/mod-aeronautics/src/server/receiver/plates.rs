//! A modulating receiver has two moving gold plates marking its configured
//! endpoints. Both travel along the outward normal, even on floor mounts.
use super::{Dir, RANGE_LIMIT, range};
use create_kinetics::rules::value_box::{horizontal_angle, vertical_angle};
use mod_api::{BlockEntitySubmitEvent, ClientHost, Identifier, ModelRef, StandaloneModelsEvent};
use std::sync::{Mutex, PoisonError};

const PLATE: &str = "simulated:block/modulating_linked_receiver/gold_plate";
static MODEL: Mutex<Option<ModelRef>> = Mutex::new(None);

pub(crate) fn register_models(event: &mut StandaloneModelsEvent<'_>) {
    if !event.models.iter().any(|model| model == PLATE) {
        event.models.push(PLATE.to_owned());
    }
}

pub(crate) fn on_models_baked(host: &dyn ClientHost) {
    let plate = Identifier::parse(PLATE)
        .ok()
        .and_then(|id| host.render_assets().model(&id).ok());
    *MODEL.lock().unwrap_or_else(PoisonError::into_inner) = plate;
}

// The scale is nonlinear. Distance 1 starts at the socket and 256 exhausts
// the 5.5-voxel slide. The two markers are half a voxel apart at equal ranges.
fn offset(range: i32, outer: bool) -> f32 {
    let steps = (range.clamp(1, RANGE_LIMIT) - 1) as f32;
    let slide = 5.5 * (steps * 275.) / (255. * (20. + steps));
    (slide + if outer { 0.5 } else { 0. }) / 16.
}

fn rotation(face: Dir) -> (f32, f32) {
    (
        horizontal_angle(face.opposite()) as f32,
        -90. - vertical_angle(face) as f32,
    )
}

fn pose(face: Dir, [min, max]: [i32; 2]) -> crate::net::PlatePose {
    let (yaw, pitch) = rotation(face);
    crate::net::PlatePose {
        model: PLATE,
        yaw,
        pitch,
        offsets: [offset(min, false), offset(max, true)]
            .map(|distance| face.normal().map(|n| n as f32 * distance)),
    }
}

impl crate::net::ReceiverVisual {
    pub fn plates(&self, face: aeronautics_physics::Facing) -> Option<crate::net::PlatePose> {
        Some(pose(Dir::from_name(face.as_str())?, self.range?))
    }
}

pub(super) fn draw(face: Dir, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(plate) = *MODEL.lock().unwrap_or_else(PoisonError::into_inner) else {
        return;
    };
    let pose = pose(face, range::read(&event.entity.nbt));
    for offset in pose.offsets {
        event.draw.push();
        event.draw.translate(offset);
        event.draw.rotate_about([0., 1., 0.], pose.yaw, [0.5; 3]);
        event.draw.rotate_about([1., 0., 0.], pose.pitch, [0.5; 3]);
        let _ = event.draw.model(plate, u32::MAX);
        event.draw.pop();
    }
}

#[test]
fn range_plates_slide_along_the_mount_normal_and_keep_a_half_voxel_gap() {
    use create_kinetics::{Axis, rules::value_box::rotate};
    for face in Dir::ALL {
        let (yaw, pitch) = rotation(face);
        let pitched = rotate([0., 1., 0.], f64::from(pitch), Axis::X);
        let normal = rotate(pitched, f64::from(yaw), Axis::Y);
        assert_eq!(normal.map(|n| n.round() as i32), face.normal());
    }
    assert_eq!(offset(1, false), 0.);
    assert_eq!(offset(256, true), 6. / 16.);
    assert!(offset(21, false) > 2.75 / 16.);
    for n in 1..=256 {
        let inner = offset(n, false);
        assert!((offset(n, true) - inner - 0.5 / 16.).abs() < 1e-6);
        if n > 1 {
            assert!(inner > offset(n - 1, false));
        }
    }
}
