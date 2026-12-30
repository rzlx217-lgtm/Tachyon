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

struct Hint(&'static str, Option<&'static str>);

pub(super) fn register(r: &mut dyn Registrar) {
    for (id, route) in Route::CHARTS {
        let key = r.item_key(id);
        r.item_part(key, route);
    }
    for (id, hint) in [
        (
            DRIVE,
            Hint(
                "create_quantum.tip.drive",
                Some("create_quantum.tip.socket"),
            ),
        ),
        (
            MOTOR,
            Hint("create_quantum.tip.motor", Some("create_quantum.tip.start")),
        ),
        (EMPTY, Hint("create_quantum.tip.empty", None)),
        (
            crate::rocket::ENGINE,
            Hint("create_quantum.tip.engine", None),
        ),
        (
            crate::rocket::TANK,
            Hint("create_quantum.tip.tank", Some("create_quantum.tip.unload")),
        ),
        (
            crate::rocket::COCKPIT,
            Hint(
                "create_quantum.tip.cockpit",
                Some("create_quantum.tip.flight"),
            ),
        ),
        (crate::rocket::CARGO, Hint("create_quantum.tip.cargo", None)),
        (crate::rocket::FIN, Hint("create_quantum.tip.fin", None)),
        (
            crate::rocket::PAD,
            Hint(
                "create_quantum.tip.pad",
                Some("create_quantum.tip.clearance"),
            ),
        ),
        (
            "create_quantum:lunar_prism",
            Hint("create_quantum.tip.prism", None),
        ),
        (
            "create_quantum:stellar_ore",
            Hint("create_quantum.tip.ore", None),
        ),
        (
            "create_quantum:stellar_ingot",
            Hint("create_quantum.tip.ingot", None),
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
        event.lines.push((text(self.0), AMBER));
        if let Some(key) = self.1 {
            event.lines.push((text(key), SILVER));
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
            Some(DRIVE | crate::rocket::COCKPIT)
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
