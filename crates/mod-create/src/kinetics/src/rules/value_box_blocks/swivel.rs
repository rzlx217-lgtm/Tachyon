//! Simulated 1.3.3 scroll options, in `LockingSetting` order. The bearing's
//! `powered` bit reports the lock, independent of the rear shaft's power.
use super::{Behaviour, BoxDef, Kind, Slot, always};

pub const BLOCK: &str = "simulated:swivel_bearing";
pub const PROPERTY: &str = "locking";
pub const MODES: [&str; 4] = [
    "always_locked",
    "locked_default",
    "unlocked_default",
    "always_unlocked",
];

pub(super) static PANEL: [BoxDef; 1] = [BoxDef {
    net_id: 2,
    slot: Slot::Swivel,
    kind: Kind::Value {
        label: "tachyon_aeronautics.swivel.title",
        behaviour: Behaviour::Options {
            options: &[
                "tachyon_aeronautics.swivel.always_locked",
                "tachyon_aeronautics.swivel.locked_default",
                "tachyon_aeronautics.swivel.unlocked_default",
                "tachyon_aeronautics.swivel.always_unlocked",
            ],
        },
    },
    active: always,
}];

/// Older chunks and bases without a mode use the original unpowered lock.
pub fn locked(mode: Option<&str>, signal: bool) -> bool {
    match mode {
        Some("always_locked") => true,
        Some("unlocked_default") => signal,
        Some("always_unlocked") => false,
        _ => !signal,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Props, hit_box};
    use super::*;
    use crate::Dir;

    #[test]
    fn swivel_panel_sits_on_the_rear_band_of_each_lateral_face() {
        for facing in Dir::ALL {
            let get = |k: &str| (k == "facing").then(|| facing.name().to_owned());
            let p = Props::new(BLOCK, &get);
            for side in Dir::ALL {
                let slot = PANEL[0].slot;
                if side.axis() == facing.axis() {
                    assert!(!slot.exists(&p, side));
                    continue;
                }
                let mut hit = [0.5; 3];
                hit[side.axis().index()] = if side.sign() > 0 { 1.0 } else { 0.0 };
                let middle = hit;
                hit[facing.axis().index()] = if facing.sign() > 0 { 0.1875 } else { 0.8125 };
                assert!(
                    hit_box(BLOCK, &p, side, hit).is_some(),
                    "{facing:?} {side:?}"
                );
                assert!(hit_box(BLOCK, &p, side, middle).is_none());
                let corners = slot.pose(&p, side).unwrap().corners(0.5, 0.06);
                for point in corners {
                    let depth = point[side.axis().index()];
                    assert!(if side.sign() > 0 {
                        depth > 1.0
                    } else {
                        depth < 0.0
                    });
                    for axis in 0..3 {
                        if axis != side.axis().index() {
                            assert!((0.0..=1.0).contains(&point[axis]));
                        }
                    }
                }
            }
        }
    }
}
