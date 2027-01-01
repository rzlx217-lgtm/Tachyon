//! A hose whose far end was unloaded when the near end broke. The broken
//! block's record alone can be a stale copy, so nothing is paid until the far
//! end is loaded and still points back. Removing that link is the proof of
//! payment: it commits with the drop, and no second entry can redeem it.
use super::plumbing::{End, hose_item, ports};
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(in crate::server) struct Pending {
    pub dimension: String,
    pub peer: Pos,
    pub port: u8,
    pub origin: Pos,
    pub origin_port: u8,
    /// False when Creative broke the origin: unlink only.
    pub refund: bool,
}

/// A refused write keeps the entry in memory for the next level save.
pub(super) fn queue(host: &dyn ServerHost, entry: Pending) {
    let mut s = lock();
    if !s.loaded
        || s.hose_returns
            .iter()
            .any(|e| e.dimension == entry.dimension && e.peer == entry.peer && e.port == entry.port)
    {
        return;
    }
    s.hose_returns.push(entry);
    let _ = persist(host, &s);
}

pub(in crate::server) fn tick(host: &mut dyn ServerHost, level: LevelRef, dimension: &str) {
    let due: Vec<_> = lock()
        .hose_returns
        .iter()
        .filter(|e| e.dimension == dimension && level.is_loaded(host, e.peer))
        .cloned()
        .collect();
    for entry in due {
        settle(host, level, &entry);
    }
}

fn settle(host: &mut dyn ServerHost, level: LevelRef, entry: &Pending) {
    let peer = End::load(host, level, None, entry.peer);
    // A hose host whose data cannot be read yet proves nothing.
    if peer.is_none()
        && level
            .block_state(host, entry.peer)
            .and_then(|s| host.block_state_string(s))
            .is_none_or(|s| hose::kind(s.split('[').next().unwrap_or_default()).is_some())
        && host.block_entity(level, entry.peer).is_some()
    {
        return;
    }
    // Both ends agree again: this is a live connection, not a leftover.
    let live = level.is_loaded(host, entry.origin)
        && End::load(host, level, None, entry.origin).is_some_and(|o| {
            hose::link(&o.data, o.pos, entry.origin_port) == Some((entry.peer, entry.port))
        });
    let peer = peer.filter(|p| {
        !live
            && ports(p.kind).contains(&entry.port)
            && hose::link(&p.data, p.pos, entry.port) == Some((entry.origin, entry.origin_port))
    });
    let unlinked = peer.is_some();
    let mut next = lock().clone();
    next.hose_returns.retain(|e| e != entry);
    let result = host.transaction(|host, _| {
        if let Some(mut peer) = peer {
            if let Some(key) = hose::key(entry.port) {
                peer.data.remove(&key.into());
            }
            peer.store(host, level, None)?;
            if entry.refund {
                let stack = hose_item(host)?;
                level
                    .pop_resource(host, entry.peer, stack)
                    .map_err(|_| error("write"))?;
            }
        }
        persist(host, &next)
    });
    if result.is_ok() {
        lock().hose_returns.retain(|e| e != entry);
        if unlinked {
            host.block_entity_sync(entry.peer);
        }
    }
}
