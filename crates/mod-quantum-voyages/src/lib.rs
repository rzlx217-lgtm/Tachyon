//! Create: Quantum Voyages. Native hooks shared by Tachyon's desktop and Android launchers.
#![forbid(unsafe_code)]

mod guide;
mod machines;
pub mod rocket;
mod sky;
pub use sky::orbital_sky;
mod space;
mod travel;

use mod_api::{__private::native::BuiltMod, Hooks, ModEntry, Registrar, RegistrationContext, Side};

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

/// Report a node to the host Create network and read the last solved speed and break flag.
pub type ReportNode = fn(&'static str, create_kinetics::Pos, create_kinetics::Node) -> (f32, bool);

pub fn entry(report: ReportNode) -> ModEntry {
    ModEntry::new(
        ID,
        Box::new(Voyages {
            report: Some(report),
        }),
    )
}

#[derive(Default)]
struct Voyages {
    report: Option<ReportNode>,
}

#[mod_api::horizon_mod]
impl Hooks for Voyages {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        if let Some(report) = self.report {
            machines::register(r, report);
        }
        rocket::register(r);
        space::register(r);
        travel::register(r);
        guide::register(r);
    }

    fn register_render_pipelines(
        &self,
        _: &RegistrationContext,
        event: &mut mod_api::RegisterRenderPipelinesEvent<'_>,
    ) {
        event.pipelines.push(sky::earth_pipeline());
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
