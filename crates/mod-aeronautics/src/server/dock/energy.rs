//! Inserts go to the locked peer. Extraction always drains this connector.
//! Vessel saves are outside the host journal, so a ground port reserves FE in
//! its own journaled block entity until the next atomic cargo exchange.
use super::*;
use aeronautics_physics::docking::Address;
use mod_api::{BlockEntityRef, BlockSide, Compound, EnergyHandler, Tag, Transaction};

const LIMIT: u32 = 10_000;
const PENDING: &str = "TachyonDockTransfer";

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) struct Battery {
    stored: u32,
    pending: Option<(Address, u32)>,
}

impl Battery {
    pub(super) fn read(data: &Compound) -> Option<Self> {
        let stored = match data.get(&"Battery".into()) {
            None => 0,
            Some(Tag::Compound(b)) => match b.get(&"Energy".into()) {
                None => 0,
                Some(Tag::Int(n)) if (0..=LIMIT as i32).contains(n) => *n as u32,
                _ => return None,
            },
            _ => return None,
        };
        let pending = match data.get(&PENDING.into()) {
            None => None,
            Some(Tag::Compound(p)) => {
                let Tag::Long(grid) = p.get(&"Vessel".into())? else {
                    return None;
                };
                let Tag::IntArray(pos) = p.get(&"Pos".into())? else {
                    return None;
                };
                let Tag::Int(n) = p.get(&"Amount".into())? else {
                    return None;
                };
                if *grid == 0 || !(1..=(LIMIT - stored) as i32).contains(n) {
                    return None;
                }
                Some(((*grid as u64, pos.as_slice().try_into().ok()?), *n as u32))
            }
            _ => return None,
        };
        Some(Self { stored, pending })
    }

    pub(super) fn store(self, data: &mut Compound) {
        // Never replace unrelated battery metadata or add empty batteries during item moves.
        if self.stored != 0 || data.contains_key(&"Battery".into()) {
            let tag = data
                .entry("Battery".into())
                .or_insert_with(|| Tag::Compound(Compound::new()));
            if let Tag::Compound(b) = tag {
                b.insert("Energy".into(), Tag::Int(self.stored as i32));
            }
        }
        if let Some(((grid, pos), amount)) = self.pending {
            data.insert(
                PENDING.into(),
                Tag::Compound(Compound::from([
                    ("Vessel".into(), Tag::Long(grid as i64)),
                    ("Pos".into(), Tag::IntArray(pos.to_vec())),
                    ("Amount".into(), Tag::Int(amount as i32)),
                ])),
            );
        } else {
            data.remove(&PENDING.into());
        }
    }

    fn reserved(self) -> u32 {
        self.pending.map_or(0, |(_, n)| n)
    }
    fn space(self) -> u32 {
        LIMIT - self.stored - self.reserved()
    }

    // A released reservation can be drained locally, never redirected to a new peer.
    fn recover(&mut self, peer: Option<Address>) {
        if let Some((dest, amount)) = self.pending
            && peer != Some(dest)
        {
            self.stored += amount;
            self.pending = None;
        }
    }

    pub(super) fn send(&mut self, address: Address, dest: &mut Self) {
        if let Some((target, amount)) = self.pending
            && target == address
        {
            let moved = amount.min(dest.space());
            dest.stored += moved;
            self.pending = (moved < amount).then_some((target, amount - moved));
        }
    }
}

struct Port {
    at: BlockSide,
    holder: BlockEntityRef,
}

pub(in crate::server) fn provide(
    host: &mut dyn ServerHost,
    at: BlockSide,
) -> Option<Box<dyn EnergyHandler>> {
    Some(Box::new(Port {
        at,
        holder: host.block_entity(at.level, at.pos)?,
    }))
}

fn extended(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
    let Some(state) = read(host, level, pos) else {
        return false;
    };
    state.name == BASE
        && state.flag("powered")
        && state.flag("extended")
        && direction(&state).is_some_and(|face| {
            read(host, level, front(pos, face)).is_some_and(|s| owned(&s, face))
        })
}

impl Port {
    fn local(&self, host: &dyn ServerHost) -> Option<(Compound, Battery)> {
        let BlockSide { level, pos, .. } = self.at;
        if host.level(host.dimension()) != Some(level)
            || host.block_entity(level, pos) != Some(self.holder)
            || read(host, level, pos)?.name != BASE
        {
            return None;
        }
        let data = self.holder.data(host)?;
        let battery = Battery::read(&data)?;
        Some((data, battery))
    }

    fn peer(&self, host: &dyn ServerHost) -> Option<Address> {
        let BlockSide { level, pos, .. } = self.at;
        if !extended(host, level, pos) {
            return None;
        }
        let here = (0, pos);
        let dim = host.dimension();
        let peer = lock().dock_locks.get(dim)?.iter().find_map(|&[a, b]| {
            if a == here {
                Some(b)
            } else if b == here {
                Some(a)
            } else {
                None
            }
        })?;
        if peer.0 == 0 && !extended(host, level, peer.1) {
            return None;
        }
        Some(peer)
    }

    fn forward(&self, host: &mut dyn ServerHost, amount: u32) -> Option<u32> {
        let (mut data, mut local) = self.local(host)?;
        let peer = self.peer(host)?;
        let (holder, moved) = if peer.0 == 0 {
            let holder = host.block_entity(self.at.level, peer.1)?;
            data = holder.data(host)?;
            let mut dest = Battery::read(&data)?;
            let moved = amount.min(dest.space());
            dest.stored += moved;
            dest.store(&mut data);
            (holder, moved)
        } else {
            let dest = storage::vessel_battery(host.dimension(), peer)?;
            local.recover(Some(peer));
            let moved = amount
                .min(local.space())
                .min(dest.space().saturating_sub(local.reserved()));
            local.pending = Some((peer, local.reserved() + moved));
            local.store(&mut data);
            (self.holder, moved)
        };
        (moved > 0 && holder.replace_data(host, data) == Ok(true)).then_some(moved)
    }
}

impl EnergyHandler for Port {
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.local(host).map_or(0, |_| LIMIT)
    }
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        let Some((_, mut battery)) = self.local(host) else {
            return 0;
        };
        if battery.pending.is_some() {
            battery.recover(self.peer(host));
        }
        battery.stored
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        if amount == 0 || host.transaction_current().as_ref() != Some(tx) {
            return 0;
        }
        self.forward(host, amount).unwrap_or(0)
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        if amount == 0 || host.transaction_current().as_ref() != Some(tx) {
            return 0;
        }
        let Some((mut data, mut battery)) = self.local(host) else {
            return 0;
        };
        if battery.pending.is_some() {
            battery.recover(self.peer(host));
        }
        let moved = amount.min(battery.stored);
        battery.stored -= moved;
        battery.store(&mut data);
        if moved > 0 && self.holder.replace_data(host, data) == Ok(true) {
            moved
        } else {
            0
        }
    }
}
