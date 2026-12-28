//! Shared block-family and redstone rules for Simulated's player handles.

use crate::{BlockCell, mass::Machine};

/// The two metal handles and sixteen dye-coloured handle variants in Simulated.
pub const VARIANTS: [&str; 18] = [
    "copper_handle",
    "iron_handle",
    "black_handle",
    "blue_handle",
    "brown_handle",
    "cyan_handle",
    "gray_handle",
    "green_handle",
    "light_blue_handle",
    "light_gray_handle",
    "lime_handle",
    "magenta_handle",
    "orange_handle",
    "pink_handle",
    "purple_handle",
    "red_handle",
    "white_handle",
    "yellow_handle",
];

/// Whether an id is one of the 18 supported Simulated handle blocks.
pub fn is_handle(id: &str) -> bool {
    id.strip_prefix("simulated:")
        .is_some_and(|name| VARIANTS.contains(&name))
}

/// An occupied handle acts as a full-strength onboard redstone source.
pub const fn signal(occupied: bool) -> u8 {
    if occupied { 15 } else { 0 }
}

/// Project transient handle occupancy into the vessel's redstone network.
pub fn set_active(cell: &mut BlockCell, active: bool) {
    if is_handle(&cell.id)
        && let Some(machine) = cell.machine.as_deref_mut()
    {
        machine.signal = signal(active);
    }
}

/// Clear the transient output when rebuilding a handle from saved cargo.
pub fn project(machine: &mut Machine) {
    machine.signal = signal(false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Facing;

    #[test]
    fn all_eighteen_variants_share_the_same_handle_family() {
        assert_eq!(VARIANTS.len(), 18);
        for name in VARIANTS {
            assert!(is_handle(&format!("simulated:{name}")));
        }
        for id in [
            "simulated:purple_nameplate",
            "simulated:handle",
            "other:red_handle",
        ] {
            assert!(!is_handle(id));
        }
    }

    #[test]
    fn occupancy_projects_full_redstone_signal_only_while_gripped() {
        let mut cell = BlockCell::new([0; 3], "simulated:copper_handle", Facing::North);
        cell.machine = Some(Box::new(Machine::default()));
        set_active(&mut cell, false);
        assert_eq!(cell.machine.as_deref().map(|m| m.signal), Some(0));
        set_active(&mut cell, true);
        assert_eq!(cell.machine.as_deref().map(|m| m.signal), Some(15));
        set_active(&mut cell, false);
        assert_eq!(cell.machine.as_deref().map(|m| m.signal), Some(0));
    }
}
