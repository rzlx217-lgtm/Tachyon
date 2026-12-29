//! Create: Quantum Voyages. Native hooks shared by Tachyon's desktop and Android launchers.
#![forbid(unsafe_code)]

mod machines;
mod sky;
mod space;
mod travel;

use mod_api::{
    __private::native::BuiltMod, Flow, Hooks, HostSide, ModEntry, Registrar, RegistrationContext,
    RightClickItemEvent, Side,
};

pub const ID: &str = "create_quantum";

fn text(key: &str) -> mod_api::Text {
    mod_api::Text::translate(key, vec![])
}

fn number(n: i32) -> mod_api::Text {
    mod_api::Text::literal(n.to_string())
}

#[derive(Debug, PartialEq, Eq)]
enum Failure {
    Unavailable,
    Message(&'static str),
    Low { available: i32, required: i32 },
}

impl Failure {
    fn render(self) -> mod_api::Text {
        match self {
            Self::Unavailable => text("create_quantum.failed"),
            Self::Message(key) => text(key),
            Self::Low {
                available,
                required,
            } => mod_api::Text::translate(
                "create_quantum.low",
                vec![number(available), number(required)],
            ),
        }
    }
}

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

    fn render_level_stage(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::RenderLevelStageEvent<'_>,
    ) {
        sky::draw(host, event);
    }

    fn player_changed_dimension(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::PlayerChangedDimensionEvent<'_>,
    ) {
        travel::arrived(host, event);
    }

    fn player_logged_in(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::PlayerLoggedInEvent<'_>,
    ) {
        travel::gravity(host, event.player);
    }

    fn player_respawned(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::PlayerRespawnedEvent<'_>,
    ) {
        travel::gravity(host, event.player);
    }
}
