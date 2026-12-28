//! The world fluid and bucket are declared by the 1.3.3 importer. The client
//! chooses a separate flowing sprite for slopes and side faces.
mod crystals;

pub(crate) use crystals::{Crystal, catalyze, clear, fluid_tick, tick};

pub(crate) fn register_fluid_models(event: &mut mod_api::RegisterFluidModelsEvent<'_>) {
    let mut model = mod_api::FluidModel::default();
    model.fluid = "aeronautics:levitite_blend".into();
    model.still = Some("aeronautics:block/tachyon_levitite_blend".into());
    model.flowing = Some("aeronautics:block/tachyon_levitite_blend_flow".into());
    event.models.push(model);
}
