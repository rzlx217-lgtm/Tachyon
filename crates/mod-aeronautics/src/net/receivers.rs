//! Only the frequency keys and plate endpoints are public. Never serialize
//! the rest of a filter stack, the receiver's reading or unrelated cargo.
use super::{Pos, Reader, ServerMsg};
use crate::server::{MAX_BLOCKS, receiver};

// Even 2048 receivers with both slots occupied fit one 1 MiB client payload.
const MAX_ITEM_BYTES: usize = 240;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrequencyItem {
    pub id: String,
    pub dyed_color: Option<i32>,
}

impl FrequencyItem {
    pub(crate) fn new(id: String, color: i32) -> Option<Self> {
        if id.len() > MAX_ITEM_BYTES || id == "minecraft:air" || !(-1..=0xffffff).contains(&color) {
            return None;
        }
        mod_api::Identifier::parse_namespaced(&id)?;
        Some(Self {
            id,
            dyed_color: (color >= 0).then_some(color),
        })
    }
}

/// Fixed display transforms shared by terrain and vessel renderers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrequencyPose {
    pub center: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub scale: f32,
    pub depth: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlatePose {
    pub model: &'static str,
    pub yaw: f32,
    pub pitch: f32,
    pub offsets: [[f32; 3]; 2],
}

/// Adding or removing a spring can shift the block indices on a vessel.
pub type ReceiverVisuals = std::collections::BTreeMap<Pos, ReceiverVisual>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiverVisual {
    pub items: [Option<FrequencyItem>; 2],
    /// Only modulating receivers have moving plates.
    pub range: Option<[i32; 2]>,
}

impl ReceiverVisual {
    pub(crate) fn matches(&self, id: &str) -> bool {
        id == if self.range.is_some() {
            receiver::MODULATING
        } else {
            receiver::DIRECTIONAL
        }
    }
}

pub(crate) fn encode(out: &mut Vec<u8>, visuals: &ReceiverVisuals) {
    out.extend_from_slice(&(visuals.len() as u16).to_le_bytes());
    for (local, visual) in visuals {
        for n in local {
            out.extend_from_slice(&n.to_le_bytes());
        }
        out.push(u8::from(visual.range.is_some()));
        if let Some(bounds) = visual.range {
            for value in bounds {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        for slot in &visual.items {
            if let Some(item) = slot {
                out.push(item.id.len() as u8);
                out.extend_from_slice(item.id.as_bytes());
                out.extend_from_slice(&item.dyed_color.unwrap_or(-1).to_le_bytes());
            } else {
                out.push(0);
            }
        }
    }
}

pub(super) fn decode(mut r: Reader<'_>) -> Option<ServerMsg> {
    let vessel_id = r.u64()?;
    let count = usize::from(r.u16()?);
    if vessel_id == 0 || !(1..=MAX_BLOCKS).contains(&count) || count > r.0.len() / 15 {
        return None;
    }
    let mut visuals = ReceiverVisuals::new();
    for _ in 0..count {
        let local = [r.i32()?, r.i32()?, r.i32()?];
        let range = match r.u8()? {
            0 => None,
            1 => Some(r.receiver_bounds()?),
            _ => return None,
        };
        let mut items = [None, None];
        for slot in &mut items {
            let len = usize::from(r.u8()?);
            if len != 0 {
                let id = std::str::from_utf8(r.take(len)?).ok()?;
                *slot = Some(FrequencyItem::new(id.to_owned(), r.i32()?)?);
            }
        }
        if visuals
            .insert(local, ReceiverVisual { items, range })
            .is_some()
        {
            return None;
        }
    }
    r.0.is_empty()
        .then_some(ServerMsg::ReceiverVisuals { vessel_id, visuals })
}

#[test]
fn reject_duplicate_cells_truncation_and_unknown_filter_encodings() {
    let visual = ReceiverVisual {
        items: [
            None,
            FrequencyItem::new("minecraft:leather_boots".into(), 0x81fe20),
        ],
        range: Some([1, 256]),
    };
    let packet = |visual: ReceiverVisual| ServerMsg::ReceiverVisuals {
        vessel_id: 3,
        visuals: [([-5, 12, 0], visual)].into(),
    };
    let message = packet(visual.clone());
    let raw = message.encode();
    assert_eq!(ServerMsg::decode(&raw), Some(message));
    for n in 0..raw.len() {
        assert!(ServerMsg::decode(&raw[..n]).is_none());
    }
    let mut duplicate = raw.clone();
    duplicate[9] = 2;
    duplicate.extend_from_slice(&raw[11..]);
    assert!(ServerMsg::decode(&duplicate).is_none());
    let mut unknown = raw.clone();
    unknown[23] = 2;
    assert!(ServerMsg::decode(&unknown).is_none());
    let mut trailing = raw;
    trailing.push(0);
    assert!(ServerMsg::decode(&trailing).is_none());
    let mut bad = visual.clone();
    bad.range = Some([20, 1]);
    assert!(ServerMsg::decode(&packet(bad).encode()).is_none());
    for (id, color) in [
        ("minecraft:air", None),
        ("wrong id", None),
        ("create:shaft", Some(1 << 24)),
        ("create:shaft", Some(-2)),
    ] {
        let mut bad = visual.clone();
        bad.items[0] = Some(FrequencyItem {
            id: id.into(),
            dyed_color: color,
        });
        assert!(ServerMsg::decode(&packet(bad).encode()).is_none());
    }
    assert!(FrequencyItem::new(format!("m:{}", "a".repeat(MAX_ITEM_BYTES - 2)), -1).is_some());
    assert!(FrequencyItem::new(format!("m:{}", "a".repeat(MAX_ITEM_BYTES - 1)), -1).is_none());
}
