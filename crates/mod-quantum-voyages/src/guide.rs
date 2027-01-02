//! Attach directions to the relevant items, including in the recipe viewer.
//! Chart actions are scoped to the two charts, even on a busy multiplayer server.
use mod_api::{
    ClientHost, Hand, HostSide, InteractionResult, ItemPart, Registrar, Text, TooltipEvent,
    UseItemEvent, UseOnEvent,
};

use crate::{
    machines::{CHARGED, DRIVE, EMPTY, MOTOR},
    number, text,
    travel::{self, Route},
};

const AMBER: u32 = 0xffdec59b;
const SILVER: u32 = 0xffb8c6d6;

struct Hint(&'static [&'static str]);

pub(super) fn register(r: &mut dyn Registrar) {
    for (id, route) in Route::CHARTS {
        let key = r.item_key(id);
        r.item_part(key, route);
    }
    for (id, hint) in [
        (
            crate::rocket::blueprint::SEAT,
            Hint(&["create_quantum.tip.crew_seat"]),
        ),
        (
            crate::rocket::blueprint::HEAVY,
            Hint(&["create_quantum.tip.heavy_thruster"]),
        ),
        (
            crate::rocket::blueprint::BELL,
            Hint(&["create_quantum.tip.engine_bell"]),
        ),
        (
            crate::rocket::blueprint::FUEL_MANIFOLD,
            Hint(&["create_quantum.tip.fuel_manifold"]),
        ),
        (
            crate::rocket::blueprint::RCS,
            Hint(&["create_quantum.tip.reaction_control_unit"]),
        ),
        (
            crate::rocket::blueprint::LANDING_LEG,
            Hint(&["create_quantum.tip.landing_leg"]),
        ),
        (
            crate::rocket::blueprint::RADIATOR,
            Hint(&["create_quantum.tip.thermal_radiator"]),
        ),
        (
            crate::rocket::blueprint::BEACON,
            Hint(&["create_quantum.tip.navigation_beacon"]),
        ),
        (
            "create_quantum:accelerator_coil",
            Hint(&["create_quantum.tip.accelerator_coil"]),
        ),
        (
            "create_quantum:accelerated_crystal",
            Hint(&["create_quantum.tip.accelerated_crystal"]),
        ),
        (
            DRIVE,
            Hint(&["create_quantum.tip.drive", "create_quantum.tip.socket"]),
        ),
        (
            MOTOR,
            Hint(&["create_quantum.tip.motor", "create_quantum.tip.start"]),
        ),
        (EMPTY, Hint(&["create_quantum.tip.empty"])),
        (
            "create_quantum:hull_panel",
            Hint(&["create_quantum.tip.hull_panel"]),
        ),
        (
            "create_quantum:heat_shield",
            Hint(&["create_quantum.tip.heat_shield"]),
        ),
        (
            "create_quantum:thrust_frame",
            Hint(&["create_quantum.tip.thrust_frame"]),
        ),
        (
            "create_quantum:pressure_chamber",
            Hint(&["create_quantum.tip.pressure_chamber"]),
        ),
        (
            "create_quantum:booster_clamp",
            Hint(&[
                "create_quantum.tip.booster_clamp",
                "create_quantum.tip.jettison",
            ]),
        ),
        (
            crate::rocket::blueprint::INTERSTAGE,
            Hint(&[
                "create_quantum.tip.interstage",
                "create_quantum.tip.stage_keys",
            ]),
        ),
        (
            crate::rocket::blueprint::RACK,
            Hint(&["create_quantum.tip.payload_rack"]),
        ),
        (
            "create_quantum:cabin_glass",
            Hint(&["create_quantum.tip.cabin_glass"]),
        ),
        (
            "create_quantum:boarding_hatch",
            Hint(&[
                "create_quantum.tip.boarding_hatch",
                "create_quantum.tip.hatch_keys",
            ]),
        ),
        (
            "create_quantum:flight_computer",
            Hint(&[
                "create_quantum.tip.flight_computer",
                "create_quantum.tip.flight_limits",
            ]),
        ),
        (
            "create_quantum:rocket_fairing",
            Hint(&["create_quantum.tip.rocket_fairing"]),
        ),
        (crate::rocket::ENGINE, Hint(&["create_quantum.tip.engine"])),
        (
            crate::rocket::TANK,
            Hint(&[
                "create_quantum.tip.tank",
                "create_quantum.tip.unload",
                "create_quantum.tip.refuel",
            ]),
        ),
        (
            crate::rocket::COCKPIT,
            Hint(&["create_quantum.tip.cockpit", "create_quantum.tip.flight"]),
        ),
        (crate::rocket::CARGO, Hint(&["create_quantum.tip.cargo"])),
        (crate::rocket::FIN, Hint(&["create_quantum.tip.fin"])),
        (
            crate::rocket::PAD,
            Hint(&[
                "create_quantum.tip.pad",
                "create_quantum.tip.clearance",
                "create_quantum.tip.refuel",
            ]),
        ),
        (
            "create_quantum:lunar_prism",
            Hint(&["create_quantum.tip.prism"]),
        ),
        (
            "create_quantum:stellar_ore",
            Hint(&["create_quantum.tip.ore"]),
        ),
        (
            "create_quantum:stellar_ingot",
            Hint(&["create_quantum.tip.ingot"]),
        ),
    ] {
        let key = r.item_key(id);
        r.item_part(key, hint);
    }
    let cell = r.item_key(CHARGED);
    r.item_part(cell, JumpCell);
}

struct JumpCell;

#[mod_api::horizon_part]
impl ItemPart for JumpCell {
    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event
            .lines
            .push((text("create_quantum.tip.charged"), AMBER));
        event.lines.push((text("create_quantum.tip.leap"), SILVER));
        event.lines.push((text("create_quantum.tip.aim"), SILVER));
    }

    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let shared: &dyn mod_api::Host = match &host {
            HostSide::Server(host) => &**host,
            HostSide::Client(host) => &**host,
        };
        if event.hand != Hand::Main || Route::level(shared.dimension()).is_none() {
            return None;
        }
        let player = shared.player(event.player)?;
        if player.is_secondary_use_active(shared) != Some(true) {
            return None;
        }
        if let HostSide::Server(host) = host
            && let Err(reason) = travel::leap(host, player)
        {
            let _ = player.action_bar(host, reason.render());
        }
        Some(InteractionResult::Consume)
    }
}

#[mod_api::horizon_part]
impl ItemPart for Hint {
    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        for (i, key) in self.0.iter().enumerate() {
            event
                .lines
                .push((text(key), if i == 0 { AMBER } else { SILVER }));
        }
    }
}

#[mod_api::horizon_part]
impl ItemPart for Route {
    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let fare = Text::translate("create_quantum.tip.fare", vec![number(self.cost())]);
        event.lines.push((fare, AMBER));
        event.lines.push((
            Text::translate("create_quantum.tip.launch", vec![number(self.cost() * 2)]),
            SILVER,
        ));
        event.lines.push((text("create_quantum.tip.scan"), SILVER));
        event
            .lines
            .push((text("create_quantum.tip.return"), SILVER));
    }

    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        // The server's drive answers UseItemOn. Predict that answer so an extra
        // UseItem packet cannot overwrite "not enough energy" with the chart help.
        let HostSide::Client(host) = host else {
            return None;
        };
        if event.hand != Hand::Main {
            return None;
        }
        let state = host.level(host.dimension())?.block_state(host, event.pos)?;
        let block = host.block_state_string(state)?;
        matches!(
            block.split('[').next(),
            Some(DRIVE | crate::rocket::COCKPIT | crate::rocket::blueprint::HATCH)
        )
        .then_some(InteractionResult::Success)
    }

    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if event.hand != Hand::Main {
            return None;
        }
        if let HostSide::Server(host) = host {
            let player = host.player(event.player)?;
            travel::use_chart(host, player, *self);
        }
        Some(InteractionResult::Consume)
    }
}
