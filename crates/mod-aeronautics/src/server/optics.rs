//! Signal and filter rules shared by grounded and carried optical devices.
//! Hosts provide the first visible hit in the receiver's coordinates and retain
//! the pending power between ticks. No world lookup is needed during projection.
use super::{CargoBlock, CreateState, Pos, RigidContraption, Text, sublevel::number};
use aeronautics_physics::{
    mass::{BlockCell, Machine},
    math::{Vec3, quat_rotate, v_add, v_len, v_scale, v_sub},
};
use create_kinetics::{Dir, belt::DYE_COLORS, rules::fluids};
use mod_api::{
    BlockEntityPart, BlockPart, BlockState, BlockUpdateFlags, ClipBlock, ClipFluid, Compound,
    HostSide, ItemStack, LevelRef, ModContainer, NeighbourUpdate, PlayerRef, Registrar, ServerHost,
    Tag,
};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

pub(crate) const OPTICAL: &str = "simulated:optical_sensor";
pub(crate) const LASER: &str = "simulated:laser_sensor";
pub(crate) const POINTER: &str = "simulated:laser_pointer";

// The default lens uses Java Color.getRGB (including alpha). DyeColor's text
// colours are 24-bit values, unlike the wool diffuse colours.
const DEFAULT_LENS: i32 = 0xffbc76ffu32 as i32;
const LENS: &str = "minecraft:amethyst_shard";
const RAINBOW: &str = "minecraft:nether_star";

pub(super) fn is_optics(id: &str) -> bool {
    matches!(id, OPTICAL | LASER | POINTER)
}

/// A vertical target redirects the lens. Its horizontal facing still determines
/// the one face that cannot power the neighbouring wire.
pub(super) fn facing(state: &CreateState) -> Option<Dir> {
    match (state.name.as_str(), state.get("target")) {
        (OPTICAL | LASER, Some("ceiling")) => Some(Dir::Up),
        (OPTICAL | LASER, Some("floor")) => Some(Dir::Down),
        _ => state.dir("facing"),
    }
}

/// Block face to end of ray, with the default server range limits.
pub(super) fn length(id: &str, data: &Compound) -> f64 {
    let (limit, extra) = match id {
        OPTICAL => (15, 0.5),
        POINTER => (100, 0.0),
        _ => return 0.0,
    };
    f64::from(number(data, "ScrollValue").unwrap_or(limit).clamp(1, limit)) + extra
}

pub(super) fn pointer_power(state: &CreateState, raw: u8) -> u8 {
    let raw = raw.min(15);
    if state.flag("inverted") {
        15 - raw
    } else {
        raw
    }
}

pub(super) fn write_pointer(data: &mut Compound, raw: u8, hit: Option<[f64; 3]>) {
    let beam = Beam::new(data, raw);
    data.insert("BestPower".into(), Tag::Int(i32::from(raw.min(15))));
    data.insert("LaserColor".into(), Tag::Int(beam.color));
    data.insert("Rainbow".into(), Tag::Byte(i8::from(beam.rainbow)));
    let pos = hit
        .filter(|v| v.iter().all(|x| x.is_finite()))
        .unwrap_or([0.; 3]);
    data.insert(
        "HitPos".into(),
        Tag::List(pos.map(|x| Tag::Double(x.to_bits())).into()),
    );
}

fn filter(data: &Compound) -> Option<String> {
    let Tag::Compound(stack) = data.get(&"Filter".into())? else {
        return None;
    };
    let Tag::String(id) = stack.get(&"id".into())? else {
        return None;
    };
    let id = id.to_string_lossy();
    (!id.is_empty() && id != "minecraft:air" && number(stack, "count").unwrap_or(1) > 0)
        .then_some(id)
}

pub(super) fn fluid_filter(data: &Compound) -> bool {
    filter(data).as_deref().and_then(fluids::emptied).is_some()
}

fn fluid_family(id: &str) -> (&str, &str) {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    (namespace, path.strip_prefix("flowing_").unwrap_or(path))
}

/// Call once for the first hit. A rejected obstruction still blocks the ray.
pub(super) fn optical_matches(data: &Compound, block: &str, fluid: Option<&str>) -> bool {
    let Some(item) = filter(data) else {
        return true;
    };
    if let (Some(container), Some(actual)) = (fluids::emptied(&item), fluid) {
        return fluid_family(container.fluid) == fluid_family(actual);
    }
    !matches!(
        block,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    ) && item == block
}

fn opacity(data: &Compound) -> f32 {
    if let Some(Tag::Float(bits)) = data.get(&"Opacity".into()) {
        let value = f32::from_bits(*bits);
        if value.is_finite() {
            return value.clamp(0., 1.);
        }
    }
    1.
}

/// Store the accepted face distance in the native projection so the same signal
/// can be reconstructed from cargo before the next raycast. A valid distant hit
/// can round to zero power while the detector is still lit.
pub(super) fn write_optical(data: &mut Compound, distance: Option<f64>) -> bool {
    let limit = length(OPTICAL, data);
    let accepted = distance.filter(|d| (0.0..=limit).contains(d));
    data.insert("Opacity".into(), Tag::Float(opacity(data).to_bits()));
    data.insert(
        "TachyonRayDistance".into(),
        Tag::Float((accepted.unwrap_or(limit) as f32).to_bits()),
    );
    accepted.is_some()
}

pub(super) fn output(id: &str, powered: bool, data: &Compound) -> u8 {
    match id {
        OPTICAL if powered => {
            let Some(Tag::Float(bits)) = data.get(&"TachyonRayDistance".into()) else {
                return 0;
            };
            let distance = f32::from_bits(*bits);
            let len = length(id, data) as f32;
            if !(0.0..=len).contains(&distance) {
                return 0;
            }
            ((len - distance) * (15.0 / len)).round().clamp(0., 15.) as u8
        }
        LASER => number(data, "CurrentPower").unwrap_or(0).clamp(0, 15) as u8,
        _ => 0,
    }
}

/// Weak outputs indexed by outward face in `Dir::ALL` order. The laser sensor
/// can emit through its lens, even though wire cannot connect on that side.
pub(super) fn sides(id: &str, face: Dir, power: u8) -> [u8; 6] {
    Dir::ALL.map(|side| match id {
        LASER => power.min(15),
        OPTICAL if side != face => power.min(15),
        _ => 0,
    })
}

pub(super) fn project(id: &str, powered: bool, data: &Compound, m: &mut Machine) {
    m.signal = output(id, powered, data);
    let face = m
        .get("facing")
        .and_then(Dir::from_name)
        .unwrap_or(Dir::North);
    m.face_power = Some(sides(id, face, m.signal));
}

fn dye(id: &str) -> Option<i32> {
    const TEXT: [i32; 16] = [
        0xffffff, 0xff681f, 0xff00ff, 0x9ac0cd, 0xffff00, 0xbfff00, 0xff69b4, 0x808080, 0xd3d3d3,
        0x00ffff, 0xa020f0, 0x0000ff, 0x8b4513, 0x00ff00, 0xff0000, 0x000000,
    ];
    let color = id.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    DYE_COLORS
        .iter()
        .position(|&name| name == color)
        .map(|index| TEXT[index])
}

fn grayscale_dye(held: &str) -> Option<i32> {
    dye(held).filter(|&rgb| {
        let channel = rgb & 0xff;
        rgb == channel * 0x010101
    })
}

pub(crate) fn supports_item(id: &str, held: &str) -> bool {
    match id {
        OPTICAL => grayscale_dye(held).is_some(),
        POINTER => matches!(held, LENS | RAINBOW) || dye(held).is_some(),
        _ => false,
    }
}

/// The optical lens accepts all grayscale dye applications. Pointer changes
/// succeed only when at least one colour setting differs. Neither spends an item.
pub(super) fn apply_item(id: &str, data: &mut Compound, held: &str) -> bool {
    if id == OPTICAL {
        let Some(rgb) = grayscale_dye(held) else {
            return false;
        };
        let channel = rgb & 0xff;
        let alpha = channel as f32 / 255.;
        data.insert("Opacity".into(), Tag::Float((alpha * alpha).to_bits()));
        return true;
    }
    if id != POINTER || !supports_item(id, held) {
        return false;
    }
    let old = Beam::new(data, 0);
    let (color, rainbow) = match held {
        LENS => (DEFAULT_LENS, false),
        RAINBOW => (old.color, true),
        _ => (dye(held).unwrap_or(old.color), old.rainbow),
    };
    if (color, rainbow) == (old.color, old.rainbow) {
        return false;
    }
    data.insert("LaserColor".into(), Tag::Int(color));
    data.insert("Rainbow".into(), Tag::Byte(i8::from(rainbow)));
    true
}

fn apply_cargo_item(cargo: &mut CargoBlock, id: &str, held: &str) -> Result<bool, Text> {
    if !supports_item(id, held) {
        return Ok(false);
    }
    let mut data = cargo.data()?.unwrap_or_else(|| initial(id));
    if !apply_item(id, &mut data, held) {
        return Ok(false);
    }
    cargo.replace_data(&data)?;
    cargo.revision += 1;
    Ok(true)
}

/// Configure a pointer or optical lens already carried by a vessel. This mirrors
/// the ground interaction and only writes cargo NBT, leaving the held stack alone.
pub(crate) fn onboard_item(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    dimension: &str,
    hit: &crate::interact::VesselHit,
    held: &str,
) -> Result<(), Text> {
    if !supports_item(&hit.block_id, held) {
        return Err(super::transfer::error("state"));
    }
    if player.may_build(&*host) != Some(true) || super::player_dim(&*host, player) != dimension {
        return Err(super::transfer::error("write"));
    }

    let mut next = super::lock().clone();
    if !next.loaded {
        return Err(super::transfer::error("save"));
    }
    let id = hit.vessel_id;
    let vessel = next
        .vessels
        .get_mut(&id)
        .filter(|vessel| vessel.dimension == dimension)
        .ok_or_else(|| super::transfer::error("missing"))?;
    if !vessel
        .body
        .blocks
        .get(hit.block_index)
        .is_some_and(|cell| cell.local == hit.local && cell.id == hit.block_id)
    {
        return Err(super::transfer::error("missing"));
    }
    let cargo = vessel
        .cargo
        .get_mut(hit.block_index)
        .ok_or_else(|| super::transfer::error("missing"))?;
    if !apply_cargo_item(cargo, &hit.block_id, held)? {
        return Ok(());
    }
    let snapshot = vessel.snapshot(super::grabber_of(&next.grabs, id));
    super::persist(host, &next)?;
    *super::lock() = next;
    super::broadcast_msg(host, &super::ServerMsg::Snapshot(snapshot));
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Beam {
    color: i32,
    rainbow: bool,
    power: u8,
}

impl Beam {
    pub(super) fn new(data: &Compound, power: u8) -> Self {
        Self {
            color: number(data, "LaserColor").unwrap_or(DEFAULT_LENS),
            rainbow: number(data, "Rainbow").unwrap_or(0) != 0,
            power: power.min(15),
        }
    }

    fn matches(self, data: &Compound) -> bool {
        match filter(data).as_deref() {
            None => true,
            Some(RAINBOW) => self.rainbow,
            Some(_) if self.rainbow => false,
            Some(LENS) => self.color == DEFAULT_LENS,
            Some(id) => dye(id) == Some(self.color),
        }
    }
}

/// A receiver accumulates the strongest signal and the nearest hit independently.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hits {
    power: u8,
    distance: f64,
}

impl Default for Hits {
    fn default() -> Self {
        Self {
            power: 0,
            distance: f64::MAX,
        }
    }
}

impl Hits {
    pub(super) fn accept(
        &mut self,
        state: &CreateState,
        data: &Compound,
        side: Dir,
        beam: Beam,
        distance: f64,
    ) {
        if !state.is(LASER)
            || facing(state) != Some(side)
            || beam.power == 0
            || !(0.0..=100.0).contains(&distance)
            || !beam.matches(data)
        {
            return;
        }
        self.distance = self.distance.min(f64::from(distance as f32));
        self.power = self.power.max(beam.power);
    }
}

/// Only edges through zero are rate-limited. The previous tick's aggregate is
/// consumed before queuing the new one. The caller owns and persists `next`.
pub(super) fn advance(data: &mut Compound, next: &mut u8, hits: Hits) -> u8 {
    let mut current = output(LASER, false, data);
    let mut cooldown = number(data, "UpdateCooldown").unwrap_or(0).clamp(0, 3);
    let pending = (*next).min(15);
    if current != pending {
        if current != 0 && pending != 0 {
            current = pending;
        } else if cooldown == 0 {
            current = pending;
            cooldown = 3;
        }
    }
    *next = hits.power;
    data.insert("CurrentPower".into(), Tag::Int(i32::from(current)));
    data.insert("UpdateCooldown".into(), Tag::Int((cooldown - 1).max(0)));
    data.insert(
        "TachyonClosestHitDistance".into(),
        Tag::Double(hits.distance.to_bits()),
    );
    current
}

/// Native block-entity and redstone integration for the three optical devices.
fn block_entity_type_name(id: &str) -> Option<&'static str> {
    match id {
        OPTICAL => Some("optical_sensor"),
        // The registry calls the Laser Sensor's block entity `ir_sensor`.
        LASER => Some("ir_sensor"),
        POINTER => Some("laser_pointer"),
        _ => None,
    }
}

pub(crate) fn register(r: &mut dyn Registrar) {
    for id in [OPTICAL, LASER, POINTER] {
        let kind_name = block_entity_type_name(id).expect("registered optical block");
        let kind = r.block_entity_type(kind_name).blocks(&[id]).build();
        if id != POINTER {
            let key = r.block_key(id);
            r.block_container(
                &key,
                ModContainer {
                    slots: 1,
                    ..Default::default()
                },
            );
        }
        r.block_entity_part(&kind, Optics(id))
            .expect("native optical block entity");
    }
}

pub(crate) fn handles(id: &str) -> bool {
    is_optics(id)
}

pub(crate) fn initial(id: &str) -> Compound {
    let mut data = Compound::new();
    match id {
        OPTICAL => {
            data.insert("Opacity".into(), Tag::Float(1.0_f32.to_bits()));
            data.insert(
                "TachyonRayDistance".into(),
                Tag::Float((length(id, &data) as f32).to_bits()),
            );
        }
        LASER => {
            data.insert("CurrentPower".into(), Tag::Int(0));
            data.insert("UpdateCooldown".into(), Tag::Int(0));
            data.insert("PendingPower".into(), Tag::Int(0));
            data.insert(
                "TachyonClosestHitDistance".into(),
                Tag::Double(f64::MAX.to_bits()),
            );
        }
        POINTER => {
            write_pointer(&mut data, 0, None);
        }
        _ => {}
    }
    data
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointerTarget {
    World(Pos),
    Vessel { id: u64, index: usize },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PointerReading {
    origin: Vec3,
    target: Option<PointerTarget>,
    point: Option<Vec3>,
    face: Option<Dir>,
    beam: Beam,
}

type Outputs = HashMap<(&'static str, Pos), [u8; 6]>;
fn outputs() -> MutexGuard<'static, Outputs> {
    static CACHE: LazyLock<Mutex<Outputs>> = LazyLock::new(Mutex::default);
    CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

type PointerCache = HashMap<(&'static str, Pos), PointerReading>;

type OnboardPointers = HashMap<&'static str, Vec<PointerReading>>;
fn onboard_pointers() -> MutexGuard<'static, OnboardPointers> {
    static CACHE: LazyLock<Mutex<OnboardPointers>> = LazyLock::new(Mutex::default);
    CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn publish_onboard_pointers(dimension: &'static str, readings: Vec<PointerReading>) {
    let mut cache = onboard_pointers();
    if readings.is_empty() {
        cache.remove(dimension);
    } else {
        cache.insert(dimension, readings);
    }
}
fn pointers() -> MutexGuard<'static, PointerCache> {
    static CACHE: LazyLock<Mutex<PointerCache>> = LazyLock::new(Mutex::default);
    CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn clear() {
    outputs().clear();
    pointers().clear();
    onboard_pointers().clear();
}

fn powers(state: &CreateState, data: &Compound) -> [u8; 6] {
    let mut machine = Machine {
        properties: state.props.clone(),
        ..Default::default()
    };
    project(
        state.name.as_str(),
        state.flag("powered"),
        data,
        &mut machine,
    );
    machine.face_power.unwrap_or([0; 6])
}

fn notify(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: BlockState) {
    let _ = level.update_neighbors(host, pos, block, NeighbourUpdate::Neighbours);
}

fn publish(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    state: &CreateState,
    data: &Compound,
) {
    let levels = powers(state, data);
    let key = (host.dimension(), pos);
    if outputs().insert(key, levels) != Some(levels)
        && let Some(block) = level.block_state(&*host, pos)
    {
        notify(host, level, pos, block);
    }
}

fn copy_filter(host: &dyn ServerHost, items: &[Option<ItemStack>], data: &mut Compound) {
    let filter = items.first().and_then(Option::as_ref).and_then(|stack| {
        let mut tag = stack.to_nbt(host)?;
        tag.insert("count".into(), Tag::Int(1));
        Some(Tag::Compound(tag))
    });
    match filter {
        Some(filter) => {
            data.insert("Filter".into(), filter);
        }
        None => {
            data.remove(&"Filter".into());
        }
    }
}

fn copy_filter_from_data(data: &mut Compound) {
    let filter = match data.get(&"Items".into()) {
        Some(Tag::List(entries)) => entries.iter().find_map(|entry| {
            let Tag::Compound(stack) = entry else {
                return None;
            };
            (number(stack, "Slot") == Some(0) && number(stack, "count").unwrap_or(1) > 0)
                .then(|| stack.clone())
        }),
        _ => None,
    }
    .map(|mut stack| {
        stack.insert("count".into(), Tag::Int(1));
        Tag::Compound(stack)
    });
    match filter {
        Some(filter) => {
            data.insert("Filter".into(), filter);
        }
        None => {
            data.remove(&"Filter".into());
        }
    }
}

pub(super) fn block_face_dir(face: mod_api::BlockFace) -> Option<Dir> {
    match face {
        mod_api::BlockFace::Down => Some(Dir::Down),
        mod_api::BlockFace::Up => Some(Dir::Up),
        mod_api::BlockFace::North => Some(Dir::North),
        mod_api::BlockFace::South => Some(Dir::South),
        mod_api::BlockFace::West => Some(Dir::West),
        mod_api::BlockFace::East => Some(Dir::East),
        _ => None,
    }
}

struct RayHit {
    distance: f64,
    block: String,
    fluid: Option<String>,
    point: Vec3,
    target: PointerTarget,
    face: Option<Dir>,
}

#[derive(Clone, Debug, PartialEq)]
struct FluidHit {
    pos: Pos,
    id: String,
    distance: f64,
    point: Vec3,
    face: Option<Dir>,
}

fn ray_fluid_hit_by(
    from: Vec3,
    to: Vec3,
    mut sample: impl FnMut(Pos) -> Option<(String, f64, bool)>,
) -> Option<FluidHit> {
    let delta = v_sub(to, from);
    let length = v_len(delta);
    if !length.is_finite() || length <= 0.0 {
        return None;
    }
    let direction = v_scale(delta, 1.0 / length);
    let mut cell = from.map(|coordinate| coordinate.floor() as i32);
    let mut step = [0_i32; 3];
    let mut next_crossing = [f64::INFINITY; 3];
    let mut crossing_delta = [f64::INFINITY; 3];
    for axis in 0..3 {
        let component = direction[axis];
        if component > 0.0 {
            step[axis] = 1;
            next_crossing[axis] = (f64::from(cell[axis] + 1) - from[axis]) / component;
            crossing_delta[axis] = 1.0 / component;
        } else if component < 0.0 {
            step[axis] = -1;
            next_crossing[axis] = (from[axis] - f64::from(cell[axis])) / -component;
            crossing_delta[axis] = -1.0 / component;
        }
    }

    let mut entry = 0.0;
    let mut closest: Option<FluidHit> = None;
    for _ in 0..(length.ceil() as usize * 3 + 8) {
        let Some((id, height, same_fluid_above)) = sample(cell) else {
            let next = next_crossing.into_iter().fold(f64::INFINITY, f64::min);
            if next > length {
                break;
            }
            for axis in 0..3 {
                if (next_crossing[axis] - next).abs() <= 1e-10 {
                    cell[axis] += step[axis];
                    next_crossing[axis] += crossing_delta[axis];
                }
            }
            entry = next;
            continue;
        };
        let top = if same_fluid_above {
            1.0
        } else {
            height.clamp(0.0, 1.0)
        };
        if top > 0.0 {
            let min = cell.map(f64::from);
            let max = [min[0] + 1.0, min[1] + top, min[2] + 1.0];
            if let Some(distance) = crate::interact::ray_aabb(from, direction, length, min, max)
                && distance + 1e-9 >= entry
                && distance <= closest.as_ref().map_or(length, |hit| hit.distance) + 1e-9
            {
                let point = v_add(from, v_scale(direction, distance));
                let face = fluid_entry_face(point, min, max, direction);
                closest = Some(FluidHit {
                    pos: cell,
                    id,
                    distance,
                    point,
                    face,
                });
            }
        }
        let next = next_crossing.into_iter().fold(f64::INFINITY, f64::min);
        if next > length
            || closest
                .as_ref()
                .is_some_and(|hit| hit.distance < next - 1e-9)
        {
            break;
        }
        for axis in 0..3 {
            if (next_crossing[axis] - next).abs() <= 1e-10 {
                cell[axis] += step[axis];
                next_crossing[axis] += crossing_delta[axis];
            }
        }
        entry = next;
    }
    closest
}

fn fluid_entry_face(point: Vec3, min: Vec3, max: Vec3, direction: Vec3) -> Option<Dir> {
    for axis in 0..3 {
        let tolerance = 1e-7;
        if (point[axis] - min[axis]).abs() <= tolerance && direction[axis] > 0.0 {
            return Some(match axis {
                0 => Dir::West,
                1 => Dir::Down,
                _ => Dir::North,
            });
        }
        if (point[axis] - max[axis]).abs() <= tolerance && direction[axis] < 0.0 {
            return Some(match axis {
                0 => Dir::East,
                1 => Dir::Up,
                _ => Dir::South,
            });
        }
    }
    None
}

fn fluid_ray(
    host: &dyn ServerHost,
    level: LevelRef,
    from: Vec3,
    to: Vec3,
    sources_only: bool,
) -> Option<FluidHit> {
    ray_fluid_hit_by(from, to, |pos| {
        let fluid = level
            .fluid_state(host, pos)
            .filter(|fluid| !fluid.is_empty() && (!sources_only || fluid.is_source()))?;
        let id = fluid.fluid.id(host);
        let height = f64::from(level.fluid_height(host, pos)?);
        let above = [pos[0], pos[1].checked_add(1)?, pos[2]];
        let same_fluid_above = level
            .fluid_state(host, above)
            .filter(|above| !above.is_empty())
            .is_some_and(|above| above.fluid.id(host) == id);
        Some((id, height, same_fluid_above))
    })
}

fn ray_fluid_hit(host: &dyn ServerHost, level: LevelRef, from: Vec3, to: Vec3) -> Option<FluidHit> {
    fluid_ray(host, level, from, to, false)
}

/// The host clip API accepts solid colliders only. Stop at the first source
/// of any fluid so a water source can shield a second fluid behind it.
pub(super) fn first_source(
    host: &dyn ServerHost,
    level: LevelRef,
    from: Vec3,
    to: Vec3,
) -> Option<(Pos, Vec3)> {
    let hit = fluid_ray(host, level, from, to, true)?;
    let clip = level.clip(host, from, hit.point, ClipBlock::Collider, ClipFluid::None)?;
    (clip.miss && !clip.world_border).then_some((hit.pos, hit.point))
}

fn ray_hit(
    host: &dyn ServerHost,
    level: LevelRef,
    from: Vec3,
    to: Vec3,
    trace_fluids: bool,
) -> Option<RayHit> {
    let solid = level
        .clip(host, from, to, ClipBlock::Collider, ClipFluid::None)
        .filter(|clip| !clip.miss && !clip.world_border)
        .and_then(|clip| {
            let block = host
                .block_state_string(level.block_state(host, clip.block)?)?
                .split('[')
                .next()
                .unwrap_or_default()
                .to_owned();
            let fluid = level
                .fluid_state(host, clip.block)
                .filter(|fluid| !fluid.is_empty())
                .map(|fluid| fluid.fluid.id(host));
            Some(RayHit {
                distance: v_len(v_sub(clip.location, from)),
                block,
                fluid,
                point: clip.location,
                target: PointerTarget::World(clip.block),
                face: block_face_dir(clip.face),
            })
        });
    let fluid = trace_fluids
        .then(|| ray_fluid_hit(host, level, from, to))
        .flatten();
    if let Some(fluid) = fluid
        && solid
            .as_ref()
            .is_none_or(|solid| fluid.distance + 1e-9 < solid.distance)
    {
        let block = host
            .block_state_string(level.block_state(host, fluid.pos)?)?
            .split('[')
            .next()
            .unwrap_or_default()
            .to_owned();
        return Some(RayHit {
            distance: fluid.distance,
            block,
            fluid: Some(fluid.id),
            point: fluid.point,
            target: PointerTarget::World(fluid.pos),
            face: fluid.face,
        });
    }
    solid
}

#[derive(Clone, Copy)]
struct Ray {
    origin: Vec3,
    direction: Vec3,
    distance: f64,
}

impl Ray {
    fn new(center: Vec3, direction: Vec3, distance: f64) -> Self {
        Self {
            origin: v_add(center, v_scale(direction, 0.51)),
            direction,
            distance,
        }
    }

    fn point(self, distance: f64) -> Vec3 {
        v_add(self.origin, v_scale(self.direction, distance))
    }

    fn world(self, host: &dyn ServerHost, level: LevelRef, fluids: bool) -> Option<RayHit> {
        ray_hit(host, level, self.origin, self.point(self.distance), fluids)
    }

    fn with_vessels(
        self,
        world: Option<RayHit>,
        vessels: &[(u64, &RigidContraption)],
    ) -> Option<RayHit> {
        let distance = world.as_ref().map_or(self.distance, |hit| hit.distance);
        let contact =
            crate::interact::raycast_vessel_blocks(vessels, self.origin, self.direction, distance);
        if let Some(contact) = contact
            && world
                .as_ref()
                .is_none_or(|hit| contact.distance + 1e-9 < hit.distance)
        {
            return Some(RayHit {
                distance: contact.distance,
                block: contact.block_id,
                fluid: None,
                point: self.point(contact.distance),
                target: PointerTarget::Vessel {
                    id: contact.vessel_id,
                    index: contact.block_index,
                },
                face: contact.hit_face,
            });
        }
        world
    }
}

fn ground_ray(
    host: &dyn ServerHost,
    level: LevelRef,
    state: &CreateState,
    data: &Compound,
    pos: Pos,
) -> Option<(Ray, Option<RayHit>)> {
    let direction = facing(state)?.normal().map(f64::from);
    let ray = Ray::new(
        pos.map(|n| f64::from(n) + 0.5),
        direction,
        length(&state.name, data),
    );
    let terrain = ray.world(host, level, state.name == OPTICAL && fluid_filter(data));
    let state = super::lock();
    let dimension = host.dimension();
    let mut vessels: Vec<_> = state
        .vessels
        .values()
        .filter(|vessel| vessel.dimension == dimension)
        .map(|vessel| (vessel.body.id, &vessel.body))
        .collect();
    vessels.sort_unstable_by_key(|&(id, _)| id);
    Some((ray, ray.with_vessels(terrain, &vessels)))
}

fn pointer_hits(
    state: &CreateState,
    data: &Compound,
    target: PointerTarget,
    readings: impl IntoIterator<Item = PointerReading>,
) -> Hits {
    let mut hits = Hits::default();
    for pointer in readings {
        if pointer.target != Some(target) {
            continue;
        }
        let Some(face) = pointer.face else { continue };
        let Some(point) = pointer.point else { continue };
        let distance = v_len(v_sub(point, pointer.origin));
        hits.accept(state, data, face, pointer.beam, distance);
    }
    hits
}

fn laser_hits_world(state: &CreateState, data: &Compound, dimension: &str, pos: Pos) -> Hits {
    let mut readings = pointer_readings_in_dimension(&pointers(), dimension);
    if let Some(onboard) = onboard_pointers().get(dimension) {
        readings.extend_from_slice(onboard);
    }
    pointer_hits(state, data, PointerTarget::World(pos), readings)
}

fn pointer_readings_in_dimension(cache: &PointerCache, dimension: &str) -> Vec<PointerReading> {
    cache
        .iter()
        .filter(|((pointer_dimension, _), _)| *pointer_dimension == dimension)
        .map(|(_, reading)| *reading)
        .collect()
}

fn laser_hits_vessel(
    state: &CreateState,
    data: &Compound,
    dimension: &str,
    vessel_id: u64,
    block_index: usize,
    onboard: &[PointerReading],
) -> Hits {
    let mut readings = pointer_readings_in_dimension(&pointers(), dimension);
    readings.extend_from_slice(onboard);
    pointer_hits(
        state,
        data,
        PointerTarget::Vessel {
            id: vessel_id,
            index: block_index,
        },
        readings,
    )
}

/// Take one snapshot of each beam after the physics step, before any machine tick
/// edits the vessel grids. Receivers can then read all sources regardless of their
/// order in the server's tick.
#[derive(Default)]
pub(super) struct VesselRays {
    optical: HashMap<usize, Option<RayHit>>,
    pointers: HashMap<usize, PointerReading>,
}

impl VesselRays {
    pub(super) fn sample(
        host: &dyn ServerHost,
        level: LevelRef,
        body: &RigidContraption,
        records: &[(usize, CargoBlock)],
        vessels: &[(u64, &RigidContraption)],
    ) -> Self {
        let mut rays = Self::default();
        for (index, cargo) in records {
            let cell = &body.blocks[*index];
            if !matches!(cell.id.as_str(), OPTICAL | POINTER) {
                continue;
            }
            let state = CreateState::parse(&cargo.state);
            let Some(face) = facing(&state).or_else(|| Dir::from_name(cell.facing.as_str())) else {
                continue;
            };
            let Ok(saved) = cargo.data() else { continue };
            let mut data = saved.unwrap_or_else(|| initial(&cell.id));
            copy_filter_from_data(&mut data);
            let ray = Ray::new(
                body.local_to_world(cell.local.map(|n| f64::from(n) + 0.5)),
                quat_rotate(body.orientation, face.normal().map(f64::from)),
                length(&cell.id, &data),
            );
            let terrain = ray.world(host, level, cell.id == OPTICAL && fluid_filter(&data));
            let hit = ray.with_vessels(terrain, vessels);
            if cell.id == OPTICAL {
                rays.optical.insert(*index, hit);
            } else {
                let raw = pointer_input(body, cell);
                rays.pointers.insert(
                    *index,
                    PointerReading {
                        origin: ray.origin,
                        target: hit.as_ref().map(|hit| hit.target),
                        point: hit.as_ref().map(|hit| hit.point),
                        face: hit.as_ref().and_then(|hit| hit.face),
                        beam: Beam::new(&data, pointer_power(&state, raw)),
                    },
                );
            }
        }
        rays
    }

    pub(super) fn readings(&self) -> impl Iterator<Item = PointerReading> + '_ {
        self.pointers.values().copied()
    }
}

fn pointer_input(body: &RigidContraption, cell: &BlockCell) -> u8 {
    body.onboard
        .signals
        .get(&cell.local)
        .copied()
        .unwrap_or(0)
        .min(15)
}

fn set_powered(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    state: &CreateState,
    powered: bool,
) -> bool {
    if state.flag("powered") == powered {
        return false;
    }
    let Some(block) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(next) = super::with_prop(
        host,
        block,
        "powered",
        if powered { "true" } else { "false" },
    ) else {
        return false;
    };
    level.set_block(
        host,
        pos,
        next,
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    ) == Ok(true)
}

fn tick_world(
    host: &mut dyn ServerHost,
    pos: Pos,
    data: &mut Compound,
    items: &[Option<ItemStack>],
) -> bool {
    let Some(level) = host.level(host.dimension()) else {
        return false;
    };
    let Some(block) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(text) = host.block_state_string(block) else {
        return false;
    };
    let state = CreateState::parse(&text);
    if !handles(&state.name) {
        return false;
    }
    let before = data.clone();
    copy_filter(&*host, items, data);
    let mut changed_state = false;
    match state.name.as_str() {
        OPTICAL => {
            let hit = ground_ray(&*host, level, &state, data, pos).and_then(|(_, hit)| hit);
            let distance = hit
                .as_ref()
                .filter(|hit| optical_matches(data, &hit.block, hit.fluid.as_deref()))
                .map(|hit| hit.distance);
            let powered = write_optical(data, distance);
            changed_state = set_powered(host, level, pos, &state, powered);
        }
        POINTER => {
            let raw = level
                .best_neighbor_signal(&*host, pos)
                .unwrap_or(0)
                .clamp(0, 15) as u8;
            let power = pointer_power(&state, raw);
            if let Some((ray, hit)) = ground_ray(&*host, level, &state, data, pos) {
                write_pointer(data, raw, hit.as_ref().map(|hit| hit.point));
                pointers().insert(
                    (host.dimension(), pos),
                    PointerReading {
                        origin: ray.origin,
                        target: hit.as_ref().map(|hit| hit.target),
                        point: hit.as_ref().map(|hit| hit.point),
                        face: hit.as_ref().and_then(|hit| hit.face),
                        beam: Beam::new(data, power),
                    },
                );
            } else {
                write_pointer(data, raw, None);
                pointers().remove(&(host.dimension(), pos));
            }
        }
        LASER => {
            let hits = laser_hits_world(&state, data, host.dimension(), pos);
            let pending = number(data, "PendingPower").unwrap_or(0).clamp(0, 15) as u8;
            let mut next = pending;
            let current = advance(data, &mut next, hits);
            data.insert("PendingPower".into(), Tag::Int(i32::from(next)));
            changed_state = set_powered(host, level, pos, &state, current > 0);
        }
        _ => return false,
    }
    let changed_data = *data != before;
    let new_state = if changed_state {
        level
            .block_state(&*host, pos)
            .and_then(|next| host.block_state_string(next))
            .map(|s| CreateState::parse(&s))
            .unwrap_or(state)
    } else {
        state
    };
    publish(host, level, pos, &new_state, data);
    if changed_data {
        host.block_entity_sync(pos);
    }
    changed_state || changed_data
}

pub(super) fn tick_vessel(
    dimension: &str,
    body: &RigidContraption,
    index: usize,
    rays: &VesselRays,
    onboard_pointers: &[PointerReading],
    mut cargo: CargoBlock,
) -> Result<Option<CargoBlock>, Text> {
    let cell = &body.blocks[index];
    if !handles(&cell.id) {
        return Ok(None);
    }
    let mut state = CreateState::parse(&cargo.state);
    let previous = cargo.data()?;
    let mut data = previous.clone().unwrap_or_else(|| initial(&cell.id));
    copy_filter_from_data(&mut data);
    match cell.id.as_str() {
        OPTICAL => {
            let distance = rays
                .optical
                .get(&index)
                .and_then(Option::as_ref)
                .filter(|h| optical_matches(&data, &h.block, h.fluid.as_deref()))
                .map(|h| h.distance);
            let powered = write_optical(&mut data, distance);
            state.set("powered", if powered { "true" } else { "false" });
        }
        POINTER => {
            let raw = pointer_input(body, cell);
            write_pointer(
                &mut data,
                raw,
                rays.pointers.get(&index).and_then(|hit| hit.point),
            );
        }
        LASER => {
            let hits =
                laser_hits_vessel(&state, &data, dimension, body.id, index, onboard_pointers);
            let pending = number(&data, "PendingPower").unwrap_or(0).clamp(0, 15) as u8;
            let mut next = pending;
            let current = advance(&mut data, &mut next, hits);
            data.insert("PendingPower".into(), Tag::Int(i32::from(next)));
            state.set("powered", if current > 0 { "true" } else { "false" });
        }
        _ => return Ok(None),
    }
    if previous.as_ref() == Some(&data) && cargo.state == state.text() {
        return Ok(None);
    }
    cargo.state = state.text();
    cargo.replace_data(&data)?;
    Ok(Some(cargo))
}

/// Apply dye/lens configuration without consuming the held item. Filter items use
/// the declared one-slot container and are therefore handled by the host menu.
pub(crate) fn interact_world(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: Pos,
    event: &mod_api::RightClickBlockEvent<'_>,
) -> bool {
    if player.may_build(&*host) != Some(true)
        || player.is_secondary_use_active(&*host) == Some(true)
        || player
            .game_mode(&*host)
            .is_some_and(|mode| mode as i32 == 3)
    {
        return false;
    }
    let Some(block) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(text) = host.block_state_string(block) else {
        return false;
    };
    let id = text.split('[').next().unwrap_or_default();
    if !handles(id) {
        return false;
    }
    let Some(stack) = event.click.stack else {
        return false;
    };
    let held = stack.item().id(&*host);
    if id != OPTICAL && id != POINTER {
        return false;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let Some(mut data) = entity.data(&*host) else {
        return false;
    };
    if !apply_item(id, &mut data, &held) {
        return false;
    }
    if entity.replace_data(host, data) == Ok(true) {
        host.block_entity_sync(pos);
    }
    true
}
struct Optics(&'static str);

#[mod_api::horizon_part]
impl BlockPart for Optics {
    fn is_signal_source(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::IsSignalSourceEvent,
    ) {
        event.source = true;
    }
    fn should_check_weak_power(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::ShouldCheckWeakPowerEvent,
    ) {
        event.check = false;
    }
    fn should_redstone_wire_connect_to(
        &self,
        _: &dyn mod_api::LevelHost,
        event: &mut mod_api::ShouldRedstoneWireConnectToEvent,
    ) {
        event.connected = event.direction.is_some();
    }
    fn block_signal(&self, level: &dyn mod_api::LevelHost, event: &mut mod_api::BlockSignalEvent) {
        event.signal = 0;
        if event.direct {
            return;
        }
        let Some(face) = Dir::from_normal(event.face.normal()) else {
            return;
        };
        let key = (
            event.dimension.key().id(),
            [event.pos.x, event.pos.y, event.pos.z],
        );
        if let Some(levels) = outputs().get(&key) {
            event.signal = i32::from(levels[face as usize]);
        }
        let _ = level;
    }
    fn on_block_state_change(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::OnBlockStateChangeEvent,
    ) {
        if let mod_api::LevelSide::Server(level) = level
            && level.state_block(event.old) != level.state_block(event.new)
        {
            let key = (
                event.dimension.key().id(),
                [event.pos.x, event.pos.y, event.pos.z],
            );
            outputs().remove(&key);
            pointers().remove(&key);
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Optics {
    fn block_entity(
        &self,
        _: mod_api::LevelSide<'_>,
        _: &mut mod_api::BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(initial(self.0))
    }
    fn block_entity_on_load(
        &self,
        host: HostSide<'_>,
        event: &mut mod_api::BlockEntityOnLoadEvent,
    ) {
        if let HostSide::Server(host) = host
            && let Some(pos) = event.entity.position(&*host)
            && let Some(level) = event.entity.level(&*host)
            && let Some(block) = level.block_state(&*host, pos)
        {
            if let Some(text) = host.block_state_string(block) {
                let state = CreateState::parse(&text);
                if let Some(data) = event.entity.data(&*host) {
                    publish(host, level, pos, &state, &data);
                }
            }
        }
    }
    fn on_chunk_unloaded(&self, host: HostSide<'_>, event: &mut mod_api::OnChunkUnloadedEvent<'_>) {
        if let HostSide::Server(host) = host {
            outputs().remove(&(host.dimension(), event.pos));
            pointers().remove(&(host.dimension(), event.pos));
        }
    }
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut tag = initial(self.0);
        for key in [
            "Opacity",
            "TachyonRayDistance",
            "LaserColor",
            "Rainbow",
            "HitPos",
            "BestPower",
            "CurrentPower",
            "UpdateCooldown",
            "PendingPower",
            "TachyonClosestHitDistance",
        ] {
            if let Some(value) = event.entity.nbt.get(&key.into()) {
                tag.insert(key.into(), value.clone());
            }
        }
        Some(tag)
    }
    fn block_entity_ticks(
        &self,
        _: &dyn mod_api::Host,
        event: &mut mod_api::BlockEntityTicksEvent<'_>,
    ) {
        event.ticks = true;
    }
    fn block_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::BlockEntityTickEvent<'_>,
    ) {
        let items = event.entity.items.clone();
        if !tick_world(host, event.pos, &mut event.entity.nbt, &items) {
            *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn filtered(id: &str) -> Compound {
        let stack = Tag::compound([("id", Tag::String(id.into())), ("count", Tag::Int(1))]);
        Compound::from([("Filter".into(), stack)])
    }

    #[test]
    fn laser_sensor_uses_the_registered_ir_block_entity_type() {
        assert_eq!(block_entity_type_name(OPTICAL), Some("optical_sensor"));
        assert_eq!(block_entity_type_name(LASER), Some("ir_sensor"));
        assert_eq!(block_entity_type_name(POINTER), Some("laser_pointer"));
        assert_eq!(block_entity_type_name("simulated:other"), None);
    }

    #[test]
    fn all_lens_states_redirect_rays_but_keep_the_horizontal_output_mask() {
        for face in [Dir::North, Dir::West, Dir::South, Dir::East] {
            for (target, normal) in [("floor", Dir::Down), ("wall", face), ("ceiling", Dir::Up)] {
                for id in [OPTICAL, LASER] {
                    for lit in [false, true] {
                        let state = CreateState::new(id)
                            .with("facing", face.name())
                            .with("target", target)
                            .with("powered", if lit { "true" } else { "false" });
                        assert_eq!(facing(&state), Some(normal));
                        let mut data = Compound::from([("CurrentPower".into(), Tag::Int(8))]);
                        assert!(write_optical(&mut data, Some(7.5)));
                        let mut m = Machine {
                            properties: state.props,
                            ..Default::default()
                        };
                        project(id, lit, &data, &mut m);
                        let power = if id == LASER || lit { 8 } else { 0 };
                        assert_eq!(m.signal, power);
                        let expected =
                            Dir::ALL.map(|d| if id == OPTICAL && d == face { 0 } else { power });
                        assert_eq!(m.face_power, Some(expected));
                    }
                }
            }
        }
        for d in Dir::ALL {
            let pointer = CreateState::new(POINTER).with("facing", d.name());
            assert_eq!(facing(&pointer), Some(d));
            assert_eq!(sides(POINTER, d, 15), [0; 6]);
        }
    }

    #[test]
    fn ranges_default_to_max_and_clip_invalid_settings() {
        for (val, optical, pointer) in [
            (None, 15.5, 100.),
            (Some(500), 15.5, 100.),
            (Some(4), 4.5, 4.),
            (Some(-5), 1.5, 1.),
        ] {
            let mut data = Compound::new();
            if let Some(n) = val {
                data.insert("ScrollValue".into(), Tag::Int(n));
            }
            assert_eq!(length(OPTICAL, &data), optical);
            assert_eq!(length(POINTER, &data), pointer);
            assert_eq!(length(LASER, &data), 0.);
        }
    }

    #[test]
    fn filters_check_the_first_obstruction_including_waterlogged_blocks() {
        let stone = filtered("minecraft:stone");
        assert!(!fluid_filter(&stone));
        assert!(optical_matches(&Compound::new(), "minecraft:dirt", None));
        assert!(optical_matches(&stone, "minecraft:stone", None));
        assert!(!optical_matches(&stone, "minecraft:dirt", None));
        let water = filtered("minecraft:water_bucket");
        assert!(fluid_filter(&water));
        let block = "minecraft:oak_stairs";
        assert!(optical_matches(&water, block, Some("minecraft:water")));
        assert!(optical_matches(
            &water,
            block,
            Some("minecraft:flowing_water")
        ));
        assert!(!optical_matches(&water, block, Some("other:water")));
        assert!(!optical_matches(&water, block, Some("minecraft:lava")));
        assert!(!optical_matches(&water, block, None));
    }

    #[test]
    fn vessel_filter_follows_the_saved_single_slot_inventory() {
        let mut data = Compound::from([(
            "Items".into(),
            Tag::List(vec![Tag::compound([
                ("Slot", Tag::Byte(0)),
                ("id", Tag::String("minecraft:stone".into())),
                ("count", Tag::Int(7)),
            ])]),
        )]);
        copy_filter_from_data(&mut data);
        assert_eq!(filter(&data).as_deref(), Some("minecraft:stone"));
        assert!(optical_matches(&data, "minecraft:stone", None));
        assert!(!optical_matches(&data, "minecraft:dirt", None));
        data.insert("Items".into(), Tag::List(Vec::new()));
        copy_filter_from_data(&mut data);
        assert!(filter(&data).is_none());
    }

    #[test]
    fn optical_signal_rounds_from_face_and_lit_hit_can_emit_zero() {
        let mut data = Compound::new();
        for (d, power) in [(0., 15), (0.5, 15), (7.5, 8), (8., 7), (15., 0), (15.5, 0)] {
            assert!(write_optical(&mut data, Some(d)));
            assert_eq!(output(OPTICAL, true, &data), power);
            assert_eq!(output(OPTICAL, false, &data), 0);
        }
        data.insert("ScrollValue".into(), Tag::Int(1));
        assert!(write_optical(&mut data, Some(0.75)));
        assert_eq!(output(OPTICAL, true, &data), 8);
        for miss in [None, Some(1.6), Some(-0.1), Some(f64::NAN)] {
            assert!(!write_optical(&mut data, miss));
            assert_eq!(output(OPTICAL, true, &data), 0);
        }
    }

    #[test]
    fn optical_dye_uses_squared_grayscale_text_intensity() {
        let mut data = Compound::new();
        for (color, channel) in [
            ("white", 255),
            ("light_gray", 211),
            ("gray", 128),
            ("black", 0),
        ] {
            let item = format!("minecraft:{color}_dye");
            assert!(apply_item(OPTICAL, &mut data, &item));
            assert!(apply_item(OPTICAL, &mut data, &item));
            let value = channel as f32 / 255.;
            assert_eq!(opacity(&data), value * value);
        }
        assert!(!apply_item(OPTICAL, &mut data, "minecraft:red_dye"));
        assert_eq!(opacity(&data), 0.);
    }

    #[test]
    fn inverted_pointer_keeps_raw_input_and_resets_hit_after_a_miss() {
        let normal = CreateState::new(POINTER);
        let inverted = normal.clone().with("inverted", "true");
        assert_eq!(pointer_power(&normal, 4), 4);
        assert_eq!(pointer_power(&inverted, 4), 11);
        assert_eq!(pointer_power(&inverted, 0), 15);
        assert_eq!(pointer_power(&inverted, 99), 0);
        let mut data = Compound::new();
        write_pointer(&mut data, 4, Some([1., -2., 3.]));
        assert_eq!(number(&data, "BestPower"), Some(4));
        let expected = [1.0_f64, -2., 3.].map(|v| Tag::Double(v.to_bits()));
        assert_eq!(
            data.get(&"HitPos".into()),
            Some(&Tag::List(expected.into()))
        );
        for miss in [None, Some([f64::NAN, 2., 3.])] {
            write_pointer(&mut data, 15, miss);
            assert_eq!(
                data.get(&"HitPos".into()),
                Some(&Tag::List(vec![Tag::Double(0); 3]))
            );
        }
    }

    #[test]
    fn supported_onboard_items_roundtrip_through_cargo_data() {
        let mut optical: CargoBlock =
            serde_json::from_str(r#"{"state":"simulated:optical_sensor[facing=north]"}"#).unwrap();
        assert!(apply_cargo_item(&mut optical, OPTICAL, "minecraft:gray_dye").unwrap());
        let optical_data = optical.data().unwrap().unwrap();
        assert_eq!(optical.revision, 1);
        assert_eq!(opacity(&optical_data), (128_f32 / 255.).powi(2));

        let mut pointer: CargoBlock =
            serde_json::from_str(r#"{"state":"simulated:laser_pointer[facing=north]"}"#).unwrap();
        assert!(apply_cargo_item(&mut pointer, POINTER, "minecraft:red_dye").unwrap());
        let pointer_data = pointer.data().unwrap().unwrap();
        assert_eq!(pointer.revision, 1);
        assert_eq!(number(&pointer_data, "LaserColor"), Some(0xff0000));
        assert_eq!(number(&pointer_data, "Rainbow"), Some(0));
    }

    #[test]
    fn pointer_dye_preserves_rainbow_and_amethyst_resets_both_settings() {
        let mut data = Compound::new();
        let lens = filtered(LENS);
        let rainbow = filtered(RAINBOW);
        let red = filtered("minecraft:red_dye");
        assert!(!apply_item(POINTER, &mut data, LENS));
        assert!(Beam::new(&data, 7).matches(&lens));
        assert!(apply_item(POINTER, &mut data, "minecraft:red_dye"));
        let beam = Beam::new(&data, 7);
        assert_eq!(beam.color, 0xff0000);
        assert!(beam.matches(&red));
        assert!(!beam.matches(&lens));
        assert!(!beam.matches(&rainbow));
        assert!(apply_item(POINTER, &mut data, RAINBOW));
        assert!(!apply_item(POINTER, &mut data, RAINBOW));
        let beam = Beam::new(&data, 7);
        assert!(beam.matches(&rainbow));
        assert!(!beam.matches(&red));
        assert!(apply_item(POINTER, &mut data, "minecraft:green_dye"));
        assert!(Beam::new(&data, 7).matches(&rainbow));
        assert!(apply_item(POINTER, &mut data, LENS));
        assert_eq!(Beam::new(&data, 7), Beam::new(&Compound::new(), 7));
    }

    #[test]
    fn laser_receiver_uses_only_pointer_readings_from_its_dimension() {
        let state = CreateState::new(LASER).with("facing", "north");
        let data = Compound::new();
        let target = PointerTarget::World([0, 0, 0]);
        let reading = PointerReading {
            origin: [0.5, 0.5, -3.0],
            target: Some(target),
            point: Some([0.5, 0.5, 0.0]),
            face: Some(Dir::North),
            beam: Beam::new(&Compound::new(), 12),
        };
        let cache = PointerCache::from([
            (("minecraft:overworld", [3, 0, 0]), reading),
            (("minecraft:the_nether", [3, 0, 0]), reading),
        ]);
        let overworld = pointer_hits(
            &state,
            &data,
            target,
            pointer_readings_in_dimension(&cache, "minecraft:overworld"),
        );
        let nether = pointer_hits(
            &state,
            &data,
            target,
            pointer_readings_in_dimension(&cache, "minecraft:the_nether"),
        );
        let end = pointer_hits(
            &state,
            &data,
            target,
            pointer_readings_in_dimension(&cache, "minecraft:the_end"),
        );
        assert_eq!(overworld.power, 12);
        assert_eq!(nether.power, 12);
        assert_eq!(end, Hits::default());
    }

    #[test]
    fn beams_stop_at_nearest_hull_and_report_the_rotated_receivers_local_face() {
        use aeronautics_physics::{Facing, math::quat_from_euler};
        let mut receiver = RigidContraption::from_blocks(
            9,
            [0., 64., 5.],
            vec![BlockCell::new([0; 3], LASER, Facing::East)],
        );
        receiver.orientation = quat_from_euler(std::f64::consts::FRAC_PI_2, 0., 0.);
        let obstruction = RigidContraption::from_blocks(
            14,
            [0., 64., 3.],
            vec![BlockCell::new([0; 3], "minecraft:stone", Facing::North)],
        );
        let source = RigidContraption::from_blocks(
            7,
            [0., 64., 0.],
            vec![BlockCell::new([0; 3], POINTER, Facing::South)],
        );
        let ray = Ray::new(source.local_to_world([0.5; 3]), [0., 0., 1.], 10.);
        let vessels = [(9, &receiver), (7, &source)];
        let hit = ray.with_vessels(None, &vessels).unwrap();
        assert_eq!(hit.target, PointerTarget::Vessel { id: 9, index: 0 });
        assert_eq!(hit.face, Some(Dir::East));
        assert!((hit.distance - 3.99).abs() < 1e-8);
        let hit = ray
            .with_vessels(None, &[(9, &receiver), (14, &obstruction)])
            .unwrap();
        assert_eq!(hit.block, "minecraft:stone");
        let world = RayHit {
            distance: 1.0,
            block: "minecraft:water".into(),
            fluid: Some("minecraft:water".into()),
            point: ray.point(1.),
            target: PointerTarget::World([0, 64, 2]),
            face: Some(Dir::North),
        };
        let first = ray.with_vessels(Some(world), &vessels).unwrap();
        assert_eq!(first.target, PointerTarget::World([0, 64, 2]));
        assert_eq!(first.fluid.as_deref(), Some("minecraft:water"));
    }

    #[test]
    fn carried_pointer_can_light_ground_sensor_until_its_dimension_stops_reporting_it() {
        let _guard = super::super::TEST_STATE
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let state = CreateState::new(LASER).with("facing", "north");
        let data = Compound::new();
        let pos = [1, 64, 3];
        let dimension = "tachyon:optics_test";
        let pointer = PointerReading {
            origin: [1.5, 64.5, -3.0],
            target: Some(PointerTarget::World(pos)),
            point: Some([1.5, 64.5, 3.0]),
            face: Some(Dir::North),
            beam: Beam::new(&data, 8),
        };
        publish_onboard_pointers(dimension, vec![pointer]);
        assert_eq!(laser_hits_world(&state, &data, dimension, pos).power, 8);
        assert_eq!(
            laser_hits_world(&state, &data, "tachyon:other", pos).power,
            0
        );
        publish_onboard_pointers(dimension, Vec::new());
        assert_eq!(laser_hits_world(&state, &data, dimension, pos).power, 0);
    }

    #[test]
    fn laser_receiver_requires_the_first_hit_block_and_correct_face() {
        let state = CreateState::new(LASER).with("facing", "north");
        let data = Compound::new();
        let target = PointerTarget::World([0, 0, 0]);
        let reading = |target, face| PointerReading {
            origin: [0.5, 0.5, -3.0],
            target: Some(target),
            point: Some([0.5, 0.5, 0.0]),
            face: Some(face),
            beam: Beam::new(&Compound::new(), 12),
        };
        assert_eq!(
            pointer_hits(&state, &data, target, [reading(target, Dir::North)]).power,
            12
        );
        assert_eq!(
            pointer_hits(&state, &data, target, [reading(target, Dir::South)]),
            Hits::default()
        );
        // A nearer obstruction is the pointer's first target, so the sensor behind it is dark.
        assert_eq!(
            pointer_hits(
                &state,
                &data,
                target,
                [reading(PointerTarget::World([0, 0, -1]), Dir::North)],
            ),
            Hits::default()
        );
    }

    #[test]
    fn onboard_receiver_uses_exact_hull_target_and_inverted_pointer_input() {
        let state = CreateState::new(LASER).with("facing", "north");
        let inverted = CreateState::new(POINTER).with("inverted", "true");
        let target = PointerTarget::Vessel { id: 41, index: 7 };
        let reading = PointerReading {
            origin: [0.5, 0.5, -3.5],
            target: Some(target),
            point: Some([0.5, 0.5, 0.0]),
            face: Some(Dir::North),
            beam: Beam::new(&Compound::new(), pointer_power(&inverted, 4)),
        };
        let hits = pointer_hits(&state, &Compound::new(), target, [reading]);
        assert_eq!(hits.power, 11);

        let mut data = Compound::new();
        let mut pending = 0;
        assert_eq!(advance(&mut data, &mut pending, hits), 0);
        assert_eq!(pending, 11);
        assert_eq!(advance(&mut data, &mut pending, Hits::default()), 11);
        assert_eq!(output(LASER, true, &data), 11);
        let mut machine = Machine {
            properties: state.props.clone(),
            ..Default::default()
        };
        project(LASER, true, &data, &mut machine);
        assert_eq!(machine.signal, 11);
        assert_eq!(machine.face_power, Some([11; 6]));

        assert_eq!(
            pointer_hits(
                &state,
                &data,
                PointerTarget::Vessel { id: 41, index: 8 },
                [reading],
            ),
            Hits::default()
        );
    }

    #[test]
    fn receiver_requires_lens_face_and_aggregates_nearest_and_strongest_independently() {
        let state = CreateState::parse("simulated:laser_sensor[facing=north,target=ceiling]");
        let lens = filtered(LENS);
        let beam = |power| Beam::new(&Compound::new(), power);
        let mut hits = Hits::default();
        hits.accept(&state, &lens, Dir::North, beam(15), 1.);
        hits.accept(&state, &filtered(RAINBOW), Dir::Up, beam(15), 1.);
        hits.accept(&state, &lens, Dir::Up, beam(0), 1.);
        assert_eq!(hits, Hits::default());
        hits.accept(&state, &lens, Dir::Up, beam(5), 3.1);
        hits.accept(&state, &lens, Dir::Up, beam(12), 88.);
        assert_eq!(
            hits,
            Hits {
                power: 12,
                distance: f64::from(3.1_f32)
            }
        );
        let mut data = lens.clone();
        let mut next = 0;
        assert_eq!(advance(&mut data, &mut next, hits), 0);
        assert_eq!(next, 12);
        assert_eq!(
            data.get(&"TachyonClosestHitDistance".into()),
            Some(&Tag::Double(hits.distance.to_bits()))
        );
        assert_eq!(data.get(&"Filter".into()), lens.get(&"Filter".into()));
    }

    #[test]
    fn a_pulse_is_delayed_one_tick_and_stretches_to_three_ticks() {
        let mut data = Compound::new();
        let mut next = 0;
        let powers = [8, 0, 0, 0, 0, 7, 7, 7, 7].map(|power| {
            let current = advance(
                &mut data,
                &mut next,
                Hits {
                    power,
                    ..Hits::default()
                },
            );
            (current, number(&data, "UpdateCooldown").unwrap())
        });
        assert_eq!(
            powers,
            [
                (0, 0),
                (8, 2),
                (8, 1),
                (8, 0),
                (0, 2),
                (0, 1),
                (0, 0),
                (7, 2),
                (7, 1)
            ]
        );
    }

    #[test]
    fn active_analog_changes_bypass_edge_cooldown_and_pending_input_is_transient() {
        let mut data = Compound::new();
        let mut next = 0;
        let powers = [6, 9, 3, 14].map(|power| {
            advance(
                &mut data,
                &mut next,
                Hits {
                    power,
                    ..Hits::default()
                },
            )
        });
        assert_eq!(powers, [0, 6, 9, 3]);
        assert_eq!(next, 14);
        assert_eq!(number(&data, "UpdateCooldown"), Some(0));
        let mut loaded = data.clone();
        assert_eq!(output(LASER, true, &loaded), 3);
        let mut fresh = 0;
        assert_eq!(advance(&mut loaded, &mut fresh, Hits::default()), 0);
        assert_eq!(advance(&mut data, &mut next, Hits::default()), 14);
    }

    #[test]
    fn fluid_ray_uses_the_nearest_intersection_and_entry_face() {
        let hit = ray_fluid_hit_by([0.5, 0.25, 0.5], [4.5, 0.25, 0.5], |pos| match pos[0] {
            1 => Some(("minecraft:flowing_water".into(), 0.5, false)),
            3 => Some(("minecraft:lava".into(), 1.0, false)),
            _ => None,
        })
        .unwrap();
        assert_eq!(hit.pos, [1, 0, 0]);
        assert_eq!(hit.id, "minecraft:flowing_water");
        assert!((hit.distance - 0.5).abs() < 1e-9);
        assert_eq!(hit.face, Some(Dir::West));
        assert_eq!(hit.point, [1., 0.25, 0.5]);
    }

    #[test]
    fn fluid_ray_respects_partial_height_and_matching_fluid_above() {
        let sample = |pos: Pos| (pos == [1, 0, 0]).then(|| ("minecraft:water".into(), 0.5, false));
        assert!(ray_fluid_hit_by([0.5, 0.75, 0.5], [2.5, 0.75, 0.5], sample).is_none());

        let stacked = |pos: Pos| (pos == [1, 0, 0]).then(|| ("minecraft:water".into(), 0.5, true));
        let hit = ray_fluid_hit_by([0.5, 0.75, 0.5], [2.5, 0.75, 0.5], stacked).unwrap();
        assert_eq!(hit.pos, [1, 0, 0]);
        assert_eq!(hit.face, Some(Dir::West));
    }

    #[test]
    fn malformed_tags_are_bounded_and_unrelated_data_survives_writes() {
        let mut data = Compound::from([
            ("Custom".into(), Tag::Long(42)),
            ("CurrentPower".into(), Tag::Int(888)),
            ("UpdateCooldown".into(), Tag::Int(88)),
            ("Opacity".into(), Tag::Float(f32::NAN.to_bits())),
            (
                "TachyonRayDistance".into(),
                Tag::Float(f32::NEG_INFINITY.to_bits()),
            ),
        ]);
        assert_eq!(output(OPTICAL, true, &data), 0);
        assert_eq!(output(LASER, false, &data), 15);
        assert_eq!(opacity(&data), 1.);
        let mut next = 0;
        assert_eq!(advance(&mut data, &mut next, Hits::default()), 15);
        assert_eq!(number(&data, "UpdateCooldown"), Some(2));
        write_pointer(&mut data, 99, None);
        write_optical(&mut data, None);
        assert_eq!(number(&data, "BestPower"), Some(15));
        assert_eq!(data.get(&"Custom".into()), Some(&Tag::Long(42)));
    }
}
