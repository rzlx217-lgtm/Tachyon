use super::*;

/// The hook points. Each does nothing in Horizon.
impl Game<'_> {
    /// Once a client tick, after the window's tick ran (`ClientTickEvent.Post`).
    pub(in crate::game) fn native_client_tick_post(&mut self) {
        if self.tachyon_mod_on(jei_horizon::BUILT.id) {
            jei_horizon::supply_machines(|| self.tachyon_jei_machines());
        }
        self.fire_client_tick_post();
    }
}
