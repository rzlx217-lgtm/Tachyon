//! One directed transfer per connector per server tick. Source and destination
//! must point at each other in the same grid before any fluid can move.
use super::*;
use hose::Kind;

const PER_TICK: u32 = 81;

struct Offer {
    from: Pos,
    to: Pos,
    input: u8,
    fluid: String,
    amount: u32,
}

impl Offer {
    fn read(source: &Compound, kind: Kind, from: Pos) -> Option<Self> {
        let (to, input) = hose::link(source, from, 1)?;
        let (fluid, amount) = hose_tank::contents(source, kind)?;
        Some(Self {
            from,
            to,
            input,
            fluid,
            amount: amount.min(PER_TICK),
        })
    }

    fn fill(&self, host: &dyn ServerHost, id: &str, target: &mut Compound) -> u32 {
        if hose::link(target, self.to, self.input) != Some((self.from, 1))
            || host.fluid_key(&self.fluid).is_none()
        {
            return 0;
        }
        match (hose::kind(id), self.input) {
            (Some(Kind::Hook), 0) => {
                hose_tank::insert(target, Kind::Hook, &self.fluid, self.amount)
            }
            (Some(Kind::Engine), 7) => {
                service::fill_manifold(host, id, target, &self.fluid, self.amount)
            }
            _ => 0,
        }
    }
}

fn state(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<String> {
    if !level.is_loaded(host, pos) {
        return None;
    }
    host.block_state_string(level.block_state(host, pos)?)
}

pub(in crate::server) fn ground(host: &mut dyn ServerHost, pos: Pos, data: &mut Compound) -> bool {
    if hose::link(data, pos, 1).is_none() {
        return false;
    }
    let Some(level) = host.level(host.dimension()) else {
        return false;
    };
    let Some(kind) = state(host, level, pos).and_then(|s| hose::kind(s.split('[').next()?)) else {
        return false;
    };
    let Some(offer) = Offer::read(data, kind, pos) else {
        return false;
    };
    let Some(target) = state(host, level, offer.to) else {
        return false;
    };
    let Some(holder) = host.block_entity(level, offer.to) else {
        return false;
    };
    let Some(mut to) = holder.data(host) else {
        return false;
    };
    let id = target.split('[').next().unwrap_or_default();
    let moved = offer.fill(host, id, &mut to);
    if moved == 0 {
        return false;
    }
    // BlockEntityTickEvent owns the source. Stage the debit until the peer
    // accepts its write; a rejected update must leave the live tank untouched.
    let mut from = data.clone();
    if hose_tank::drain(&mut from, kind, &offer.fluid, moved) != moved {
        return false;
    }
    if holder.replace_data(host, to) != Ok(true) {
        return false;
    }
    *data = from;
    true
}

/// Inputs are limited by the space available at the beginning of the tick.
/// Stage all credits before debiting the original offers, so HashMap order
/// cannot cause a single packet to cross a chain of hooks in one tick.
pub(in crate::server) fn vessel(
    host: &dyn ServerHost,
    body: &RigidContraption,
    hoses: &HashMap<Pos, (Kind, CargoBlock)>,
    records: &mut [(usize, CargoBlock)],
    updates: &mut Vec<(usize, CargoBlock)>,
) -> Result<HashSet<usize>, Text> {
    let mut filled = HashSet::new();
    if hoses.is_empty() {
        return Ok(filled);
    }
    let mut storage = HashMap::new();
    let mut offers = Vec::new();
    for (&pos, (kind, cargo)) in hoses {
        let Some(data) = cargo.data()? else { continue };
        if let Some(offer) = Offer::read(&data, *kind, pos) {
            offers.push(offer);
        }
        storage.insert(pos, (*kind, data));
    }
    if offers.is_empty() {
        return Ok(filled);
    }
    let mut engines: HashMap<_, _> = records
        .iter_mut()
        .filter_map(|(i, cargo)| {
            let cell = &body.blocks[*i];
            aircraft::cylinders(&cell.id).map(|_| (cell.local, (*i, cargo)))
        })
        .collect();
    let mut debits = Vec::new();
    let mut changed = HashSet::new();
    for offer in offers {
        let moved = if let Some((Kind::Hook, target)) = storage.get_mut(&offer.to) {
            offer.fill(host, "create_aviate:hose_hook", target)
        } else if let Some((index, cargo)) = engines.get_mut(&offer.to) {
            let Some(mut target) = cargo.data()? else {
                continue;
            };
            let moved = offer.fill(host, &body.blocks[*index].id, &mut target);
            if moved > 0 {
                cargo.replace_data(&target)?;
                filled.insert(*index);
            }
            moved
        } else {
            continue;
        };
        if moved > 0 {
            changed.insert(offer.from);
            changed.insert(offer.to);
            debits.push((offer, moved));
        }
    }
    for (offer, moved) in debits {
        let (kind, data) = storage.get_mut(&offer.from).ok_or_else(|| error("cargo"))?;
        if hose_tank::drain(data, *kind, &offer.fluid, moved) != moved {
            return Err(error("cargo"));
        }
    }
    if !changed.is_empty() {
        for (i, cell) in body.blocks.iter().enumerate() {
            if !changed.contains(&cell.local) {
                continue;
            }
            let Some((_, data)) = storage.get(&cell.local) else {
                continue;
            };
            let mut cargo = hoses[&cell.local].1.clone();
            cargo.replace_data(data)?;
            updates.push((i, cargo));
        }
    }
    Ok(filled)
}
