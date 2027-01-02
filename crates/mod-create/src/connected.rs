//! Create: Connected beside Create: an optional add-on with its own namespace. Tachyon installs
//! this entry only when the player's imported `create_connected` package is there; its blocks
//! then use Create's Parts, and so the hooks of `machines/connected.rs` and its neighbours.
//! Without it none of these ids is registered.

use crate::machines::connected as blocks;
use crate::{compat, parts};

/// The package version the importer and these hooks are written for.
pub const CONNECTED_BUILT: mod_api::__private::native::BuiltMod =
    mod_api::__private::native::BuiltMod {
        id: "create_connected",
        version: "1.3.4",
        side: mod_api::Side::Both,
    };

const ENCASED_CHAIN_COGWHEEL: &str = "create_connected:encased_chain_cogwheel";

/// Every block of the add-on that has hooks; each has a block entity.
pub(crate) const BLOCKS: [&str; 16] = [
    blocks::PARALLEL,
    blocks::SIX_WAY,
    blocks::BRASS,
    blocks::INVERTED_CLUTCH,
    blocks::INVERTED_GEARSHIFT,
    blocks::FREEWHEEL,
    blocks::CENTRIFUGAL,
    blocks::OVERSTRESS,
    blocks::SHEAR_PIN,
    blocks::BRAKE,
    ENCASED_CHAIN_COGWHEEL,
    blocks::CROSS,
    "create_connected:andesite_encased_cross_connector",
    "create_connected:brass_encased_cross_connector",
    blocks::CRANK_WHEEL,
    blocks::LARGE_CRANK_WHEEL,
];

pub fn connected_entry() -> mod_api::ModEntry {
    mod_api::ModEntry::new(CONNECTED_BUILT.id, hooks())
}

#[derive(Default)]
struct Connected;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Connected {
    fn register(&self, r: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        // Create's hooks ask for the add-on's partial models only once it is there.
        blocks::INSTALLED.store(true, std::sync::atomic::Ordering::Relaxed);
        for full in BLOCKS {
            let key = r.block_key(full);
            r.block_part(key, parts::CreateBlock { id: full });
            let kind = r.block_entity_type(full).blocks(&[full]).build();
            r.block_entity_part(&kind, parts::CreateEntity { id: full })
                .expect("a native block entity type");
        }
        for (full, _) in blocks::VERTICAL {
            let key = r.item_key(full);
            compat::events::note_item(key, full);
            r.item_part(key, parts::CreateItem { id: full });
        }
    }
}
