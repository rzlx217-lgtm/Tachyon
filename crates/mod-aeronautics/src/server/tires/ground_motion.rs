//! Motion of a wheel on a stationary mount. Send an initial pose and targets
//! when inputs change, so a late viewer can also reconstruct the current angle.
use super::*;
use create_kinetics::Node;
use mod_api::Direction;

const MOTION: &str = "TachyonWheelMotion";

#[derive(Clone, Copy, Default)]
struct Motion {
    tick: i64,
    yaw: f64,
    angle: f64,
    rate: f64,
    target_yaw: f64,
    target_rate: f64,
}

impl Motion {
    fn read(data: &Compound) -> Option<Self> {
        let Tag::Compound(tag) = data.get(&MOTION.into())? else {
            return None;
        };
        let Tag::Long(tick) = tag.get(&"Tick".into())? else {
            return None;
        };
        let number = |key: &str, bound: f64| {
            let Tag::Double(bits) = tag.get(&key.into())? else {
                return None;
            };
            let n = f64::from_bits(*bits);
            (n.abs() <= bound).then_some(n)
        };
        Some(Self {
            tick: *tick,
            yaw: number("Yaw", 30.)?,
            angle: number("Angle", 360.)?,
            rate: number("Rate", 77.)?,
            target_yaw: number("TargetYaw", 30.)?,
            target_rate: number("TargetRate", 77.)?,
        })
    }

    fn tag(self) -> Tag {
        Tag::Compound(Compound::from([
            ("Tick".into(), Tag::Long(self.tick)),
            ("Yaw".into(), Tag::Double(self.yaw.to_bits())),
            ("Angle".into(), Tag::Double(self.angle.to_bits())),
            ("Rate".into(), Tag::Double(self.rate.to_bits())),
            ("TargetYaw".into(), Tag::Double(self.target_yaw.to_bits())),
            ("TargetRate".into(), Tag::Double(self.target_rate.to_bits())),
        ]))
    }

    // WheelMountBlockEntity.tick eases yaw by 40% and speed by 20%.
    // Sum the geometric series of post-tick speeds without replaying ticks.
    fn at(self, tick: i64) -> Self {
        let n = tick.saturating_sub(self.tick).max(0) as f64;
        let weight = 0.8_f64.powf(n);
        let diff = self.rate - self.target_rate;
        Self {
            tick,
            yaw: self.target_yaw + (self.yaw - self.target_yaw) * 0.6_f64.powf(n),
            rate: self.target_rate + diff * weight,
            angle: (self.angle + n * self.target_rate + 4. * diff * (1. - weight)).rem_euclid(360.),
            ..self
        }
    }
}

pub(super) fn clear(data: &mut Compound) -> bool {
    data.remove(&MOTION.into()).is_some()
}

pub(in crate::server) fn update_tag(data: &Compound) -> Compound {
    // Never expose the stack or opaque fields from imported block entities.
    // An explicit empty value also clears the client's previous motion.
    let model = match data.get(&"MountedTire".into()) {
        Some(Tag::String(id)) => TireKind::from_item_id(&id.to_string_lossy()),
        _ => None,
    };
    let motion = model
        .and_then(|_| Motion::read(data))
        .map_or_else(|| Tag::Compound(Compound::new()), Motion::tag);
    Compound::from([
        (
            "MountedTire".into(),
            Tag::String(model.map_or("", TireKind::item_id).into()),
        ),
        (MOTION.into(), motion),
    ])
}

pub(in crate::server) fn pose(data: &Compound, tick: i64, partial: f32) -> (f32, f32) {
    let Some(motion) = Motion::read(data) else {
        return (0., 0.);
    };
    let current = motion.at(tick);
    let t = if tick < motion.tick {
        0.
    } else {
        f64::from(partial.clamp(0., 1.))
    };
    let yaw = current.yaw + t * 0.4 * (current.target_yaw - current.yaw);
    let speed = current.rate + 0.2 * (current.target_rate - current.rate);
    (
        yaw as f32,
        (current.angle + t * speed).rem_euclid(360.) as f32,
    )
}

pub(in crate::server) fn tick(
    host: &dyn ServerHost,
    pos: Pos,
    data: &mut Compound,
    report: impl FnOnce(&'static str, Pos, Node) -> (f32, bool),
) -> bool {
    let dim = host.dimension();
    let Some(level) = host.level(dim) else {
        return false;
    };
    let Some(text) = level
        .block_state(host, pos)
        .and_then(|state| host.block_state_string(state))
    else {
        return false;
    };
    let Some(face) = CreateState::parse(&text).dir("facing") else {
        return false;
    };
    let side = match face {
        Dir::North => Direction::East,
        Dir::East => Direction::South,
        Dir::South => Direction::West,
        Dir::West => Direction::North,
        _ => return false,
    };
    let (rpm, broken) = report(dim, pos, wheels::mount_node(face));
    if !data.contains_key(&"MountedTire".into()) {
        return clear(data);
    }
    let signal = |dir: Direction| {
        let offset = dir.normal();
        let at = [0, 1, 2].map(|i| pos[i] + offset[i]);
        level.signal(host, at, dir).map(|v| v.clamp(0, 15))
    };
    let (Some(right), Some(left), Some(brake), Some(tick)) = (
        signal(side),
        signal(side.opposite()),
        signal(Direction::Up),
        level.game_time(host),
    ) else {
        return false;
    };
    let target_yaw = f64::from(left - right) * 2.;
    let target_rate = if broken || !rpm.is_finite() {
        0.
    } else {
        let sign = if face.axis() == Axis::X { -1. } else { 1. };
        sign * f64::from(rpm.clamp(-create_kinetics::MAX_SPEED, create_kinetics::MAX_SPEED))
            * 0.3
            * f64::from(15 - brake)
            / 15.
    };
    let old = Motion::read(data).unwrap_or_default();
    if old.target_yaw == target_yaw && old.target_rate == target_rate && old.tick <= tick {
        return false;
    }
    let motion = Motion {
        target_yaw,
        target_rate,
        ..old.at(tick)
    };
    data.insert(MOTION.into(), motion.tag());
    true
}
