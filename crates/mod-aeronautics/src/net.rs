//! Binary wire codec (`tachyon_aeronautics:net`) and block role/color helpers.

use aeronautics_physics::{
    BlockCell, BlockRole, Facing, PilotInput, Pos, Quat, RigidContraption, StepTelemetry, TireKind,
    Vec3, WheelVisualState, catalog,
};

mod receivers;
pub use receivers::{FrequencyItem, FrequencyPose, PlatePose, ReceiverVisual, ReceiverVisuals};

pub const PAYLOAD_ID: &str = "tachyon_aeronautics:net";
const STATE_RECORD: u32 = 1 << 31;
const EXTRA_VESSEL_ANIM: u32 = u32::MAX;
const EXTRA_VESSEL_GRAB: u32 = u32::MAX - 1;
const EXTRA_CANNON: u32 = u32::MAX - 2;
const EXTRA_INDUCTOR: u32 = u32::MAX - 3;
const EXTRA_INDUCTOR_SIGNAL: u32 = u32::MAX - 4;

pub const ACTION_CONTROL: u8 = 0;
pub const ACTION_DISASSEMBLE: u8 = 1;
pub const ACTION_TOGGLE_PILOT: u8 = 2;
pub const ACTION_BURNER_UP: u8 = 3;
pub const ACTION_BURNER_DOWN: u8 = 4;
pub const ACTION_GLUE_VIEW: u8 = 5;
pub const ACTION_INTERACT_VESSEL: u8 = 6;
pub const ACTION_STAFF_THROW: u8 = 7;
pub const ACTION_GLUE_RESIZE: u8 = 8;
pub const ACTION_GLUE_RELEASE: u8 = 9;

const CLIENT_MSG_MAGIC: u8 = 0xA1;
const HOSE_VISUALS_TAG: u8 = 37;
const HOSE_FLOW_TAG: u8 = 38;

/// Same units as the native text field. Even 32 three-byte glyphs fit a u8 byte count.
pub(crate) const NAME_LIMIT: usize = 32;

pub(crate) fn name_character(c: char) -> bool {
    !c.is_control() && !matches!(c, '§' | '\u{2028}' | '\u{2029}')
}

pub(crate) fn valid_name(name: &str) -> bool {
    name.len() <= NAME_LIMIT * 3
        && name.encode_utf16().count() <= NAME_LIMIT
        && name.chars().all(name_character)
}

fn push_name(out: &mut Vec<u8>, name: &str) {
    out.push(name.len() as u8);
    out.extend_from_slice(name.as_bytes());
}

/// The Linked Typewriter's keys in keyboard rows (digits, QWERTY row, ASDF row,
/// ZXCV row, space): `(Horizon key name, label)`.
pub const TYPEWRITER_KEYS: [(&str, &str); 37] = [
    ("key.keyboard.1", "1"),
    ("key.keyboard.2", "2"),
    ("key.keyboard.3", "3"),
    ("key.keyboard.4", "4"),
    ("key.keyboard.5", "5"),
    ("key.keyboard.6", "6"),
    ("key.keyboard.7", "7"),
    ("key.keyboard.8", "8"),
    ("key.keyboard.9", "9"),
    ("key.keyboard.0", "0"),
    ("key.keyboard.q", "Q"),
    ("key.keyboard.w", "W"),
    ("key.keyboard.e", "E"),
    ("key.keyboard.r", "R"),
    ("key.keyboard.t", "T"),
    ("key.keyboard.y", "Y"),
    ("key.keyboard.u", "U"),
    ("key.keyboard.i", "I"),
    ("key.keyboard.o", "O"),
    ("key.keyboard.p", "P"),
    ("key.keyboard.a", "A"),
    ("key.keyboard.s", "S"),
    ("key.keyboard.d", "D"),
    ("key.keyboard.f", "F"),
    ("key.keyboard.g", "G"),
    ("key.keyboard.h", "H"),
    ("key.keyboard.j", "J"),
    ("key.keyboard.k", "K"),
    ("key.keyboard.l", "L"),
    ("key.keyboard.z", "Z"),
    ("key.keyboard.x", "X"),
    ("key.keyboard.c", "C"),
    ("key.keyboard.v", "V"),
    ("key.keyboard.b", "B"),
    ("key.keyboard.n", "N"),
    ("key.keyboard.m", "M"),
    ("key.keyboard.space", "Space"),
];

/// Whether `id` may be stored as one typewriter frequency slot (empty clears).
pub fn valid_typewriter_frequency(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b'/' | b':')
        })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientMsg {
    /// Only the server knows the vessel cell that belongs to this player and session.
    /// `None` releases the editor after its last pending change.
    VesselReceiverRange {
        session: u64,
        range: Option<[i32; 2]>,
    },
    SetReceiverRange {
        dimension: String,
        pos: Pos,
        range: [i32; 2],
    },
    /// A short click toggles inversion. A board selection sets the interval.
    Inductor {
        vessel_id: u64,
        pos: Pos,
        settings: Option<create_kinetics::rules::value_box_board::Settings>,
    },
    /// Zero identifies terrain, otherwise `pos` is vessel-local.
    PullAssembler {
        vessel_id: u64,
        pos: Pos,
    },
    SetBlockSetting {
        vessel_id: u64,
        block_index: u32,
        kind: u8,
        value: i32,
    },
    SetGroundSetting {
        dimension: String,
        pos: Pos,
        kind: u8,
        value: i32,
    },
    CargoClick {
        vessel_id: u64,
        block_index: u32,
        revision: u64,
        from_player: bool,
        slot: u8,
        half: bool,
    },
    CargoClose,
    SetNameplate {
        vessel_id: u64,
        block_index: u32,
        name: String,
    },
    CloseTypewriter {
        vessel_id: u64,
        block_index: u32,
    },
    /// A typewriter key (index into `TYPEWRITER_KEYS`) went down or up.
    TypewriterKey {
        vessel_id: u64,
        block_index: u32,
        key: u8,
        pressed: bool,
    },
    /// One frequency slot of a typewriter key takes an item id (empty clears it).
    SetTypewriterFrequency {
        vessel_id: u64,
        block_index: u32,
        key: u8,
        slot: u8,
        item_id: String,
    },
    /// Releases an onboard handle grab after the Use key comes up.
    ReleaseHandleGrab,
}

impl ClientMsg {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(24);
        out.push(CLIENT_MSG_MAGIC);
        match *self {
            Self::VesselReceiverRange { session, range } => {
                out.push(13);
                out.extend_from_slice(&session.to_le_bytes());
                out.push(u8::from(range.is_some()));
                if let Some([min, max]) = range {
                    out.extend_from_slice(&min.to_le_bytes());
                    out.extend_from_slice(&max.to_le_bytes());
                }
            }
            Self::SetReceiverRange {
                ref dimension,
                pos,
                range,
            } => {
                out.push(10);
                push_receiver_range(&mut out, dimension, pos, range);
            }
            Self::Inductor {
                vessel_id,
                pos,
                settings,
            } => {
                out.push(if settings.is_some() { 9 } else { 8 });
                out.extend_from_slice(&vessel_id.to_le_bytes());
                for x in pos {
                    out.extend_from_slice(&x.to_le_bytes());
                }
                if let Some(choice) = settings {
                    out.extend_from_slice(&choice.row.to_le_bytes());
                    out.extend_from_slice(&choice.value.to_le_bytes());
                }
            }
            Self::PullAssembler { vessel_id, pos } => {
                out.push(7);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                for x in pos {
                    out.extend_from_slice(&x.to_le_bytes());
                }
            }
            Self::SetBlockSetting {
                vessel_id,
                block_index,
                kind,
                value,
            } => {
                out.push(1);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                out.push(kind);
                out.extend_from_slice(&value.to_le_bytes());
            }
            Self::SetGroundSetting {
                ref dimension,
                pos,
                kind,
                value,
            } => {
                out.push(15);
                push_identifier(&mut out, dimension);
                for coord in pos {
                    out.extend_from_slice(&coord.to_le_bytes());
                }
                out.push(kind);
                out.extend_from_slice(&value.to_le_bytes());
            }
            Self::CargoClick {
                vessel_id,
                block_index,
                revision,
                from_player,
                slot,
                half,
            } => {
                out.push(2);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                out.push(u8::from(from_player));
                out.push(slot);
                out.push(u8::from(half));
                out.extend_from_slice(&revision.to_le_bytes());
            }
            Self::CargoClose => {
                out.push(3);
            }
            Self::SetNameplate {
                vessel_id,
                block_index,
                ref name,
            } => {
                out.push(6);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                push_name(&mut out, name);
            }
            Self::CloseTypewriter {
                vessel_id,
                block_index,
            } => {
                out.push(16);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
            }
            Self::TypewriterKey {
                vessel_id,
                block_index,
                key,
                pressed,
            } => {
                out.push(4);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                out.push(key);
                out.push(u8::from(pressed));
            }
            Self::SetTypewriterFrequency {
                vessel_id,
                block_index,
                key,
                slot,
                ref item_id,
            } => {
                out.push(5);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                out.push(key);
                out.push(slot);
                let bytes = item_id.as_bytes();
                let len = bytes.len().min(255) as u8;
                out.push(len);
                out.extend_from_slice(&bytes[..usize::from(len)]);
            }
            Self::ReleaseHandleGrab => out.push(14),
        }
        out
    }

    pub fn decode(data: &[u8]) -> Option<Self> {
        if data.first() != Some(&CLIENT_MSG_MAGIC) {
            return None;
        }
        let mut r = Reader(&data[1..]);
        match r.u8()? {
            16 if r.0.len() == 12 => Some(Self::CloseTypewriter {
                vessel_id: r.u64()?,
                block_index: r.u32()?,
            }),
            14 if r.0.is_empty() => Some(Self::ReleaseHandleGrab),
            15 => {
                let dimension = r.identifier()?;
                let pos = [r.i32()?, r.i32()?, r.i32()?];
                let kind = r.u8()?;
                let value = r.i32()?;
                (crate::interact::ground_range(kind)?.contains(&value) && r.0.is_empty()).then_some(
                    Self::SetGroundSetting {
                        dimension,
                        pos,
                        kind,
                        value,
                    },
                )
            }
            13 => {
                let session = r.u64()?;
                let range = match r.u8()? {
                    0 => None,
                    1 => Some(r.receiver_bounds()?),
                    _ => return None,
                };
                (session != 0 && r.0.is_empty())
                    .then_some(Self::VesselReceiverRange { session, range })
            }
            10 => {
                let (dimension, pos, range) = r.receiver_range()?;
                r.0.is_empty().then_some(Self::SetReceiverRange {
                    dimension,
                    pos,
                    range,
                })
            }
            1 => Some(Self::SetBlockSetting {
                vessel_id: r.u64()?,
                block_index: r.u32()?,
                kind: r.u8()?,
                value: r.i32()?,
            }),
            2 if matches!(r.0.len(), 15 | 23) => Some(Self::CargoClick {
                vessel_id: r.u64()?,
                block_index: r.u32()?,
                from_player: r.u8()? != 0,
                slot: r.u8()?,
                half: r.u8()? != 0,
                revision: if r.0.is_empty() { 0 } else { r.u64()? },
            }),
            3 => Some(Self::CargoClose),
            tag @ (8 | 9) if r.0.len() == if tag == 8 { 20 } else { 28 } => {
                let vessel_id = r.u64()?;
                let pos = [r.i32()?, r.i32()?, r.i32()?];
                let settings = if tag == 9 {
                    Some(create_kinetics::rules::value_box_board::Settings {
                        row: r.i32()?,
                        value: r.i32()?,
                    })
                } else {
                    None
                };
                Some(Self::Inductor {
                    vessel_id,
                    pos,
                    settings,
                })
            }
            7 if r.0.len() == 20 => Some(Self::PullAssembler {
                vessel_id: r.u64()?,
                pos: [r.i32()?, r.i32()?, r.i32()?],
            }),
            6 => Some(Self::SetNameplate {
                vessel_id: r.u64()?,
                block_index: r.u32()?,
                name: r.final_name()?,
            }),
            4 => {
                let vessel_id = r.u64()?;
                let block_index = r.u32()?;
                let key = r.u8()?;
                let pressed = r.u8()?;
                (usize::from(key) < TYPEWRITER_KEYS.len() && r.0.is_empty()).then_some(
                    Self::TypewriterKey {
                        vessel_id,
                        block_index,
                        key,
                        pressed: pressed != 0,
                    },
                )
            }
            5 => {
                let vessel_id = r.u64()?;
                let block_index = r.u32()?;
                let key = r.u8()?;
                let slot = r.u8()?;
                let len = usize::from(r.u8()?);
                let item_id = std::str::from_utf8(r.take(len)?).ok()?.to_owned();
                (usize::from(key) < TYPEWRITER_KEYS.len()
                    && slot < 2
                    && r.0.is_empty()
                    && (item_id.is_empty() || valid_typewriter_frequency(&item_id)))
                .then_some(Self::SetTypewriterFrequency {
                    vessel_id,
                    block_index,
                    key,
                    slot,
                    item_id,
                })
            }
            _ => None,
        }
    }
}

/// Compact block descriptor sent in vessel snapshots for 6-DOF client rendering & solid deck collision.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderBlock {
    pub local: Pos,
    pub block_id: String,
    /// Captured registry state for blocks with properties, e.g. a top slab.
    pub state: Option<String>,
    /// ScrollValue is block entity data, separate from the registry state.
    pub inductor_interval: Option<i32>,
    /// Raw OutputSignal used to color Simulated's redstone indicator.
    pub inductor_signal: Option<u8>,
    pub role_code: u8,
    pub facing: Facing,
    pub rgb: u32,
    pub tire: Option<TireKind>,
    pub shape: Option<Vec<[f32; 6]>>,
}

impl RenderBlock {
    /// Redstone is local to this burner. The snapshot carries its powered
    /// bit, while the pilot setting is shared and can be changed by pose updates.
    pub(crate) fn burner_heat(&self, pilot: u8) -> u8 {
        if self
            .state
            .as_deref()
            .is_some_and(|s| s.contains("powered=true"))
        {
            15
        } else {
            pilot.min(15)
        }
    }

    pub(crate) fn soulful_burner(&self, pilot: u8) -> bool {
        self.state
            .as_deref()
            .filter(|s| s.contains("variant="))
            .map_or(pilot >= 11, |s| s.contains("variant=soulful"))
    }
}

/// Selection always belongs to the base. Collision splits off a full head at contact.
pub(crate) fn dock_shape(facing: Facing, step: u8) -> Option<Vec<[f32; 6]>> {
    dock_bounds(facing, step).map(|b| vec![b])
}

pub(crate) fn dock_bounds(facing: Facing, step: u8) -> Option<[f32; 6]> {
    if step == 0 {
        return None;
    }
    let distance = aeronautics_physics::docking::extension(f32::from(step)) as f32;
    let mut bounds = [0., 0., 0., 1., 1., 1.];
    for (i, axis) in facing.unit().into_iter().enumerate() {
        if axis < 0. {
            bounds[i] -= distance;
        } else if axis > 0. {
            bounds[i + 3] += distance;
        }
    }
    Some(bounds)
}

/// Only the grid and palette color are needed for each cell in a ground diagram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiagramCell {
    pub local: Pos,
    pub rgb: u32,
}

impl From<&BlockCell> for DiagramCell {
    fn from(cell: &BlockCell) -> Self {
        Self {
            local: cell.local,
            rgb: block_rgb(&cell.id, catalog::classify(&cell.id).role),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GroundDiagram {
    pub dimension: String,
    pub origin: Pos,
    pub target_id: String,
    pub mass_kg: f64,
    pub center: Vec3,
    pub glue_zones: u32,
    pub blocks: Vec<DiagramCell>,
}

impl GroundDiagram {
    fn encode(&self, out: &mut Vec<u8>) {
        push_identifier(out, &self.dimension);
        for coord in self.origin {
            out.extend_from_slice(&coord.to_le_bytes());
        }
        push_identifier(out, &self.target_id);
        push_f64(out, self.mass_kg);
        push_vec3(out, self.center);
        out.extend_from_slice(&self.glue_zones.to_le_bytes());
        out.extend_from_slice(&(self.blocks.len() as u16).to_le_bytes());
        for block in &self.blocks {
            for coord in block.local {
                out.extend_from_slice(&coord.to_le_bytes());
            }
            out.extend_from_slice(&block.rgb.to_le_bytes());
        }
    }

    fn decode(mut r: Reader<'_>) -> Option<Self> {
        let dimension = r.identifier()?;
        let origin = [r.i32()?, r.i32()?, r.i32()?];
        let target_id = r.identifier()?;
        let mass_kg = r.f64()?;
        let center = r.vec3()?;
        let glue_zones = r.u32()?;
        let count = usize::from(r.u16()?);
        let limit = crate::server::MAX_BLOCKS;
        if !mass_kg.is_finite()
            || mass_kg <= 0.0
            || !(1..=limit).contains(&count)
            || center.iter().any(|v| v.abs() > limit as f64)
            || r.0.len() != count * 16
        {
            return None;
        }
        let mut blocks = Vec::with_capacity(count);
        let mut seen = std::collections::HashSet::with_capacity(count);
        for i in 0..count {
            let local = [r.i32()?, r.i32()?, r.i32()?];
            let rgb = r.u32()?;
            if (i == 0 && local != [0; 3])
                || local.iter().any(|c| c.unsigned_abs() as usize >= limit)
                || rgb > 0xFF_FFFF
                || !seen.insert(local)
            {
                return None;
            }
            blocks.push(DiagramCell { local, rgb });
        }
        Some(Self {
            dimension,
            origin,
            target_id,
            mass_kg,
            center,
            glue_zones,
            blocks,
        })
    }
}

/// Client -> Server pilot input & action frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PilotPacket {
    pub vessel_id: u64,
    pub input: PilotInput,
    pub action: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CannonState {
    Charging,
    Charged,
    Firing,
}

/// Server-authoritative visual state for a mounted potato cannon.
///
/// The block state remains in `RenderBlock::state`; this record carries the
/// block-entity timers and loaded item needed by the animated renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct CannonVisual {
    pub block_index: u16,
    pub charge: f32,
    pub barrel_timer: u8,
    pub state: CannonState,
    pub blocked_length: f32,
    pub item_timer: u8,
    pub item_rotation: i32,
    pub ammo: Option<String>,
}

/// Server -> Client authoritative 6-DOF vessel snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct VesselSnapshot {
    pub id: u64,
    pub dimension: String,
    pub position: Vec3,
    pub velocity: Vec3,
    pub orientation: Quat,
    pub angular_velocity: Vec3,
    pub center_of_mass: Vec3,
    pub engine_rpm: f32,
    pub burner_heat: u8,
    pub pilot_uuid: Option<u128>,
    pub pilot_seat: Option<Pos>,
    pub grabbed_by: Option<u128>,
    pub propeller_angle: f32,
    pub wheel_visuals: Vec<WheelVisualState>,
    pub telemetry: StepTelemetry,
    pub blocks: Vec<RenderBlock>,
    pub cannon_visuals: std::sync::Arc<Vec<CannonVisual>>,
    pub receiver_visuals: ReceiverVisuals,
    /// Indexed, signed generated RPM. Sent separately from the hull and shaft speeds.
    pub engine_speeds: Vec<(u16, i8)>,
    /// Output and input block indices, carried only by the separate HoseVisuals packet.
    pub hose_visuals: Vec<(u16, u16)>,
}

/// Compact per-tick server -> client delta update (omits static block list).
#[derive(Clone, Debug, PartialEq)]
pub struct VesselPoseUpdate {
    pub id: u64,
    pub position: Vec3,
    pub velocity: Vec3,
    pub orientation: Quat,
    pub angular_velocity: Vec3,
    pub engine_rpm: f32,
    pub burner_heat: u8,
    pub propeller_angle: f32,
    pub grabbed_by: Option<u128>,
    pub wheel_visuals: Vec<WheelVisualState>,
    pub telemetry: StepTelemetry,
    pub cannon_visuals: Vec<CannonVisual>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriveReading {
    pub layout: Option<aeronautics_physics::aviate::BladeLayout>,
    pub index: u16,
    /// Hull-local direction after the gyro's rate-limited correction.
    pub gyro: Option<[f32; 3]>,
    pub stroke: Option<(u16, u8)>,
    pub rpm: f32,
    pub angle: f32,
    pub stress: f32,
    pub capacity: f32,
    pub stalled: bool,
}

impl DriveReading {
    pub fn gyro_tilt(self, block: &RenderBlock) -> Option<Quat> {
        let axis = self.gyro?.map(f64::from);
        let normal = block.facing.unit();
        (block.block_id == aeronautics_physics::gyro::BEARING
            && aeronautics_physics::gyro::valid(normal, axis))
        .then(|| aeronautics_physics::gyro::rotation(normal, 0., Some(axis)))
    }

    pub fn rotation(self, partial: f32) -> f32 {
        self.angle + self.rpm * partial * std::f32::consts::TAU / 1200.0
    }

    pub fn press_offset(self, partial: f32) -> f32 {
        use create_kinetics::press;
        let Some((ticks, mode)) = self.stroke else {
            return 0.0;
        };
        let t = f32::from(ticks) + partial * press::progress_per_tick(self.rpm) as f32;
        press::head_offset(true, t) * press::Mode::from_id(mode.into()).head_travel()
    }

    pub fn mixer_pose(self, partial: f32) -> (f32, f32) {
        use create_kinetics::rules::mixer;
        let running = self.stroke.is_some();
        let ticks = i32::from(self.stroke.unwrap_or_default().0);
        let offset =
            mixer::head_offset(running, ticks, if self.rpm == 0.0 { 0.0 } else { partial });
        (
            offset,
            self.rotation(partial) * mixer::head_rotation_speed(running, ticks, 2.0),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReceiverReading {
    pub closest: f64,
    pub powered: bool,
}

impl ReceiverReading {
    fn encode(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.closest.to_le_bytes());
        out.push(u8::from(self.powered));
    }
}

/// Grid address and the two ends of a single tick, in tenths of a block.
pub type DockMotion = (aeronautics_physics::docking::Address, u8, u8);

/// Linear position and chase target of a connector's four feet.
pub type DockFoot = (aeronautics_physics::docking::Address, f32, bool);

pub(crate) fn advance_foot(value: f32, locked: bool) -> f32 {
    (value + if locked { 0.15 } else { -0.15 }).clamp(0., 1.)
}

#[derive(Clone, Debug, PartialEq)]
pub enum ServerMsg {
    DockFeet {
        dimension: String,
        feet: Vec<DockFoot>,
    },
    DockTravel {
        dimension: String,
        steps: Vec<DockMotion>,
    },
    /// A late join gets the settled locks first, then any partial positions.
    DockClamps {
        dimension: String,
        locked: bool,
        initial: bool,
        ends: Vec<aeronautics_physics::docking::Address>,
    },
    EngineSpeeds {
        vessel_id: u64,
        speeds: Vec<(u16, i8)>,
    },
    HoseVisuals {
        vessel_id: u64,
        links: Vec<(u16, u16)>,
    },
    /// Pulse a nonempty subset of the current hull's directed hose links.
    HoseFlow {
        vessel_id: u64,
        /// Source index, target index and fluid code.
        links: Vec<(u16, u16, u8)>,
    },
    /// Separate from Snapshot so clients without receiver rendering can still load the hull.
    ReceiverVisuals {
        vessel_id: u64,
        visuals: ReceiverVisuals,
    },
    OpenVesselReceiver {
        session: u64,
        dimension: String,
        range: [i32; 2],
        reading: ReceiverReading,
    },
    /// `None` invalidates a screen whose vessel or permissions have changed.
    VesselReceiverUpdate {
        session: u64,
        reading: Option<ReceiverReading>,
    },
    OpenReceiverRange {
        dimension: String,
        pos: Pos,
        range: [i32; 2],
        closest: f64,
    },
    Spring(crate::spring::Update),
    Plunger(crate::plunger::Update),
    Rope(crate::rope::Update),
    Drives {
        vessel_id: u64,
        sequence: u64,
        readings: Vec<DriveReading>,
    },
    CargoUpdate {
        vessel_id: u64,
        block_index: u32,
        revision: u64,
        slots: Vec<(u8, String, u32)>,
        player: Option<Vec<(u8, String, u32)>>,
    },
    Snapshot(VesselSnapshot),
    PoseUpdate(VesselPoseUpdate),
    Remove(u64),
    SetLocalPilot(u64),
    /// Complete passenger list. Pilot authority stays in the vessel snapshot.
    Riders {
        vessel_id: u64,
        passengers: Vec<(u128, Pos)>,
    },
    SetLocalGrab(u64),
    OpenNameplate {
        vessel_id: u64,
        block_index: u32,
        name: String,
    },
    /// A rename is independent of the vessel's geometry and motion.
    VesselName {
        vessel_id: u64,
        name: String,
    },
    Glue(crate::glue::GlueView),
    /// Geometry and live readings already travel in Snapshot and PoseUpdate.
    OpenDiagram {
        vessel_id: u64,
        block_index: u32,
        mass_kg: f64,
        glue_zones: u32,
    },
    OpenGroundDiagram(GroundDiagram),
    OpenAltitudeSensor {
        vessel_id: u64,
        block_index: u32,
        min_y: i32,
        max_y: i32,
    },
    /// The machine moved out of range, was landed, or another machine took over.
    CloseTypewriter {
        vessel_id: u64,
        block_index: u32,
    },
    OpenLinkedTypewriter {
        vessel_id: u64,
        block_index: u32,
        /// Item in the opening player's main hand, copied into a frequency slot on click.
        held_item: String,
        /// One frequency pair per `TYPEWRITER_KEYS` entry, padded with empties.
        frequencies: Vec<[String; 2]>,
    },
    OpenValueBox {
        vessel_id: u64,
        block_index: u32,
        kind: u8,
        current: i32,
        min: i32,
        max: i32,
        step: i32,
    },
    OpenGroundValueBox {
        dimension: String,
        pos: Pos,
        kind: u8,
        current: i32,
    },
    OpenCargo {
        vessel_id: u64,
        block_index: u32,
        revision: u64,
        title: String,
        cargo_slots: Vec<(u8, String, u32)>,
        player_slots: Vec<(u8, String, u32)>,
    },
}

pub fn encode_role(role: BlockRole) -> u8 {
    match role {
        BlockRole::Hull => 0,
        BlockRole::Envelope => 1,
        BlockRole::Burner => 2,
        BlockRole::Levitite => 3,
        BlockRole::Propeller => 4,
        BlockRole::GyroPropeller => 5,
        BlockRole::SteamVent => 6,
        BlockRole::Sail => 7,
        BlockRole::Engine => 8,
        BlockRole::Helm => 9,
        BlockRole::WheelMount => 10,
        BlockRole::Assembler => 11,
        BlockRole::Sensor => 12,
        BlockRole::Seat => 13,
    }
}

pub fn role_from_code(code: u8) -> BlockRole {
    match code {
        1 => BlockRole::Envelope,
        2 => BlockRole::Burner,
        3 => BlockRole::Levitite,
        4 => BlockRole::Propeller,
        5 => BlockRole::GyroPropeller,
        6 => BlockRole::SteamVent,
        7 => BlockRole::Sail,
        8 => BlockRole::Engine,
        9 => BlockRole::Helm,
        10 => BlockRole::WheelMount,
        11 => BlockRole::Assembler,
        12 => BlockRole::Sensor,
        13 => BlockRole::Seat,
        _ => BlockRole::Hull,
    }
}

fn facing_to_byte(f: Facing) -> u8 {
    match f {
        Facing::North => 0,
        Facing::South => 1,
        Facing::West => 2,
        Facing::East => 3,
        Facing::Down => 4,
        Facing::Up => 5,
    }
}

fn facing_from_byte(b: u8) -> Facing {
    match b {
        1 => Facing::South,
        2 => Facing::West,
        3 => Facing::East,
        4 => Facing::Down,
        5 => Facing::Up,
        _ => Facing::North,
    }
}

fn tire_to_byte(t: Option<TireKind>) -> u8 {
    t.map_or(0, |t| {
        TireKind::ALL
            .iter()
            .position(|&v| t == v)
            .expect("known tire") as u8
            + 1
    })
}

fn tire_from_byte(b: u8) -> Option<TireKind> {
    TireKind::ALL.get(usize::from(b.checked_sub(1)?)).copied()
}

#[test]
fn tire_ids_preserve_old_packets_and_all_compatible_wheels() {
    assert_eq!(tire_to_byte(None), 0);
    assert_eq!(tire_from_byte(0), None);
    assert_eq!(tire_from_byte(255), None);
    for (i, tire) in TireKind::ALL.into_iter().enumerate() {
        assert_eq!(tire_from_byte(i as u8 + 1), Some(tire));
        assert_eq!(tire_to_byte(Some(tire)), i as u8 + 1);
        assert_eq!(TireKind::from_item_id(tire.item_id()), Some(tire));
    }
    assert_eq!(tire_from_byte(1), Some(TireKind::Small));
    assert_eq!(tire_from_byte(2), Some(TireKind::Standard));
    assert_eq!(tire_from_byte(3), Some(TireKind::Large));
    assert_eq!(tire_from_byte(4), Some(TireKind::Monstrous));
}

fn dye_color(id: &str) -> Option<u32> {
    if id.contains("white_") {
        Some(0xEE_ECE8)
    } else if id.contains("orange_") {
        Some(0xD8_7F33)
    } else if id.contains("magenta_") {
        Some(0xB2_4CD8)
    } else if id.contains("light_blue_") {
        Some(0x66_99D8)
    } else if id.contains("yellow_") {
        Some(0xE5_E533)
    } else if id.contains("lime_") {
        Some(0x7F_CC19)
    } else if id.contains("pink_") {
        Some(0xF2_7FA5)
    } else if id.contains("light_gray_") {
        Some(0x99_9999)
    } else if id.contains("gray_") {
        Some(0x4C_4C4C)
    } else if id.contains("cyan_") {
        Some(0x4C_7F99)
    } else if id.contains("purple_") {
        Some(0x7F_3FB2)
    } else if id.contains("blue_") {
        Some(0x33_4CB2)
    } else if id.contains("brown_") {
        Some(0x66_4C33)
    } else if id.contains("green_") {
        Some(0x66_7F33)
    } else if id.contains("red_") {
        Some(0x99_3333)
    } else if id.contains("black_") {
        Some(0x28_282C)
    } else {
        None
    }
}

/// Assigns a crisp 24-bit RGB color for 6-DOF block rendering.
pub fn block_rgb(id: &str, role: BlockRole) -> u32 {
    if let Some(c) = dye_color(id) {
        return c;
    }
    match role {
        BlockRole::Envelope => 0xE6_DFD0,
        BlockRole::Burner => 0xE8_7A28,
        BlockRole::Levitite => 0x8F_5CE6,
        BlockRole::Propeller | BlockRole::GyroPropeller => 0xC9_9A4B,
        BlockRole::SteamVent => 0xB8_8446,
        BlockRole::Sail => 0xF0_E6CC,
        BlockRole::Engine => 0x7A_5238,
        BlockRole::Helm => 0xD8_A840,
        BlockRole::WheelMount => 0x3D_4048,
        BlockRole::Assembler => 0x52_88A8,
        BlockRole::Sensor => 0x9E_3A36,
        BlockRole::Seat => 0xC4_4838,
        BlockRole::Hull => {
            if id.contains("spruce") || id.contains("dark_oak") {
                0x6E_4F2E
            } else if id.contains("oak") || id.contains("wood") || id.contains("plank") {
                0xA6_8352
            } else if id.contains("brass") {
                0xC8_9B42
            } else if id.contains("copper") {
                0xB8_6846
            } else if id.contains("andesite") || id.contains("stone") {
                0x7D_8085
            } else if id.contains("glass") || id.contains("window") {
                0x9E_CDE0
            } else {
                0x8C_9098
            }
        }
    }
}

pub fn render_blocks_from(cells: &[BlockCell]) -> Vec<RenderBlock> {
    cells
        .iter()
        .map(|cell| {
            let role = catalog::classify(&cell.id).role;
            RenderBlock {
                local: cell.local,
                block_id: cell.id.clone(),
                state: None,
                inductor_interval: (cell.id == crate::server::inductor::BLOCK)
                    .then(|| cell.machine.as_ref().and_then(|m| m.target))
                    .flatten(),
                inductor_signal: None,
                role_code: encode_role(role),
                facing: cell.facing,
                rgb: block_rgb(&cell.id, role),
                tire: cell.tire,
                shape: cell.shape.clone(),
            }
        })
        .collect()
}

pub fn snapshot_from(
    vessel: &RigidContraption,
    dimension: &str,
    pilot_uuid: Option<u128>,
    telemetry: StepTelemetry,
) -> VesselSnapshot {
    VesselSnapshot {
        id: vessel.id,
        dimension: dimension.to_owned(),
        position: vessel.position,
        velocity: vessel.velocity,
        orientation: vessel.orientation,
        angular_velocity: vessel.angular_velocity,
        center_of_mass: vessel.mass.center_of_mass,
        engine_rpm: vessel.engine_rpm,
        burner_heat: vessel.burner_heat,
        pilot_uuid,
        pilot_seat: None,
        grabbed_by: None,
        propeller_angle: vessel.propeller_angle,
        wheel_visuals: vessel.wheel_visuals.clone(),
        telemetry,
        blocks: render_blocks_from(&vessel.blocks),
        cannon_visuals: Default::default(),
        receiver_visuals: ReceiverVisuals::new(),
        engine_speeds: Vec::new(),
        hose_visuals: Vec::new(),
    }
}

impl PilotPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(31);
        // Legacy packets start with the little-endian id. Escape only ids
        // whose low byte is also the discriminator for a structured UI message.
        if self.vessel_id as u8 == CLIENT_MSG_MAGIC {
            out.push(0);
        }
        out.extend_from_slice(&self.vessel_id.to_le_bytes());
        out.extend_from_slice(&self.input.throttle.to_le_bytes());
        out.extend_from_slice(&self.input.pitch.to_le_bytes());
        out.extend_from_slice(&self.input.yaw.to_le_bytes());
        out.extend_from_slice(&self.input.roll.to_le_bytes());
        out.extend_from_slice(&self.input.vertical.to_le_bytes());
        out.push(u8::from(self.input.brake));
        out.push(self.action);
        out
    }

    pub fn decode(data: &[u8]) -> Option<Self> {
        let data = match data {
            [0, CLIENT_MSG_MAGIC, ..] if data.len() == 31 => &data[1..],
            [first, ..] if data.len() == 30 && *first != CLIENT_MSG_MAGIC => data,
            _ => return None,
        };
        let vessel_id = u64::from_le_bytes(data[0..8].try_into().ok()?);
        let f = |i: usize| -> Option<f32> {
            let value = f32::from_le_bytes(data[i..i + 4].try_into().ok()?);
            value.is_finite().then_some(value)
        };
        let input = PilotInput {
            throttle: f(8)?,
            pitch: f(12)?,
            yaw: f(16)?,
            roll: f(20)?,
            vertical: f(24)?,
            brake: data[28] != 0,
        }
        .clamped();
        Some(Self {
            vessel_id,
            input,
            action: data[29],
        })
    }
}

fn push_f64(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_vec3(out: &mut Vec<u8>, v: Vec3) {
    push_f64(out, v[0]);
    push_f64(out, v[1]);
    push_f64(out, v[2]);
}

fn push_telemetry(out: &mut Vec<u8>, t: &StepTelemetry) {
    push_f64(out, t.altitude);
    push_f64(out, t.speed_mps);
    push_f64(out, t.vertical_speed);
    push_f64(out, t.lift_ratio);
    out.extend_from_slice(&t.throttle.to_le_bytes());
    push_f64(out, t.yaw_deg);
    push_f64(out, t.pitch_deg);
    push_f64(out, t.roll_deg);
    out.push(u8::from(t.grounded));
}

fn push_wheels(out: &mut Vec<u8>, wheels: &[WheelVisualState]) {
    let wheel_count = wheels.len().min(512) as u32;
    out.extend_from_slice(&wheel_count.to_le_bytes());
    for w in wheels.iter().take(wheel_count as usize) {
        for c in w.local {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.extend_from_slice(&w.compression.to_le_bytes());
        out.extend_from_slice(&w.rest_length.to_le_bytes());
        out.extend_from_slice(&w.steer_rad.to_le_bytes());
        out.extend_from_slice(&w.spin_rad.to_le_bytes());
        out.push(u8::from(w.grounded));
    }
}

fn push_identifier(out: &mut Vec<u8>, id: &str) {
    out.extend_from_slice(&(id.len() as u16).to_le_bytes());
    out.extend_from_slice(id.as_bytes());
}

fn push_receiver_range(out: &mut Vec<u8>, dimension: &str, pos: Pos, range: [i32; 2]) {
    push_identifier(out, dimension);
    for value in pos.into_iter().chain(range) {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let head = self.0.get(..n)?;
        self.0 = &self.0[n..];
        Some(head)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn final_name(&mut self) -> Option<String> {
        let len = usize::from(self.u8()?);
        let name = std::str::from_utf8(self.take(len)?).ok()?;
        (self.0.is_empty() && valid_name(name)).then(|| name.to_owned())
    }
    fn identifier(&mut self) -> Option<String> {
        let len = usize::from(self.u16()?);
        let id = std::str::from_utf8(self.take(len)?).ok()?;
        mod_api::Identifier::parse(id).ok()?;
        Some(id.to_owned())
    }
    fn receiver_bounds(&mut self) -> Option<[i32; 2]> {
        let range = [self.i32()?, self.i32()?];
        crate::server::receiver::valid(range).then_some(range)
    }
    fn receiver_range(&mut self) -> Option<(String, Pos, [i32; 2])> {
        let dimension = self.identifier()?;
        let pos = [self.i32()?, self.i32()?, self.i32()?];
        Some((dimension, pos, self.receiver_bounds()?))
    }
    fn receiver_distance(&mut self) -> Option<f64> {
        let closest = self.f64()?;
        (0.0..=f64::from(crate::server::receiver::RANGE_LIMIT))
            .contains(&closest)
            .then_some(closest)
    }
    fn receiver_reading(&mut self) -> Option<ReceiverReading> {
        let closest = self.receiver_distance()?;
        let powered = self.u8()?;
        (powered <= 1).then_some(ReceiverReading {
            closest,
            powered: powered != 0,
        })
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn u128(&mut self) -> Option<u128> {
        Some(u128::from_le_bytes(self.take(16)?.try_into().ok()?))
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn f64(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn vec3(&mut self) -> Option<Vec3> {
        let v = [self.f64()?, self.f64()?, self.f64()?];
        v.iter().all(|x| x.is_finite()).then_some(v)
    }
    fn quat(&mut self) -> Option<Quat> {
        let q = [self.f64()?, self.f64()?, self.f64()?, self.f64()?];
        q.iter().all(|x| x.is_finite()).then_some(q)
    }
    fn telemetry(&mut self) -> Option<StepTelemetry> {
        let altitude = self.f64()?;
        let speed_mps = self.f64()?;
        let vertical_speed = self.f64()?;
        let lift_ratio = self.f64()?;
        let throttle = self.f32()?;
        let yaw_deg = self.f64()?;
        let pitch_deg = self.f64()?;
        let roll_deg = self.f64()?;
        let grounded = self.u8()? != 0;
        if ![
            altitude,
            speed_mps,
            vertical_speed,
            lift_ratio,
            yaw_deg,
            pitch_deg,
            roll_deg,
        ]
        .iter()
        .all(|v| v.is_finite())
            || !throttle.is_finite()
        {
            return None;
        }
        Some(StepTelemetry {
            altitude,
            speed_mps,
            vertical_speed,
            lift_ratio,
            throttle,
            yaw_deg,
            pitch_deg,
            roll_deg,
            grounded,
        })
    }
    fn wheels(&mut self) -> Option<Vec<WheelVisualState>> {
        let wheel_count = (self.u32()? as usize).min(512);
        let mut out = Vec::with_capacity(wheel_count);
        for _ in 0..wheel_count {
            let local = [self.i32()?, self.i32()?, self.i32()?];
            let compression = self.f32()?;
            let rest_length = self.f32()?;
            let steer_rad = self.f32()?;
            let spin_rad = self.f32()?;
            let grounded = self.u8()? != 0;
            if ![compression, rest_length, steer_rad, spin_rad]
                .iter()
                .all(|v| v.is_finite())
            {
                return None;
            }
            out.push(WheelVisualState {
                local,
                compression,
                rest_length,
                steer_rad,
                spin_rad,
                grounded,
            });
        }
        Some(out)
    }
}

pub(crate) fn cannons_match_blocks(visuals: &[CannonVisual], blocks: &[RenderBlock]) -> bool {
    visuals.iter().all(|c| {
        blocks
            .get(usize::from(c.block_index))
            .is_some_and(|b| b.block_id == crate::CANNON)
    })
}

/// A hook can receive and send, but each of its ports can occur only once.
pub(crate) fn valid_hose_indices(links: &[(u16, u16)]) -> bool {
    let mut occupied = [0u8; crate::server::MAX_BLOCKS];
    for &(from, to) in links {
        let (a, b) = (usize::from(from), usize::from(to));
        if a == b || a.max(b) >= occupied.len() || occupied[a] & 1 != 0 || occupied[b] & 2 != 0 {
            return false;
        }
        occupied[a] |= 1;
        occupied[b] |= 2;
    }
    true
}

fn push_cannon_visuals(out: &mut Vec<u8>, visuals: &[CannonVisual]) {
    if visuals.is_empty() {
        return;
    }
    out.extend_from_slice(&EXTRA_CANNON.to_le_bytes());
    let count = visuals.len().min(crate::server::MAX_BLOCKS) as u16;
    out.extend_from_slice(&count.to_le_bytes());
    for visual in visuals.iter().take(usize::from(count)) {
        out.extend_from_slice(&visual.block_index.to_le_bytes());
        out.extend_from_slice(&visual.charge.to_le_bytes());
        out.push(visual.barrel_timer);
        out.push(visual.state as u8);
        out.extend_from_slice(&visual.blocked_length.to_le_bytes());
        out.push(visual.item_timer);
        out.extend_from_slice(&visual.item_rotation.to_le_bytes());
        match &visual.ammo {
            Some(ammo) => {
                let bytes = ammo.as_bytes();
                let len = bytes.len().min(255) as u8;
                out.push(len);
                out.extend_from_slice(&bytes[..usize::from(len)]);
            }
            None => out.push(0),
        }
    }
}

fn read_cannon_visuals_body(r: &mut Reader<'_>) -> Option<Vec<CannonVisual>> {
    let count = usize::from(r.u16()?);
    // Each entry occupies 18 bytes plus the optional ammo identifier.
    if !(1..=crate::server::MAX_BLOCKS).contains(&count) || count > r.0.len() / 18 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    let mut previous = None;
    for _ in 0..count {
        let block_index = r.u16()?;
        let charge = r.f32()?;
        let barrel_timer = r.u8()?;
        let state = match r.u8()? {
            0 => CannonState::Charging,
            1 => CannonState::Charged,
            2 => CannonState::Firing,
            _ => return None,
        };
        let blocked_length = r.f32()?;
        let item_timer = r.u8()?;
        let item_rotation = r.i32()?;
        let ammo_len = usize::from(r.u8()?);
        let ammo = if ammo_len == 0 {
            None
        } else {
            let id = std::str::from_utf8(r.take(ammo_len)?).ok()?;
            create_kinetics::rules::potato_cannon::type_for(id)?;
            Some(id.to_owned())
        };
        if previous.is_some_and(|index| index >= block_index)
            || usize::from(block_index) >= crate::server::MAX_BLOCKS
            || !(0.0..=1.0).contains(&charge)
            || barrel_timer > 100
            || !(0.0..=2.0).contains(&blocked_length)
            || item_timer > 20
            || !(-1..=9999).contains(&item_rotation)
        {
            return None;
        }
        previous = Some(block_index);
        out.push(CannonVisual {
            block_index,
            charge,
            barrel_timer,
            state,
            blocked_length,
            item_timer,
            item_rotation,
            ammo,
        });
    }
    Some(out)
}

impl ServerMsg {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            ServerMsg::DockFeet { dimension, feet } => {
                out.push(34);
                push_identifier(&mut out, dimension);
                for &((grid, pos), value, locked) in feet {
                    out.extend_from_slice(&grid.to_le_bytes());
                    for coord in pos {
                        out.extend_from_slice(&coord.to_le_bytes());
                    }
                    out.extend_from_slice(&value.to_le_bytes());
                    out.push(u8::from(locked));
                }
            }
            ServerMsg::DockTravel { dimension, steps } => {
                out.push(33);
                push_identifier(&mut out, dimension);
                for &((grid, pos), from, to) in steps {
                    out.extend_from_slice(&grid.to_le_bytes());
                    for coord in pos {
                        out.extend_from_slice(&coord.to_le_bytes());
                    }
                    out.extend_from_slice(&[from, to]);
                }
            }
            ServerMsg::DockClamps {
                dimension,
                locked,
                initial,
                ends,
            } => {
                out.push(32);
                push_identifier(&mut out, dimension);
                out.push(u8::from(*locked) | (u8::from(*initial) << 1));
                for &(grid, pos) in ends {
                    out.extend_from_slice(&grid.to_le_bytes());
                    for coord in pos {
                        out.extend_from_slice(&coord.to_le_bytes());
                    }
                }
            }
            ServerMsg::HoseVisuals { vessel_id, links } => {
                out.push(HOSE_VISUALS_TAG);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                for &(from, to) in links {
                    out.extend_from_slice(&from.to_le_bytes());
                    out.extend_from_slice(&to.to_le_bytes());
                }
            }
            ServerMsg::HoseFlow { vessel_id, links } => {
                out.push(HOSE_FLOW_TAG);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                for &(from, to, fluid) in links {
                    out.extend_from_slice(&from.to_le_bytes());
                    out.extend_from_slice(&to.to_le_bytes());
                    out.push(fluid);
                }
            }
            ServerMsg::EngineSpeeds { vessel_id, speeds } => {
                out.push(31);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                for &(index, rpm) in speeds {
                    out.extend_from_slice(&index.to_le_bytes());
                    out.push(rpm as u8);
                }
            }
            ServerMsg::ReceiverVisuals { vessel_id, visuals } => {
                out.push(28);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                receivers::encode(&mut out, visuals);
            }
            ServerMsg::OpenVesselReceiver {
                session,
                dimension,
                range,
                reading,
            } => {
                out.push(26);
                out.extend_from_slice(&session.to_le_bytes());
                push_identifier(&mut out, dimension);
                for value in range {
                    out.extend_from_slice(&value.to_le_bytes());
                }
                reading.encode(&mut out);
            }
            ServerMsg::VesselReceiverUpdate { session, reading } => {
                out.push(27);
                out.extend_from_slice(&session.to_le_bytes());
                out.push(u8::from(reading.is_some()));
                if let Some(value) = reading {
                    value.encode(&mut out);
                }
            }
            ServerMsg::OpenReceiverRange {
                dimension,
                pos,
                range,
                closest,
            } => {
                out.push(23);
                push_receiver_range(&mut out, dimension, *pos, *range);
                out.extend_from_slice(&closest.to_le_bytes());
            }
            ServerMsg::Drives {
                vessel_id,
                sequence,
                readings,
            } => {
                // Preserve the fixed-size tag for vessels without a gyro. On
                // tag 22 bit 1 adds one direction after this drive's stroke.
                out.push(if readings.iter().any(|r| r.layout.is_some()) {
                    36
                } else if readings.iter().any(|r| r.gyro.is_some()) {
                    22
                } else {
                    16
                });
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&sequence.to_le_bytes());
                for r in readings {
                    out.extend_from_slice(&r.index.to_le_bytes());
                    for value in [r.rpm, r.angle, r.stress, r.capacity] {
                        out.extend_from_slice(&value.to_le_bytes());
                    }
                    out.push(
                        u8::from(r.stalled)
                            | (u8::from(r.gyro.is_some()) << 1)
                            | (u8::from(r.layout.is_some()) << 2),
                    );
                    let stroke = r
                        .stroke
                        .map_or(0, |(ticks, mode)| (ticks + 1) | (u16::from(mode) << 12));
                    out.extend_from_slice(&stroke.to_le_bytes());
                    if let Some(axis) = r.gyro {
                        for value in axis {
                            out.extend_from_slice(&value.to_le_bytes());
                        }
                    }
                    if let Some(layout) = r.layout {
                        let count = layout.sizes.iter().take_while(|&&s| s != 0).count();
                        out.extend_from_slice(&[layout.pitch as u8, layout.rear, count as u8]);
                        out.extend_from_slice(&layout.sizes[..count]);
                    }
                }
            }
            ServerMsg::CargoUpdate {
                vessel_id,
                block_index,
                revision,
                slots,
                player,
            } => {
                out.push(17);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                out.extend_from_slice(&revision.to_le_bytes());
                serde_json::to_writer(&mut out, &(slots, player)).expect("serializable slot lists");
            }
            ServerMsg::Plunger(update) => {
                out.push(20);
                serde_json::to_writer(&mut out, update).expect("serializable plunger update");
            }
            ServerMsg::Rope(update) => {
                out.push(19);
                serde_json::to_writer(&mut out, update).expect("serializable rope update");
            }
            ServerMsg::Spring(update) => {
                out.push(18);
                serde_json::to_writer(&mut out, update).expect("serializable spring update");
            }
            ServerMsg::Glue(view) => {
                out.push(3);
                serde_json::to_writer(&mut out, view).expect("serializable glue coordinates");
            }
            ServerMsg::Remove(id) => {
                out.push(0);
                out.extend_from_slice(&id.to_le_bytes());
            }
            ServerMsg::OpenDiagram {
                vessel_id,
                block_index,
                mass_kg,
                glue_zones,
            } => {
                out.push(9);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                push_f64(&mut out, *mass_kg);
                out.extend_from_slice(&glue_zones.to_le_bytes());
            }
            ServerMsg::OpenGroundDiagram(diagram) => {
                out.push(30);
                diagram.encode(&mut out);
            }
            ServerMsg::OpenNameplate {
                vessel_id,
                block_index,
                name,
            } => {
                out.push(12);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                push_name(&mut out, name);
            }
            ServerMsg::VesselName { vessel_id, name } => {
                out.push(13);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                push_name(&mut out, name);
            }
            ServerMsg::OpenAltitudeSensor {
                vessel_id,
                block_index,
                min_y,
                max_y,
            } => {
                out.push(10);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                out.extend_from_slice(&min_y.to_le_bytes());
                out.extend_from_slice(&max_y.to_le_bytes());
            }
            ServerMsg::CloseTypewriter {
                vessel_id,
                block_index,
            } => {
                out.push(35);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
            }
            ServerMsg::OpenLinkedTypewriter {
                vessel_id,
                block_index,
                held_item,
                frequencies,
            } => {
                out.push(11);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                let push_id = |dst: &mut Vec<u8>, id: &str| {
                    let bytes = id.as_bytes();
                    let len = bytes.len().min(255) as u8;
                    dst.push(len);
                    dst.extend_from_slice(&bytes[..usize::from(len)]);
                };
                push_id(&mut out, held_item);
                let count = frequencies.len().min(TYPEWRITER_KEYS.len()) as u8;
                out.push(count);
                for pair in frequencies.iter().take(usize::from(count)) {
                    push_id(&mut out, &pair[0]);
                    push_id(&mut out, &pair[1]);
                }
            }
            ServerMsg::OpenValueBox {
                vessel_id,
                block_index,
                kind,
                current,
                min,
                max,
                step,
            } => {
                out.push(7);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                out.push(*kind);
                out.extend_from_slice(&current.to_le_bytes());
                out.extend_from_slice(&min.to_le_bytes());
                out.extend_from_slice(&max.to_le_bytes());
                out.extend_from_slice(&step.to_le_bytes());
            }
            ServerMsg::OpenGroundValueBox {
                dimension,
                pos,
                kind,
                current,
            } => {
                out.push(29);
                push_identifier(&mut out, dimension);
                for coord in pos {
                    out.extend_from_slice(&coord.to_le_bytes());
                }
                out.push(*kind);
                out.extend_from_slice(&current.to_le_bytes());
            }
            ServerMsg::OpenCargo {
                vessel_id,
                block_index,
                revision,
                title,
                cargo_slots,
                player_slots,
            } => {
                out.push(8);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&block_index.to_le_bytes());
                let t = title.as_bytes();
                let tlen = t.len().min(255) as u8;
                out.push(tlen);
                out.extend_from_slice(&t[..usize::from(tlen)]);
                let push_slots = |dst: &mut Vec<u8>, list: &[(u8, String, u32)]| {
                    let len = list.len().min(64) as u8;
                    dst.push(len);
                    for (slot, id, count) in list.iter().take(usize::from(len)) {
                        dst.push(*slot);
                        let ib = id.as_bytes();
                        let ilen = ib.len().min(255) as u8;
                        dst.push(ilen);
                        dst.extend_from_slice(&ib[..usize::from(ilen)]);
                        dst.extend_from_slice(&count.to_le_bytes());
                    }
                };
                push_slots(&mut out, cargo_slots);
                push_slots(&mut out, player_slots);
                out.extend_from_slice(&revision.to_le_bytes());
            }
            ServerMsg::Riders {
                vessel_id,
                passengers,
            } => {
                out.push(21);
                out.extend_from_slice(&vessel_id.to_le_bytes());
                out.extend_from_slice(&(passengers.len() as u16).to_le_bytes());
                for (uuid, seat) in passengers {
                    out.extend_from_slice(&uuid.to_le_bytes());
                    for coord in seat {
                        out.extend_from_slice(&coord.to_le_bytes());
                    }
                }
            }
            ServerMsg::SetLocalPilot(id) => {
                out.push(2);
                out.extend_from_slice(&id.to_le_bytes());
            }
            ServerMsg::SetLocalGrab(id) => {
                out.push(5);
                out.extend_from_slice(&id.to_le_bytes());
            }
            ServerMsg::PoseUpdate(p) => {
                out.push(4);
                out.extend_from_slice(&p.id.to_le_bytes());
                push_vec3(&mut out, p.position);
                push_vec3(&mut out, p.velocity);
                for q in p.orientation {
                    push_f64(&mut out, q);
                }
                push_vec3(&mut out, p.angular_velocity);
                out.extend_from_slice(&p.engine_rpm.to_le_bytes());
                out.push(p.burner_heat);
                out.extend_from_slice(&p.propeller_angle.to_le_bytes());
                match p.grabbed_by {
                    Some(u) => {
                        out.push(1);
                        out.extend_from_slice(&u.to_le_bytes());
                    }
                    None => out.push(0),
                }
                push_telemetry(&mut out, &p.telemetry);
                push_wheels(&mut out, &p.wheel_visuals);
                push_cannon_visuals(&mut out, &p.cannon_visuals);
            }
            ServerMsg::Snapshot(s) => {
                out.push(1);
                out.extend_from_slice(&s.id.to_le_bytes());
                let dim = s.dimension.as_bytes();
                let dim_len = (dim.len().min(255)) as u8;
                out.push(dim_len);
                out.extend_from_slice(&dim[..dim_len as usize]);
                push_vec3(&mut out, s.position);
                push_vec3(&mut out, s.velocity);
                for q in s.orientation {
                    push_f64(&mut out, q);
                }
                push_vec3(&mut out, s.angular_velocity);
                push_vec3(&mut out, s.center_of_mass);
                out.extend_from_slice(&s.engine_rpm.to_le_bytes());
                out.push(s.burner_heat);
                match s.pilot_uuid {
                    Some(u) => {
                        out.push(1);
                        out.extend_from_slice(&u.to_le_bytes());
                    }
                    None => out.push(0),
                }
                push_telemetry(&mut out, &s.telemetry);

                let count = s.blocks.len().min(4096) as u32;
                out.extend_from_slice(&count.to_le_bytes());
                for b in s.blocks.iter().take(count as usize) {
                    for c in b.local {
                        out.extend_from_slice(&c.to_le_bytes());
                    }
                    let id_bytes = b.block_id.as_bytes();
                    let id_len = id_bytes.len().min(255) as u8;
                    out.push(id_len);
                    out.extend_from_slice(&id_bytes[..id_len as usize]);
                    out.push(b.role_code);
                    out.push(facing_to_byte(b.facing));
                    out.extend_from_slice(&b.rgb.to_le_bytes());
                    out.push(tire_to_byte(b.tire));
                }
                // Older clients stop after the block list. Each extra record has an
                // index and length: boxes by default, a UTF-8 state when flagged.
                for (i, b) in s.blocks.iter().take(count as usize).enumerate() {
                    if let Some(ticks) = b.inductor_interval {
                        out.extend_from_slice(&EXTRA_INDUCTOR.to_le_bytes());
                        out.extend_from_slice(&(i as u32).to_le_bytes());
                        out.extend_from_slice(&ticks.to_le_bytes());
                    }
                    if let Some(signal) = b.inductor_signal {
                        out.extend_from_slice(&EXTRA_INDUCTOR_SIGNAL.to_le_bytes());
                        out.extend_from_slice(&(i as u32).to_le_bytes());
                        out.push(signal);
                    }
                    if let Some(state) = &b.state {
                        out.extend_from_slice(&((i as u32) | STATE_RECORD).to_le_bytes());
                        out.extend_from_slice(&(state.len() as u32).to_le_bytes());
                        out.extend_from_slice(state.as_bytes());
                    }
                    if let Some(boxes) = &b.shape {
                        out.extend_from_slice(&(i as u32).to_le_bytes());
                        out.extend_from_slice(&(boxes.len() as u32).to_le_bytes());
                        for coords in boxes {
                            for n in coords {
                                out.extend_from_slice(&n.to_le_bytes());
                            }
                        }
                    }
                }
                out.extend_from_slice(&EXTRA_VESSEL_ANIM.to_le_bytes());
                out.extend_from_slice(&s.propeller_angle.to_le_bytes());
                match s.pilot_seat {
                    Some(seat) => {
                        out.push(1);
                        for c in seat {
                            out.extend_from_slice(&c.to_le_bytes());
                        }
                    }
                    None => out.push(0),
                }
                push_wheels(&mut out, &s.wheel_visuals);
                if let Some(grabber) = s.grabbed_by {
                    out.extend_from_slice(&EXTRA_VESSEL_GRAB.to_le_bytes());
                    out.extend_from_slice(&grabber.to_le_bytes());
                }
                push_cannon_visuals(&mut out, &s.cannon_visuals);
            }
        }
        out
    }

    pub fn decode(data: &[u8]) -> Option<Self> {
        let mut r = Reader(data);
        match r.u8()? {
            tag @ (HOSE_VISUALS_TAG | HOSE_FLOW_TAG) => {
                let vessel_id = r.u64()?;
                let size = if tag == HOSE_FLOW_TAG { 5 } else { 4 };
                if vessel_id == 0
                    || r.0.is_empty()
                    || r.0.len() > size * crate::server::MAX_BLOCKS
                    || !r.0.len().is_multiple_of(size)
                {
                    return None;
                }
                let mut links = Vec::with_capacity(r.0.len() / size);
                let mut fluids = Vec::new();
                while !r.0.is_empty() {
                    links.push((r.u16()?, r.u16()?));
                    if tag == HOSE_FLOW_TAG {
                        fluids.push(r.u8().filter(|&code| code <= 5)?);
                    }
                }
                if !valid_hose_indices(&links) {
                    return None;
                }
                Some(if tag == HOSE_FLOW_TAG {
                    let links = links.into_iter().zip(fluids);
                    Self::HoseFlow {
                        vessel_id,
                        links: links.map(|((a, b), fluid)| (a, b, fluid)).collect(),
                    }
                } else {
                    Self::HoseVisuals { vessel_id, links }
                })
            }
            35 if r.0.len() == 12 => Some(Self::CloseTypewriter {
                vessel_id: r.u64()?,
                block_index: r.u32()?,
            }),
            34 => {
                let dimension = r.identifier()?;
                if r.0.is_empty() || r.0.len() > 25 * 512 || !r.0.len().is_multiple_of(25) {
                    return None;
                }
                let mut feet = Vec::<DockFoot>::with_capacity(r.0.len() / 25);
                while !r.0.is_empty() {
                    let end = (r.u64()?, [r.i32()?, r.i32()?, r.i32()?]);
                    let value = r.f32()?;
                    let locked = r.u8()?;
                    if !(0.0..=1.0).contains(&value)
                        || locked > 1
                        || feet.last().is_some_and(|prev| prev.0 >= end)
                    {
                        return None;
                    }
                    feet.push((end, value, locked != 0));
                }
                Some(Self::DockFeet { dimension, feet })
            }
            33 => {
                let dimension = r.identifier()?;
                if r.0.is_empty() || r.0.len() > 22 * 512 || !r.0.len().is_multiple_of(22) {
                    return None;
                }
                let mut steps = Vec::<DockMotion>::with_capacity(r.0.len() / 22);
                while !r.0.is_empty() {
                    let end = (r.u64()?, [r.i32()?, r.i32()?, r.i32()?]);
                    let (from, to) = (r.u8()?, r.u8()?);
                    if from.max(to) > 10
                        || from.abs_diff(to) > 1
                        || steps.last().is_some_and(|prev| prev.0 >= end)
                    {
                        return None;
                    }
                    steps.push((end, from, to));
                }
                Some(Self::DockTravel { dimension, steps })
            }
            32 => {
                let dimension = r.identifier()?;
                let flags = r.u8()?;
                if !matches!(flags, 0 | 1 | 3)
                    || r.0.is_empty()
                    || r.0.len() > 20 * 512
                    || !r.0.len().is_multiple_of(20)
                {
                    return None;
                }
                let mut ends = Vec::with_capacity(r.0.len() / 20);
                while !r.0.is_empty() {
                    let end = (r.u64()?, [r.i32()?, r.i32()?, r.i32()?]);
                    if ends.last().is_some_and(|prev| *prev >= end) {
                        return None;
                    }
                    ends.push(end);
                }
                Some(Self::DockClamps {
                    dimension,
                    locked: flags & 1 != 0,
                    initial: flags & 2 != 0,
                    ends,
                })
            }
            31 => {
                let vessel_id = r.u64()?;
                if r.0.is_empty() || r.0.len() > 3 * 2048 || !r.0.len().is_multiple_of(3) {
                    return None;
                }
                let mut speeds = Vec::with_capacity(r.0.len() / 3);
                while !r.0.is_empty() {
                    let index = u16::from_le_bytes(r.take(2)?.try_into().ok()?);
                    let rpm = r.u8()? as i8;
                    if index >= 2048
                        || !matches!(rpm, -64 | -32 | 0 | 32 | 64)
                        || speeds.last().is_some_and(|&(last, _)| last >= index)
                    {
                        return None;
                    }
                    speeds.push((index, rpm));
                }
                Some(Self::EngineSpeeds { vessel_id, speeds })
            }
            30 => GroundDiagram::decode(r).map(Self::OpenGroundDiagram),
            29 => {
                let dimension = r.identifier()?;
                let pos = [r.i32()?, r.i32()?, r.i32()?];
                let kind = r.u8()?;
                let current = r.i32()?;
                (crate::interact::ground_range(kind)?.contains(&current) && r.0.is_empty())
                    .then_some(ServerMsg::OpenGroundValueBox {
                        dimension,
                        pos,
                        kind,
                        current,
                    })
            }
            28 => receivers::decode(r),
            26 => {
                let session = r.u64()?;
                let dimension = r.identifier()?;
                let range = r.receiver_bounds()?;
                let reading = r.receiver_reading()?;
                (session != 0 && r.0.is_empty()).then_some(Self::OpenVesselReceiver {
                    session,
                    dimension,
                    range,
                    reading,
                })
            }
            27 => {
                let session = r.u64()?;
                let reading = match r.u8()? {
                    0 => None,
                    1 => Some(r.receiver_reading()?),
                    _ => return None,
                };
                (session != 0 && r.0.is_empty())
                    .then_some(Self::VesselReceiverUpdate { session, reading })
            }
            23 => {
                let (dimension, pos, range) = r.receiver_range()?;
                let closest = r.receiver_distance()?;
                r.0.is_empty().then_some(Self::OpenReceiverRange {
                    dimension,
                    pos,
                    range,
                    closest,
                })
            }
            21 => {
                let vessel_id = r.u64()?;
                let count = usize::from(u16::from_le_bytes(r.take(2)?.try_into().ok()?));
                if vessel_id == 0 || count > 2048 || r.0.len() != count * 28 {
                    return None;
                }
                let mut passengers = Vec::with_capacity(count);
                let mut seen = std::collections::HashSet::new();
                let mut seats = std::collections::HashSet::new();
                for _ in 0..count {
                    let uuid = r.u128()?;
                    let seat = [r.i32()?, r.i32()?, r.i32()?];
                    if !seen.insert(uuid) || !seats.insert(seat) {
                        return None;
                    }
                    passengers.push((uuid, seat));
                }
                Some(Self::Riders {
                    vessel_id,
                    passengers,
                })
            }
            20 if r.0.len() <= 2048 => {
                let update: crate::plunger::Update = serde_json::from_slice(r.0).ok()?;
                update.valid().then_some(Self::Plunger(update))
            }
            19 if r.0.len() <= 2048 => {
                let update: crate::rope::Update = serde_json::from_slice(r.0).ok()?;
                update.valid().then_some(Self::Rope(update))
            }
            18 if r.0.len() <= 2048 => {
                let update: crate::spring::Update = serde_json::from_slice(r.0).ok()?;
                update.valid().then_some(Self::Spring(update))
            }
            tag @ (14 | 16 | 22 | 36) => {
                let vessel_id = r.u64()?;
                // Tag 14 predates machine strokes. Never infer the layout from
                // a length divisible by both record sizes.
                let (sequence, record) = if tag == 14 { (0, 19) } else { (r.u64()?, 21) };
                let limit = if tag == 36 {
                    52
                } else if tag == 22 {
                    33
                } else {
                    record
                };
                if r.0.len() > 2048 * limit || (tag < 22 && !r.0.len().is_multiple_of(record)) {
                    return None;
                }
                let mut readings = Vec::with_capacity((r.0.len() / record).min(2048));
                let mut prev = None;
                while !r.0.is_empty() {
                    let index = u16::from_le_bytes(r.take(2)?.try_into().ok()?);
                    let rpm = r.f32()?;
                    let angle = r.f32()?;
                    let stress = r.f32()?;
                    let capacity = r.f32()?;
                    let flag = r.u8()?;
                    let raw = if tag == 14 {
                        0
                    } else {
                        u16::from_le_bytes(r.take(2)?.try_into().ok()?)
                    };
                    let stroke = match (raw & 4095, raw >> 12) {
                        (0, 0) => None,
                        (ticks @ 1..=301, mode @ 0..=2) => Some((ticks - 1, mode as u8)),
                        _ => return None,
                    };
                    let gyro = if tag >= 22 && flag & 2 != 0 {
                        let axis = [r.f32()?, r.f32()?, r.f32()?];
                        let len_sq = axis.iter().map(|n| n * n).sum::<f32>();
                        if !(0.99999..=1.00001).contains(&len_sq) {
                            return None;
                        }
                        Some(axis)
                    } else {
                        None
                    };
                    let layout = if tag == 36 && flag & 4 != 0 {
                        let pitch = r.u8()? as i8;
                        let rear = r.u8()?;
                        let count = r.u8()?;
                        if !(-90..=90).contains(&pitch)
                            || count == 0
                            || rear > 8
                            || count < rear
                            || count - rear > 8
                        {
                            return None;
                        }
                        let mut sizes = [0; 16];
                        let slice = &mut sizes[..usize::from(count)];
                        slice.copy_from_slice(r.take(slice.len())?);
                        if slice.iter().any(|v| !(1..=4).contains(v)) {
                            return None;
                        }
                        Some(aeronautics_physics::aviate::BladeLayout { pitch, rear, sizes })
                    } else {
                        None
                    };
                    if index >= 2048
                        || prev.is_some_and(|p| p >= index)
                        || flag
                            > (if tag == 36 {
                                7
                            } else if tag == 22 {
                                3
                            } else {
                                1
                            })
                        || !(-256.01..=256.01).contains(&rpm)
                        || !(0.0..=std::f32::consts::TAU).contains(&angle)
                        || !stress.is_finite()
                        || stress < 0.
                        || !capacity.is_finite()
                        || capacity < 0.
                    {
                        return None;
                    }
                    prev = Some(index);
                    readings.push(DriveReading {
                        layout,
                        index,
                        rpm,
                        angle,
                        stroke,
                        stress,
                        capacity,
                        gyro,
                        stalled: flag & 1 != 0,
                    });
                }
                Some(Self::Drives {
                    vessel_id,
                    sequence,
                    readings,
                })
            }
            tag @ (15 | 17) if r.0.len() <= 20480 => {
                let vessel_id = r.u64()?;
                let block_index = r.u32()?;
                let revision = if tag == 15 { 0 } else { r.u64()? };
                type Slots = Vec<(u8, String, u32)>;
                let (slots, player): (Slots, Option<Slots>) = if tag == 15 {
                    (serde_json::from_slice(r.0).ok()?, None)
                } else {
                    serde_json::from_slice(r.0).ok()?
                };
                let valid = |list: &Slots, size: u8| {
                    let mut seen = 0_u64;
                    list.len() <= usize::from(size)
                        && list.iter().all(|(i, id, n)| {
                            if *i >= size || seen & (1 << i) != 0 {
                                return false;
                            }
                            seen |= 1 << i;
                            !id.is_empty() && id.len() <= 255 && (1..=99).contains(n)
                        })
                };
                (block_index < 2048
                    && valid(&slots, 27)
                    && player.as_ref().is_none_or(|p| valid(p, 36)))
                .then_some(Self::CargoUpdate {
                    vessel_id,
                    block_index,
                    revision,
                    slots,
                    player,
                })
            }
            3 if r.0.len() <= 16384 => {
                let view: crate::glue::GlueView = serde_json::from_slice(r.0).ok()?;
                view.valid().then_some(ServerMsg::Glue(view))
            }
            0 => Some(ServerMsg::Remove(r.u64()?)),
            2 => Some(ServerMsg::SetLocalPilot(r.u64()?)),
            5 => Some(ServerMsg::SetLocalGrab(r.u64()?)),
            12 => Some(ServerMsg::OpenNameplate {
                vessel_id: r.u64()?,
                block_index: r.u32()?,
                name: r.final_name()?,
            }),
            13 => Some(ServerMsg::VesselName {
                vessel_id: r.u64()?,
                name: r.final_name()?,
            }),
            4 => {
                let id = r.u64()?;
                let position = r.vec3()?;
                let velocity = r.vec3()?;
                let orientation = r.quat()?;
                let angular_velocity = r.vec3()?;
                let engine_rpm = r.f32()?;
                if !engine_rpm.is_finite() {
                    return None;
                }
                let burner_heat = r.u8()?;
                let propeller_angle = r.f32()?;
                if !propeller_angle.is_finite() {
                    return None;
                }
                let grabbed_by = if r.u8()? != 0 { Some(r.u128()?) } else { None };
                let telemetry = r.telemetry()?;
                let wheel_visuals = r.wheels()?;
                let cannon_visuals = if r.0.is_empty() {
                    Vec::new()
                } else {
                    if r.u32()? != EXTRA_CANNON {
                        return None;
                    }
                    let visuals = read_cannon_visuals_body(&mut r)?;
                    if !r.0.is_empty() {
                        return None;
                    }
                    visuals
                };
                Some(ServerMsg::PoseUpdate(VesselPoseUpdate {
                    id,
                    position,
                    velocity,
                    orientation,
                    angular_velocity,
                    engine_rpm,
                    burner_heat,
                    propeller_angle,
                    grabbed_by,
                    wheel_visuals,
                    telemetry,
                    cannon_visuals,
                }))
            }
            1 => {
                let id = r.u64()?;
                let dim_len = usize::from(r.u8()?);
                let dimension = std::str::from_utf8(r.take(dim_len)?).ok()?.to_owned();
                let position = r.vec3()?;
                let velocity = r.vec3()?;
                let orientation = r.quat()?;
                let angular_velocity = r.vec3()?;
                let center_of_mass = r.vec3()?;
                let engine_rpm = r.f32()?;
                if !engine_rpm.is_finite() {
                    return None;
                }
                let burner_heat = r.u8()?;
                let pilot_uuid = if r.u8()? != 0 { Some(r.u128()?) } else { None };
                let telemetry = r.telemetry()?;
                let count = r.u32()? as usize;
                if count > 4096 {
                    return None;
                }
                let mut blocks = Vec::with_capacity(count);
                for _ in 0..count {
                    let local = [r.i32()?, r.i32()?, r.i32()?];
                    let id_len = usize::from(r.u8()?);
                    let block_id = std::str::from_utf8(r.take(id_len)?).ok()?.to_owned();
                    let role_code = r.u8()?;
                    let facing = facing_from_byte(r.u8()?);
                    let rgb = r.u32()?;
                    let tire = tire_from_byte(r.u8()?);
                    blocks.push(RenderBlock {
                        local,
                        block_id,
                        state: None,
                        inductor_interval: None,
                        inductor_signal: None,
                        role_code,
                        facing,
                        rgb,
                        tire,
                        shape: None,
                    });
                }
                let mut propeller_angle = 0.0_f32;
                let mut pilot_seat = None;
                let mut grabbed_by = None;
                let mut wheel_visuals = Vec::new();
                let mut cannon_visuals = Vec::new();
                while !r.0.is_empty() {
                    let record = r.u32()?;
                    if record == EXTRA_VESSEL_ANIM {
                        propeller_angle = r.f32()?;
                        if !propeller_angle.is_finite() {
                            return None;
                        }
                        pilot_seat = if r.u8()? != 0 {
                            Some([r.i32()?, r.i32()?, r.i32()?])
                        } else {
                            None
                        };
                        wheel_visuals = r.wheels()?;
                        continue;
                    }
                    if record == EXTRA_VESSEL_GRAB {
                        grabbed_by = Some(r.u128()?);
                        continue;
                    }
                    if record == EXTRA_INDUCTOR {
                        let block = blocks.get_mut(r.u32()? as usize)?;
                        let ticks = r.i32()?;
                        if block.block_id != crate::server::inductor::BLOCK
                            || block.inductor_interval.is_some()
                            || !(0..=72_000).contains(&ticks)
                        {
                            return None;
                        }
                        block.inductor_interval = Some(ticks);
                        continue;
                    }
                    if record == EXTRA_INDUCTOR_SIGNAL {
                        let block = blocks.get_mut(r.u32()? as usize)?;
                        let signal = r.u8()?;
                        if block.block_id != crate::server::inductor::BLOCK
                            || block.inductor_signal.is_some()
                            || signal > 15
                        {
                            return None;
                        }
                        block.inductor_signal = Some(signal);
                        continue;
                    }
                    if record == EXTRA_CANNON {
                        if !cannon_visuals.is_empty() {
                            return None;
                        }
                        cannon_visuals = read_cannon_visuals_body(&mut r)?;
                        if !cannons_match_blocks(&cannon_visuals, &blocks) {
                            return None;
                        }
                        continue;
                    }
                    let block = blocks.get_mut((record & !STATE_RECORD) as usize)?;
                    let n = r.u32()? as usize;
                    if record & STATE_RECORD != 0 {
                        if block.state.is_some() {
                            return None;
                        }
                        block.state = Some(std::str::from_utf8(r.take(n)?).ok()?.to_owned());
                        continue;
                    }
                    if n > r.0.len() / 24 || block.shape.is_some() {
                        return None;
                    }
                    let mut boxes = Vec::with_capacity(n);
                    for _ in 0..n {
                        let b = [r.f32()?, r.f32()?, r.f32()?, r.f32()?, r.f32()?, r.f32()?];
                        if !b.iter().all(|v| v.is_finite()) || !(0..3).all(|i| b[i] < b[i + 3]) {
                            return None;
                        }
                        boxes.push(b);
                    }
                    block.shape = Some(boxes);
                }
                Some(ServerMsg::Snapshot(VesselSnapshot {
                    id,
                    dimension,
                    position,
                    velocity,
                    orientation,
                    angular_velocity,
                    center_of_mass,
                    engine_rpm,
                    burner_heat,
                    pilot_uuid,
                    pilot_seat,
                    grabbed_by,
                    propeller_angle,
                    wheel_visuals,
                    telemetry,
                    blocks,
                    cannon_visuals: cannon_visuals.into(),
                    receiver_visuals: ReceiverVisuals::new(),
                    engine_speeds: Vec::new(),
                    hose_visuals: Vec::new(),
                }))
            }
            9 => {
                let vessel_id = r.u64()?;
                let block_index = r.u32()?;
                let mass_kg = r.f64()?;
                let glue_zones = r.u32()?;
                (mass_kg.is_finite() && mass_kg > 0.0 && r.0.is_empty()).then_some(
                    ServerMsg::OpenDiagram {
                        vessel_id,
                        block_index,
                        mass_kg,
                        glue_zones,
                    },
                )
            }
            10 => {
                let vessel_id = r.u64()?;
                let block_index = r.u32()?;
                let min_y = r.i32()?;
                let max_y = r.i32()?;
                (r.0.is_empty() && valid_altitude_thresholds(min_y, max_y)).then_some(
                    ServerMsg::OpenAltitudeSensor {
                        vessel_id,
                        block_index,
                        min_y,
                        max_y,
                    },
                )
            }
            11 => {
                let vessel_id = r.u64()?;
                let block_index = r.u32()?;
                let held_len = usize::from(r.u8()?);
                let held_item = std::str::from_utf8(r.take(held_len)?).ok()?.to_owned();
                let count = usize::from(r.u8()?);
                if count > TYPEWRITER_KEYS.len() {
                    return None;
                }
                let mut frequencies = Vec::with_capacity(count);
                for _ in 0..count {
                    let first_len = usize::from(r.u8()?);
                    let first = std::str::from_utf8(r.take(first_len)?).ok()?.to_owned();
                    let second_len = usize::from(r.u8()?);
                    let second = std::str::from_utf8(r.take(second_len)?).ok()?.to_owned();
                    frequencies.push([first, second]);
                }
                r.0.is_empty().then_some(ServerMsg::OpenLinkedTypewriter {
                    vessel_id,
                    block_index,
                    held_item,
                    frequencies,
                })
            }
            7 => Some(ServerMsg::OpenValueBox {
                vessel_id: r.u64()?,
                block_index: r.u32()?,
                kind: r.u8()?,
                current: r.i32()?,
                min: r.i32()?,
                max: r.i32()?,
                step: r.i32()?,
            }),
            8 => {
                let vessel_id = r.u64()?;
                let block_index = r.u32()?;
                let tlen = usize::from(r.u8()?);
                let title = std::str::from_utf8(r.take(tlen)?).ok()?.to_owned();
                let read_slots = |reader: &mut Reader<'_>| -> Option<Vec<(u8, String, u32)>> {
                    let count = usize::from(reader.u8()?);
                    let mut out = Vec::with_capacity(count);
                    for _ in 0..count {
                        let slot = reader.u8()?;
                        let ilen = usize::from(reader.u8()?);
                        let id = std::str::from_utf8(reader.take(ilen)?).ok()?.to_owned();
                        let stack_count = reader.u32()?;
                        out.push((slot, id, stack_count));
                    }
                    Some(out)
                };
                let cargo_slots = read_slots(&mut r)?;
                let player_slots = read_slots(&mut r)?;
                let revision = match r.0.len() {
                    0 => 0,
                    8 => r.u64()?,
                    _ => return None,
                };
                Some(ServerMsg::OpenCargo {
                    vessel_id,
                    block_index,
                    revision,
                    title,
                    cargo_slots,
                    player_slots,
                })
            }
            _ => None,
        }
    }
}

fn valid_altitude_thresholds(min_y: i32, max_y: i32) -> bool {
    (-64..=376).contains(&min_y)
        && (-64..=384).contains(&max_y)
        && max_y - min_y >= 8
        && (min_y + 64) % 8 == 0
        && (max_y + 64) % 8 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_feet_require_bounded_ordered_positions_and_a_boolean_target() {
        let packet = |feet| ServerMsg::DockFeet {
            dimension: "minecraft:overworld".into(),
            feet,
        };
        let a = ((0, [-3, 65, 7]), 0.15, true);
        let b = ((12, [0; 3]), 0.85, false);
        let good = packet(vec![a, b]);
        assert_eq!(ServerMsg::decode(&good.encode()), Some(good.clone()));
        let mut bad = good.encode();
        *bad.last_mut().unwrap() = 2;
        assert!(ServerMsg::decode(&bad).is_none());
        bad.pop();
        assert!(ServerMsg::decode(&bad).is_none());
        for invalid in [
            vec![],
            vec![a, a],
            vec![b, a],
            vec![(a.0, f32::NAN, false)],
            vec![(a.0, -0.1, true)],
            vec![(b.0, 1.01, false)],
            (0..513).map(|n| ((n, [0; 3]), 0.5, true)).collect(),
        ] {
            assert!(ServerMsg::decode(&packet(invalid).encode()).is_none());
        }
    }

    #[test]
    fn dock_motion_requires_unique_ordered_positions_and_single_tick_travel() {
        let packet = |steps| ServerMsg::DockTravel {
            dimension: "minecraft:overworld".into(),
            steps,
        };
        let shore = ((0, [-3, 65, 7]), 9, 10);
        let ship = ((7, [0, 0, -1]), 1, 0);
        let valid = packet(vec![shore, ship]);
        assert_eq!(ServerMsg::decode(&valid.encode()), Some(valid));
        for invalid in [
            vec![],
            vec![shore, shore],
            vec![ship, shore],
            vec![(ship.0, 1, 3)],
            vec![(ship.0, 10, 11)],
            (0..513).map(|n| ((n, [0; 3]), 6, 5)).collect(),
        ] {
            assert!(ServerMsg::decode(&packet(invalid).encode()).is_none());
        }
    }

    #[test]
    fn hose_packet_bounds_each_port_and_allows_a_hook_in_both_roles() {
        let packet = |vessel_id, links| ServerMsg::HoseVisuals { vessel_id, links };
        let chain = packet(7, vec![(3, 0), (0, 2047)]);
        let mut bytes = chain.encode();
        assert_eq!(bytes[0], 37);
        assert_eq!(bytes.len(), 17);
        assert_eq!(ServerMsg::decode(&bytes), Some(chain));
        let flow = ServerMsg::HoseFlow {
            vessel_id: 7,
            links: vec![(3, 0, 2), (0, 2047, 4)],
        };
        // Each pulse carries its fluid code after the two indices.
        let mut pulse = bytes[..9].to_vec();
        pulse[0] = 38;
        pulse.extend([3, 0, 0, 0, 2, 0, 0, 255, 7, 4]);
        assert_eq!(flow.encode(), pulse);
        assert_eq!(ServerMsg::decode(&pulse), Some(flow));
        // Two hose links occupy exactly the sequence field of an empty Drives packet.
        let mut drives = bytes.clone();
        drives[0] = 36;
        assert_eq!(
            ServerMsg::decode(&drives),
            Some(ServerMsg::Drives {
                vessel_id: 7,
                sequence: 3 | (2047 << 48),
                readings: Vec::new(),
            })
        );
        bytes.pop();
        assert!(ServerMsg::decode(&bytes).is_none());
        *pulse.last_mut().unwrap() = 6;
        assert!(ServerMsg::decode(&pulse).is_none());
        pulse.pop();
        assert!(ServerMsg::decode(&pulse).is_none());
        for invalid in [
            packet(0, vec![(0, 1)]),
            packet(7, vec![]),
            packet(7, vec![(0, 0)]),
            packet(7, vec![(0, 2048)]),
            packet(7, vec![(0, 1), (0, 2)]),
            packet(7, vec![(0, 2), (1, 2)]),
        ] {
            assert!(ServerMsg::decode(&invalid.encode()).is_none());
            let ServerMsg::HoseVisuals { vessel_id, links } = invalid else {
                unreachable!()
            };
            let links = links.into_iter().map(|(a, b)| (a, b, 0)).collect();
            let invalid = ServerMsg::HoseFlow { vessel_id, links };
            assert!(ServerMsg::decode(&invalid.encode()).is_none());
        }
    }

    #[test]
    fn generated_engine_speeds_require_ordered_unique_indices_and_known_modes() {
        let packet = |speeds| ServerMsg::EngineSpeeds {
            vessel_id: 9,
            speeds,
        };
        let valid = packet(vec![(0, 0), (2, -32), (2047, 64)]);
        assert_eq!(ServerMsg::decode(&valid.encode()), Some(valid));
        for invalid in [
            vec![],
            vec![(2048, 0)],
            vec![(0, 48)],
            vec![(1, 32), (1, 0)],
            vec![(2, -64), (0, 32)],
        ] {
            assert!(ServerMsg::decode(&packet(invalid).encode()).is_none());
        }
    }

    #[test]
    fn aviate_blades_round_trip_and_reject_invalid_geometry() {
        let mut layout = aeronautics_physics::aviate::Rotor::from_blades(&[1, 2, 4, 3], -45).layout;
        layout.rear = 2;
        let msg = ServerMsg::Drives {
            vessel_id: 7,
            sequence: 42,
            readings: vec![
                DriveReading {
                    gyro: Some([1., 0., 0.]),
                    ..Default::default()
                },
                DriveReading {
                    index: 1,
                    layout: Some(layout),
                    ..Default::default()
                },
            ],
        };
        let bytes = msg.encode();
        assert_eq!(bytes[0], 36);
        assert_eq!(ServerMsg::decode(&bytes), Some(msg));
        let n = bytes.len();
        for (offset, value) in [(7, 91), (6, 5), (5, 255), (1, 0), (2, 5)] {
            let mut bad = bytes.clone();
            bad[n - offset] = value;
            assert!(ServerMsg::decode(&bad).is_none());
        }
        assert!(ServerMsg::decode(&bytes[..n - 1]).is_none());
    }

    #[test]
    fn mixed_gyro_and_ordinary_drives_validate_direction_and_keep_strokes_aligned() {
        let message = |axis| ServerMsg::Drives {
            vessel_id: 7,
            sequence: 23,
            readings: vec![
                DriveReading {
                    gyro: axis,
                    rpm: -32.,
                    ..Default::default()
                },
                DriveReading {
                    index: 1,
                    stroke: Some((17, 1)),
                    stalled: true,
                    ..Default::default()
                },
            ],
        };
        for axis in [None, Some([0.1, 0.99_f32.sqrt(), 0.])] {
            let msg = message(axis);
            let bytes = msg.encode();
            assert_eq!(bytes[0], if axis.is_some() { 22 } else { 16 });
            assert_eq!(ServerMsg::decode(&bytes), Some(msg));
            assert!(ServerMsg::decode(&bytes[..bytes.len() - 1]).is_none());
        }
        for bad in [[0.; 3], [f32::NAN, 1., 0.], [0., 2., 0.]] {
            assert!(ServerMsg::decode(&message(Some(bad)).encode()).is_none());
        }
    }

    #[test]
    fn nameplate_packets_preserve_unicode_and_reject_invalid_lines() {
        for name in [String::new(), "飛".repeat(32), "🛩".repeat(16)] {
            let edit = ClientMsg::SetNameplate {
                vessel_id: 4,
                block_index: 3,
                name: name.clone(),
            };
            assert_eq!(ClientMsg::decode(&edit.encode()), Some(edit));
            for msg in [
                ServerMsg::OpenNameplate {
                    vessel_id: 4,
                    block_index: 3,
                    name: name.clone(),
                },
                ServerMsg::VesselName { vessel_id: 4, name },
            ] {
                let mut bytes = msg.encode();
                assert_eq!(ServerMsg::decode(&bytes), Some(msg));
                bytes.push(0);
                assert!(ServerMsg::decode(&bytes).is_none());
            }
        }
        for name in [
            "🛩".repeat(17),
            "a\nb".into(),
            "\u{2028}".into(),
            "§a".into(),
        ] {
            let edit = ClientMsg::SetNameplate {
                vessel_id: 4,
                block_index: 3,
                name,
            };
            assert!(ClientMsg::decode(&edit.encode()).is_none());
        }
        let mut bytes = ClientMsg::SetNameplate {
            vessel_id: 4,
            block_index: 3,
            name: "A".into(),
        }
        .encode();
        *bytes.last_mut().unwrap() = 0xff;
        assert!(ClientMsg::decode(&bytes).is_none());
        bytes.pop();
        assert!(ClientMsg::decode(&bytes).is_none());
    }

    #[test]
    fn diagram_packet_round_trips_and_rejects_invalid_mass_or_length() {
        let message = |mass_kg| ServerMsg::OpenDiagram {
            vessel_id: 7,
            block_index: 1300,
            mass_kg,
            glue_zones: 3,
        };
        let mut bytes = message(315.25).encode();
        assert_eq!(ServerMsg::decode(&bytes), Some(message(315.25)));
        assert!(ServerMsg::decode(&bytes[..bytes.len() - 1]).is_none());
        bytes.push(0);
        assert!(ServerMsg::decode(&bytes).is_none());
        assert!(ServerMsg::decode(&message(f64::NAN).encode()).is_none());
    }

    #[test]
    fn ground_diagram_preserves_its_grid_and_rejects_invalid_geometry() {
        let mut diagram = GroundDiagram {
            dimension: "minecraft:the_nether".into(),
            origin: [-99, 67, 22],
            target_id: "minecraft:spruce_planks".into(),
            mass_kg: 315.25,
            center: [0.5, 0.5, -0.25],
            glue_zones: 1,
            blocks: vec![
                DiagramCell {
                    local: [0; 3],
                    rgb: 0x6E_4F2E,
                },
                DiagramCell {
                    local: [0, 0, -1],
                    rgb: 0x7D_8085,
                },
            ],
        };
        let encode = |d: &GroundDiagram| ServerMsg::OpenGroundDiagram(d.clone()).encode();
        let mut bytes = encode(&diagram);
        assert_eq!(
            ServerMsg::decode(&bytes),
            Some(ServerMsg::OpenGroundDiagram(diagram.clone()))
        );
        assert!(ServerMsg::decode(&bytes[..bytes.len() - 1]).is_none());
        bytes.push(0);
        assert!(ServerMsg::decode(&bytes).is_none());
        diagram.blocks[1].local = [0; 3];
        assert!(ServerMsg::decode(&encode(&diagram)).is_none());
        diagram.blocks[1].local = [i32::MIN, 0, -1];
        assert!(ServerMsg::decode(&encode(&diagram)).is_none());
        diagram.blocks.clear();
        assert!(ServerMsg::decode(&encode(&diagram)).is_none());
    }

    #[test]
    fn altitude_sensor_screen_packet_requires_a_valid_eight_block_range() {
        let message = ServerMsg::OpenAltitudeSensor {
            vessel_id: 12,
            block_index: 4,
            min_y: 64,
            max_y: 256,
        };
        let bytes = message.encode();
        assert_eq!(ServerMsg::decode(&bytes), Some(message));
        assert!(ServerMsg::decode(&bytes[..bytes.len() - 1]).is_none());

        for (min_y, max_y) in [(0_i32, 0_i32), (-65, 0), (0, 385), (64, 64), (65, 80)] {
            let mut invalid = vec![10];
            invalid.extend_from_slice(&12_u64.to_le_bytes());
            invalid.extend_from_slice(&4_u32.to_le_bytes());
            invalid.extend_from_slice(&min_y.to_le_bytes());
            invalid.extend_from_slice(&max_y.to_le_bytes());
            assert!(
                ServerMsg::decode(&invalid).is_none(),
                "accepted {min_y}..{max_y}"
            );
        }
    }

    #[test]
    fn typewriter_packets_roundtrip_and_reject_out_of_range_keys() {
        let close = ClientMsg::CloseTypewriter {
            vessel_id: 12,
            block_index: 4,
        };
        let mut bytes = close.encode();
        assert_eq!(ClientMsg::decode(&bytes), Some(close));
        assert_eq!(ClientMsg::decode(&bytes[..bytes.len() - 1]), None);
        bytes.push(0);
        assert_eq!(ClientMsg::decode(&bytes), None);
        let close = ServerMsg::CloseTypewriter {
            vessel_id: 12,
            block_index: 4,
        };
        let mut bytes = close.encode();
        assert_eq!(ServerMsg::decode(&bytes), Some(close));
        assert_eq!(ServerMsg::decode(&bytes[..bytes.len() - 1]), None);
        bytes.push(0);
        assert_eq!(ServerMsg::decode(&bytes), None);
        let freq = ClientMsg::SetTypewriterFrequency {
            vessel_id: 12,
            block_index: 4,
            key: 36,
            slot: 1,
            item_id: "minecraft:redstone".into(),
        };
        assert_eq!(ClientMsg::decode(&freq.encode()), Some(freq));
        let press = ClientMsg::TypewriterKey {
            vessel_id: 12,
            block_index: 4,
            key: 10,
            pressed: true,
        };
        assert_eq!(ClientMsg::decode(&press.encode()), Some(press));

        for bad_key in [37_u8, 200] {
            let mut bytes = vec![0xA1, 4];
            bytes.extend_from_slice(&12_u64.to_le_bytes());
            bytes.extend_from_slice(&4_u32.to_le_bytes());
            bytes.push(bad_key);
            bytes.push(1);
            assert!(
                ClientMsg::decode(&bytes).is_none(),
                "accepted key {bad_key}"
            );
        }
        let bad_freq = ClientMsg::SetTypewriterFrequency {
            vessel_id: 12,
            block_index: 4,
            key: 0,
            slot: 2,
            item_id: "minecraft:stone".into(),
        };
        assert!(ClientMsg::decode(&bad_freq.encode()).is_none());

        let mut frequencies = vec![[String::new(), String::new()]; TYPEWRITER_KEYS.len()];
        frequencies[10] = ["minecraft:redstone".into(), "minecraft:stick".into()];
        let open = ServerMsg::OpenLinkedTypewriter {
            vessel_id: 12,
            block_index: 4,
            held_item: "minecraft:redstone".into(),
            frequencies,
        };
        let bytes = open.encode();
        assert_eq!(ServerMsg::decode(&bytes), Some(open));
        assert!(ServerMsg::decode(&bytes[..bytes.len() - 1]).is_none());

        let mut oversized = vec![11];
        oversized.extend_from_slice(&12_u64.to_le_bytes());
        oversized.extend_from_slice(&4_u32.to_le_bytes());
        oversized.push(0);
        oversized.push(38);
        assert!(ServerMsg::decode(&oversized).is_none());
        assert!(!valid_typewriter_frequency("Minecraft:Stone"));
        assert!(!valid_typewriter_frequency(""));
        assert!(valid_typewriter_frequency("create:linked_controller"));
    }

    #[test]
    fn passenger_updates_reject_duplicate_seats_and_truncated_or_extra_data() {
        let message = |passengers| ServerMsg::Riders {
            vessel_id: 9,
            passengers,
        };
        let packet = message(vec![(7, [-1, 1, 0]), (8, [0; 3])]);
        let mut data = packet.encode();
        assert_eq!(ServerMsg::decode(&data), Some(packet));
        assert!(ServerMsg::decode(&data[..data.len() - 1]).is_none());
        data.push(0);
        assert!(ServerMsg::decode(&data).is_none());
        for seats in [
            vec![(7, [0; 3]), (8, [0; 3])],
            vec![(7, [0; 3]), (7, [1; 3])],
        ] {
            assert!(ServerMsg::decode(&message(seats).encode()).is_none());
        }
    }

    #[test]
    fn pilot_packet_roundtrip() {
        let pkt = PilotPacket {
            vessel_id: 42,
            input: PilotInput {
                throttle: 0.75,
                pitch: -0.25,
                yaw: 0.5,
                roll: 0.0,
                vertical: 1.0,
                brake: true,
            },
            action: ACTION_CONTROL,
        };
        let decoded = PilotPacket::decode(&pkt.encode()).expect("decode PilotPacket");
        assert_eq!(pkt, decoded);
        assert_eq!(pkt.encode().len(), 30);
        for vessel_id in [0, 161, 417, 929, u64::MAX] {
            let packet = PilotPacket { vessel_id, ..pkt };
            let bytes = packet.encode();
            assert!(ClientMsg::decode(&bytes).is_none());
            assert_eq!(PilotPacket::decode(&bytes), Some(packet));
        }
        let mut bytes = pkt.encode();
        bytes[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(PilotPacket::decode(&bytes).is_none());
        assert!(PilotPacket::decode(&bytes[..29]).is_none());
    }

    #[test]
    fn server_snapshot_roundtrip() {
        let snap = VesselSnapshot {
            id: 7,
            dimension: "minecraft:overworld".into(),
            position: [12.5, 72.25, -4.0],
            velocity: [0.2, 0.5, -1.3],
            orientation: [1.0, 0.0, 0.0, 0.0],
            angular_velocity: [0.0, 0.1, 0.0],
            center_of_mass: [0.5, 0.5, 0.5],
            engine_rpm: 96.0,
            burner_heat: 10,
            pilot_uuid: Some(0x1234_5678_9ABC_DEF0_1111_2222_3333_4444),
            pilot_seat: Some([0, 1, 0]),
            grabbed_by: Some(0xAAAA_BBBB_CCCC_DDDD_1111_2222_3333_4444),
            propeller_angle: 1.75,
            cannon_visuals: Default::default(),
            receiver_visuals: Default::default(),
            engine_speeds: Vec::new(),
            hose_visuals: Vec::new(),
            wheel_visuals: vec![WheelVisualState {
                local: [1, 0, -2],
                compression: 0.25,
                rest_length: 1.3,
                steer_rad: 0.3,
                spin_rad: 2.1,
                grounded: true,
            }],
            telemetry: StepTelemetry {
                altitude: 72.75,
                speed_mps: 1.4,
                vertical_speed: 0.5,
                lift_ratio: 1.12,
                throttle: 0.8,
                yaw_deg: 15.0,
                pitch_deg: 2.0,
                roll_deg: -1.0,
                grounded: false,
            },
            blocks: vec![
                RenderBlock {
                    local: [0, 0, 0],
                    block_id: "simulated:steering_wheel".into(),
                    state: Some("simulated:steering_wheel[facing=north]".into()),
                    inductor_interval: None,
                    inductor_signal: None,
                    role_code: encode_role(BlockRole::Helm),
                    facing: Facing::North,
                    rgb: 0xD8_A840,
                    tire: Some(TireKind::Standard),
                    shape: Some(vec![[0., 0., 0., 1., 0.5, 1.]]),
                },
                RenderBlock {
                    local: [1, 0, 0],
                    block_id: crate::server::inductor::BLOCK.into(),
                    state: Some(format!(
                        "{}[facing=north,inverted=false]",
                        crate::server::inductor::BLOCK
                    )),
                    inductor_interval: Some(20),
                    inductor_signal: Some(12),
                    role_code: encode_role(BlockRole::Hull),
                    facing: Facing::North,
                    rgb: 0x808080,
                    tire: None,
                    shape: None,
                },
            ],
        };
        let decoded = ServerMsg::decode(&ServerMsg::Snapshot(snap.clone()).encode())
            .expect("decode ServerMsg");
        assert_eq!(ServerMsg::Snapshot(snap.clone()), decoded);

        let mut invalid = ServerMsg::Snapshot(snap).encode();
        let marker = EXTRA_INDUCTOR_SIGNAL.to_le_bytes();
        let at = invalid
            .windows(4)
            .position(|bytes| bytes == marker)
            .unwrap();
        // Record layout is marker, block index, signal. Change the signal above its legal range.
        invalid[at + 8] = 16;
        assert!(ServerMsg::decode(&invalid).is_none());
    }

    #[test]
    fn server_pose_update_and_local_grab_roundtrip() {
        let upd = VesselPoseUpdate {
            id: 9,
            position: [1.5, 65.25, -3.5],
            velocity: [0.0, 1.2, -0.5],
            orientation: [1.0, 0.0, 0.0, 0.0],
            angular_velocity: [0.0, 0.05, 0.0],
            engine_rpm: 48.0,
            burner_heat: 5,
            propeller_angle: 2.25,
            grabbed_by: Some(0x5555_6666_7777_8888_9999_0000_1111_2222),
            cannon_visuals: Vec::new(),
            wheel_visuals: Vec::new(),
            telemetry: StepTelemetry {
                altitude: 65.75,
                speed_mps: 1.3,
                vertical_speed: 1.2,
                lift_ratio: 0.4,
                throttle: 0.25,
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
                grounded: false,
            },
        };
        let legacy = ServerMsg::PoseUpdate(upd.clone());
        assert_eq!(ServerMsg::decode(&legacy.encode()), Some(legacy));
        let mut update = upd;
        let mut cannon = CannonVisual {
            block_index: 4,
            charge: 0.5,
            state: CannonState::Charging,
            barrel_timer: 3,
            blocked_length: 0.6875,
            item_timer: 7,
            item_rotation: 837,
            ammo: Some("minecraft:potato".into()),
        };
        update.cannon_visuals.push(cannon.clone());
        let packet = ServerMsg::PoseUpdate(update.clone());
        let mut bytes = packet.encode();
        assert_eq!(ServerMsg::decode(&bytes), Some(packet));
        assert!(ServerMsg::decode(&bytes[..bytes.len() - 1]).is_none());
        bytes.push(0);
        assert!(ServerMsg::decode(&bytes).is_none());
        update.cannon_visuals.push(cannon.clone());
        assert!(ServerMsg::decode(&ServerMsg::PoseUpdate(update.clone()).encode()).is_none());
        cannon.block_index = 5;
        cannon.charge = f32::NAN;
        update.cannon_visuals[1] = cannon;
        assert!(ServerMsg::decode(&ServerMsg::PoseUpdate(update).encode()).is_none());
        assert_eq!(
            ServerMsg::decode(&ServerMsg::SetLocalGrab(9).encode()),
            Some(ServerMsg::SetLocalGrab(9))
        );
    }

    #[test]
    fn stage3_client_and_server_ui_messages_roundtrip() {
        let c1 = ClientMsg::SetBlockSetting {
            vessel_id: 3,
            block_index: 7,
            kind: 2,
            value: 150,
        };
        assert!(PilotPacket::decode(&c1.encode()).is_none());
        assert_eq!(ClientMsg::decode(&c1.encode()), Some(c1));
        let ground = ClientMsg::SetGroundSetting {
            dimension: "minecraft:overworld".into(),
            pos: [11, 65, -2],
            kind: crate::interact::gimbal_kind(create_kinetics::Dir::North),
            value: -30,
        };
        assert_eq!(ClientMsg::decode(&ground.encode()), Some(ground));

        let c2 = ClientMsg::CargoClick {
            vessel_id: 3,
            block_index: 4,
            revision: 41,
            from_player: true,
            slot: 12,
            half: true,
        };
        assert_eq!(ClientMsg::decode(&c2.encode()), Some(c2));
        assert_eq!(
            ClientMsg::decode(&ClientMsg::CargoClose.encode()),
            Some(ClientMsg::CargoClose)
        );
        assert_eq!(
            ClientMsg::decode(&ClientMsg::ReleaseHandleGrab.encode()),
            Some(ClientMsg::ReleaseHandleGrab)
        );

        let s1 = ServerMsg::OpenValueBox {
            vessel_id: 3,
            block_index: 7,
            kind: 1,
            current: 90,
            min: 15,
            max: 180,
            step: 15,
        };
        assert_eq!(ServerMsg::decode(&s1.encode()), Some(s1));
        let ground = ServerMsg::OpenGroundValueBox {
            dimension: "minecraft:overworld".into(),
            pos: [11, 65, -2],
            kind: crate::interact::gimbal_kind(create_kinetics::Dir::South),
            current: 45,
        };
        assert_eq!(ServerMsg::decode(&ground.encode()), Some(ground));

        let s2 = ServerMsg::OpenCargo {
            vessel_id: 3,
            block_index: 4,
            revision: 40,
            title: "Chest #3".into(),
            cargo_slots: vec![(0, "minecraft:diamond".into(), 17)],
            player_slots: vec![(8, "minecraft:oak_planks".into(), 4)],
        };
        assert_eq!(ServerMsg::decode(&s2.encode()), Some(s2));
        let update = ServerMsg::CargoUpdate {
            vessel_id: 3,
            block_index: 4,
            revision: 41,
            slots: vec![(0, "minecraft:diamond".into(), 9)],
            player: Some(vec![(8, "minecraft:diamond".into(), 8)]),
        };
        assert_eq!(ServerMsg::decode(&update.encode()), Some(update));
    }
}
