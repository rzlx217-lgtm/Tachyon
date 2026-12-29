//! Create: Quantum Voyages. Native hooks shared by Tachyon's desktop and Android launchers.
#![forbid(unsafe_code)]

mod machines;
mod space;
mod travel;

use mod_api::{
    __private::native::BuiltMod, Flow, Hooks, HostSide, ModEntry, Registrar, RegistrationContext,
    RightClickItemEvent, Side,
};

pub const ID: &str = "create_quantum";
pub const BUILT: BuiltMod = BuiltMod {
    id: ID,
    version: env!("CARGO_PKG_VERSION"),
    side: Side::Both,
};

pub fn entry() -> ModEntry {
    ModEntry::new(ID, hooks())
}

#[derive(Default)]
struct Voyages;

#[mod_api::horizon_mod]
impl Hooks for Voyages {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        machines::register(r);
        space::register(r);
        travel::register(r);
    }

    fn right_click_item(&self, host: HostSide<'_>, event: &mut RightClickItemEvent<'_>) -> Flow {
        travel::use_chart(host, event)
    }

    fn player_changed_dimension(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::PlayerChangedDimensionEvent<'_>,
    ) {
        travel::arrived(host, event);
    }
}
