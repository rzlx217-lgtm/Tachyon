//! The Create server hooks share a process-wide table. Keep this test separate
//! from machine tests that advance their own ticks in the library test process.
use create_kinetics::Dir;
use mod_api::wire::{Reader, Writer};

struct Server;
impl mod_api::Host for Server {}
mod_api::impl_host_areas!(Server);
impl mod_api::ServerHost for Server {}
mod_api::impl_server_host_areas!(Server);

#[test]
fn opening_another_world_forgets_the_previous_worlds_stopped_rim() {
    let hooks = mod_create::hooks();
    let mut server = Server;
    let read = || mod_create::swivel_inputs("minecraft:overworld", [2, 60, 3], Dir::Up).cog_rpm;
    let mut started = mod_api::ServerStartedEvent { dedicated: true };
    hooks.server_started(&mut server, &mut started);
    assert_eq!(read(), None);

    let mut context = Writer::default();
    context.put(&mod_api::Authority::DedicatedServer);
    context.put(&mod_api::WorldEpoch::new(1));
    context.put(&mod_api::TickId::new(1));
    let context = Reader::new(context.bytes())
        .take::<mod_api::LifecycleContext>()
        .unwrap();
    let mut tick = mod_api::ServerTickEvent {
        context: &context,
        phase: mod_api::ServerTickPhase::ServerTickStart {
            world_running: true,
        },
    };
    hooks.server_tick(&mut server, &mut tick);
    assert_eq!(read(), Some(0.0));
    // At the same coordinates in a new save, the old stop must not rearm assembly.
    hooks.server_started(&mut server, &mut started);
    assert_eq!(read(), None);
}
