//! Heated surfaces use the pack's original transparent partials over the cold
//! engine. Only the exhaust follows visualStrength. The lit hatch is immediate.
use super::{centered_transform, horizontal_rotation};
use crate::fx::engine::{Heat, is_engine};
use aeronautics_physics::{Facing, IDENTITY_QUAT, Pos, Quat, Vec3, math::quat_mul};
use mod_api::{ClientHost, LightCoords, ModelInstance, Overlay};
use std::collections::HashMap;

type Instances = HashMap<&'static str, Vec<ModelInstance>>;

macro_rules! parts {
    ($mode:literal) => {
        [
            concat!(
                "simulated:block/portable_engine/",
                $mode,
                "/exhaust_pipe_left"
            ),
            concat!(
                "simulated:block/portable_engine/",
                $mode,
                "/exhaust_pipe_right"
            ),
            concat!(
                "simulated:block/portable_engine/",
                $mode,
                "/exhaust_outlet_left"
            ),
            concat!(
                "simulated:block/portable_engine/",
                $mode,
                "/exhaust_outlet_right"
            ),
            concat!("simulated:block/portable_engine/", $mode, "/hatch_bottom"),
            concat!("simulated:block/portable_engine/", $mode, "/hatch_top"),
            concat!("simulated:block/portable_engine/", $mode, "/mouth"),
        ]
    };
}

const PARTS: [[&str; 7]; 2] = [parts!("heated"), parts!("superheated")];

pub(super) fn models() -> impl Iterator<Item = &'static str> {
    PARTS.into_iter().flatten()
}

pub(super) fn ground(host: &dyn ClientHost, heat: &HashMap<(u64, Pos), Heat>, out: &mut Instances) {
    if heat.is_empty() {
        return;
    }
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    for (&(grid, p), &frame) in heat {
        if grid != 0 || !level.block(host, p).is_some_and(is_engine) {
            continue;
        }
        let Some(facing) = level
            .block_property(host, p, "facing")
            .as_deref()
            .and_then(Facing::from_name)
        else {
            continue;
        };
        draw(
            out,
            frame,
            p.map(|n| f64::from(n) + 0.5),
            IDENTITY_QUAT,
            facing,
        );
    }
}

pub(super) fn draw(
    out: &mut Instances,
    frame: Heat,
    origin: Vec3,
    orientation: Quat,
    facing: Facing,
) {
    let parts = &PARTS[usize::from(frame.superheated)];
    let rotation = quat_mul(orientation, horizontal_rotation(facing));
    // The static mesh already includes the unlit surface at exactly this depth.
    let transform = centered_transform(rotation, 1.002);
    let pipes = (frame.strength * 255.) as u32;
    for (index, &name) in parts.iter().enumerate() {
        let alpha = if index < 4 {
            pipes
        } else if frame.lit {
            255
        } else {
            0
        };
        if alpha == 0 {
            continue;
        }
        out.entry(name).or_default().push(ModelInstance::new(
            origin,
            transform,
            (alpha << 24) | 0x00ff_ffff,
            LightCoords::FULL_BRIGHT,
            Overlay::NONE,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_banked_superheated_engine_has_seven_full_bright_surfaces_and_only_four_when_cooling() {
        let mut out = Instances::new();
        let frame = Heat {
            lit: true,
            superheated: true,
            strength: 0.5,
        };
        let bank = aeronautics_physics::quat_from_euler(0., 0., std::f64::consts::FRAC_PI_2);
        let at = [7., 62., 5.];
        draw(&mut out, frame, at, bank, Facing::East);
        assert_eq!(out.len(), 7);
        let hatch = out["simulated:block/portable_engine/superheated/hatch_top"][0];
        assert_eq!(hatch.origin, at);
        assert_eq!(hatch.light, LightCoords::FULL_BRIGHT);
        assert_eq!(hatch.tint, 0xffff_ffff);
        assert!((hatch.transform[6] + 1.002).abs() < 1e-5);
        assert_eq!(
            out["simulated:block/portable_engine/superheated/exhaust_outlet_left"][0].tint,
            0x7fff_ffff
        );
        out.clear();
        draw(
            &mut out,
            Heat {
                lit: false,
                superheated: false,
                ..frame
            },
            at,
            IDENTITY_QUAT,
            Facing::North,
        );
        assert_eq!(out.len(), 4);
        assert!(out.keys().all(|name| name.contains("/heated/exhaust_")));
    }
}
