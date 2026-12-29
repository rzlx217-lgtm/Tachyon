//! New Age stores a progress display on the block. The actual charge lives
//! on the belt item, including while the belt or shaft is stopped.
use super::{ChargeTick, Energiser, EnergiserBlock, EnergiserData, Recipes, Snapshot, Tier};

/// Host view of EnergyStorage.findForItem for the whole transported stack.
/// Supply the amount it would currently accept, including any insertion cap.
pub struct Capacitor<'a> {
    pub stored: &'a mut u64,
    pub capacity: u64,
    pub max_insert: u64,
}

const TIMEOUT: &str = "tachyon:capacitor_timeout";

impl EnergiserData {
    // New Age 1.2.0 writes capacitorMode but reads capacitorModer. Never
    // reinterpret an ambiguous charge as a refundable recipe payment.
    pub(super) fn capacitor_timeout(&self) -> Result<Option<u8>, String> {
        let mut active = None;
        for key in ["capacitorMode", "capacitorModer"] {
            let Some(value) = self.extra.get(key) else {
                continue;
            };
            let flag = match (value.as_bool(), value.as_u64()) {
                (Some(flag), _) => flag,
                (_, Some(0)) => false,
                (_, Some(1)) => true,
                _ => return Err("invalid energiser capacitor flag".into()),
            };
            if active
                .replace(flag)
                .is_some_and(|previous| previous != flag)
            {
                return Err("conflicting energiser capacitor flags".into());
            }
        }
        match (
            active.unwrap_or(false),
            self.extra.get(TIMEOUT).map(|value| value.as_u64()),
        ) {
            (false, None) => Ok(None),
            (true, None) => Ok(Some(10)),
            (true, Some(Some(ticks @ 1..=10))) => Ok(Some(ticks as u8)),
            _ => Err("invalid energiser capacitor timeout".into()),
        }
    }

    fn set_capacitor(&mut self, timeout: u8, stored: u64, capacity: u64) {
        self.extra.remove("capacitorModer");
        self.extra
            .insert("capacitorMode".into(), (timeout != 0).into());
        if timeout == 0 {
            self.extra.remove(TIMEOUT);
        } else {
            self.extra.insert(TIMEOUT.into(), timeout.into());
        }
        self.charged = stored;
        self.needed = capacity;
    }
}

impl<C> EnergiserBlock<'_, C> {
    pub(super) fn read_for_tick(
        &self,
        recipes: &Recipes,
        item_tag: impl Fn(&str, &str) -> bool,
    ) -> Result<(Energiser, u64, Option<u8>), String> {
        if let Some(item) = &self.capacitor
            && (*item.stored > item.capacity
                || !self
                    .belt
                    .as_ref()
                    .is_some_and(|stack| (1..=99).contains(&stack.amount)))
        {
            return Err("invalid energiser belt capacitor".into());
        }
        let timeout = self.data.capacitor_timeout()?;
        let (machine, overflow) = if timeout.is_some() {
            if self.data.binding.is_some()
                || self.data.needed == 0
                || self.data.charged > self.data.needed
            {
                return Err("invalid energiser capacitor progress".into());
            }
            let tier = Tier::from_block(self.block).ok_or("unknown energiser block")?;
            Energiser::restore_snapshot(
                Snapshot {
                    stored: self.data.stored,
                    batch: None,
                },
                tier,
                recipes,
                item_tag,
            )?
        } else {
            self.data.read_recipe(self.block, recipes, item_tag)?
        };
        Ok((machine, overflow, timeout))
    }

    /// None falls through to the ordinary belt recipe, including full items
    /// on entry. Only a subsequent held callback transfers energy.
    pub(super) fn tick_capacitor(
        &mut self,
        machine: &mut Energiser,
        timeout: Option<u8>,
        multiplier: f64,
    ) -> Option<ChargeTick> {
        let running = self.rpm.is_finite() && self.rpm != 0.0 && self.belt.is_some();
        if let Some(left) = timeout {
            self.data.stored = machine.stored;
            if !running && left > 1 {
                self.data.extra.insert(TIMEOUT.into(), (left - 1).into());
                return Some(ChargeTick::Idle);
            }
            if !running || self.capacitor.is_none() {
                self.data.set_capacitor(0, 0, 0);
                return Some(ChargeTick::Idle);
            }
        }
        let item = self.capacitor.as_mut()?;
        if !running || (timeout.is_none() && *item.stored == item.capacity) {
            return None;
        }
        if machine.batch.is_some() {
            // Settle a displaced recipe before a new item can be held.
            let cancelled = machine.cancel();
            self.data.write_machine(machine);
            return Some(cancelled);
        }
        if timeout.is_some() {
            let transfer = machine
                .tier
                .transfer(self.rpm, multiplier)
                .min(machine.stored)
                .min(item.max_insert)
                .min(item.capacity - *item.stored);
            machine.stored -= transfer;
            *item.stored += transfer;
        }
        self.data.stored = machine.stored;
        if *item.stored == item.capacity {
            self.data.set_capacitor(0, 0, 0);
            return Some(ChargeTick::CapacitorFull);
        }
        self.data.set_capacitor(10, *item.stored, item.capacity);
        Some(ChargeTick::Holding {
            charged: *item.stored,
            needed: item.capacity,
        })
    }
}
