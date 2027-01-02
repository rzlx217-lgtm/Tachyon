//! The flight computer's findings. Only the server inspects the world. The
//! client receives finished numbers and a small drawing of the hull.
use mod_api::{Text, text::TextContent};
use mod_quantum_voyages::rocket::{self as q, blueprint as b};
use serde::{Deserialize, Serialize};

/// How a hull block is drawn on the instruments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Skin,
    Frame,
    Cabin,
    Engine,
    Tank,
    Cargo,
}

impl Part {
    pub(crate) fn of(id: &str) -> Self {
        match id {
            q::ENGINE | b::HEAVY | b::BELL => Self::Engine,
            q::COCKPIT | b::GLASS | b::SEAT => Self::Cabin,
            q::TANK => Self::Tank,
            q::CARGO | b::RACK => Self::Cargo,
            b::BLACK | b::FRAME | b::INTERSTAGE | b::JOINT | b::CHAMBER | b::FUEL_MANIFOLD => {
                Self::Frame
            }
            id if b::payload(id) => Self::Cargo,
            _ => Self::Skin,
        }
    }

    fn from_index(n: i16) -> Option<Self> {
        use Part::*;
        [Skin, Frame, Cabin, Engine, Tank, Cargo]
            .get(usize::try_from(n).ok()?)
            .copied()
    }
}

/// The drawing stops here. A longer structure is refused as a rocket anyway.
const REACH: i32 = 512;
const ARGUMENT: usize = 64;

/// A translated message that the computer shows instead of sending it to chat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub key: String,
    pub args: Vec<String>,
}

impl From<Text> for Notice {
    fn from(text: Text) -> Self {
        let plain = |text: Text| match text.content {
            TextContent::Literal(s) => s,
            TextContent::Translatable { key, .. } => key,
            _ => String::new(),
        };
        match text.content {
            TextContent::Translatable { key, arguments, .. } => Self {
                key,
                args: arguments
                    .into_iter()
                    .take(8)
                    .map(|arg| plain(arg).chars().take(ARGUMENT).collect())
                    .collect(),
            },
            _ => Self {
                key: "create_quantum.failed".into(),
                args: Vec::new(),
            },
        }
    }
}

/// Numbers that exist only once the airframe passes every structural rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rating {
    /// Thrust over local weight and the least that may launch, in percent.
    pub lift: [i32; 2],
    /// How far the centre of mass can still move, in millimetres.
    pub margin: i32,
    /// Charge and capacity of the stage that flies to the destination.
    pub fuel: [i32; 2],
    /// Charge, capacity and need of a separate lower stage.
    pub lower: Option<[i32; 3]>,
    /// Price of a lunar round trip for the upper stage. The belt costs twice that.
    pub fare: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Survey {
    pub dimension: String,
    /// X, Y, Z and the drawing class of every block in the hull.
    pub hull: Vec<[i16; 4]>,
    /// Cockpits, engines, chambers, tanks, hatches, seats, boosters.
    pub parts: [u16; 7],
    pub mass: i32,
    pub size: [i32; 3],
    pub rating: Option<Rating>,
    /// The first thing to fix. `None` clears the rocket for launch.
    pub notice: Option<Notice>,
}

impl Survey {
    pub(crate) fn new(dimension: &str) -> Self {
        Self {
            dimension: dimension.into(),
            hull: Vec::new(),
            parts: [0; 7],
            mass: 0,
            size: [0; 3],
            rating: None,
            notice: None,
        }
    }

    /// Draw the structure even when it is far too large to fly.
    pub(crate) fn outline(&mut self, cells: &[aeronautics_physics::BlockCell]) {
        self.hull = cells
            .iter()
            .map(|c| {
                let [x, y, z] = c.local.map(|n| n.clamp(-REACH, REACH) as i16);
                [x, y, z, Part::of(&c.id) as i16]
            })
            .collect();
    }

    pub(crate) fn blocks(&self) -> impl Iterator<Item = ([i16; 3], Part)> + '_ {
        self.hull
            .iter()
            .filter_map(|&[x, y, z, part]| Some(([x, y, z], Part::from_index(part)?)))
    }

    pub(super) fn encode(&self, out: &mut Vec<u8>) {
        serde_json::to_writer(out, self).expect("serializable flight survey");
    }

    pub(super) fn decode(bytes: &[u8]) -> Option<Self> {
        let s: Self = serde_json::from_slice(bytes).ok()?;
        // The text may come from any mod whose block refused. Only bound its size.
        let brief = |n: &Notice| {
            n.key.len() <= 128
                && n.args.len() <= 8
                && n.args.iter().all(|a| a.chars().count() <= ARGUMENT)
        };
        let valid = (1..=crate::server::MAX_BLOCKS).contains(&s.hull.len())
            && s.dimension.len() <= 128
            && s.hull.iter().all(|c| {
                Part::from_index(c[3]).is_some() && c.iter().all(|n| i32::from(n.abs()) <= REACH)
            })
            && s.size.iter().all(|n| (1..=4096).contains(n))
            && s.notice.as_ref().is_none_or(brief);
        valid.then_some(s)
    }
}

#[test]
fn a_survey_survives_the_wire_and_refuses_oversized_text_or_geometry() {
    let mut s = Survey::new("minecraft:overworld");
    s.hull = vec![[0, 0, 0, 2], [0, -1, 0, 4], [0, -2, 0, 3]];
    s.size = [1, 3, 1];
    s.rating = Some(Rating {
        lift: [288, 210],
        margin: 1060,
        fuel: [8000, 16000],
        lower: Some([12000, 12000, 12000]),
        fare: 8000,
    });
    s.notice = Some(Notice::from(Text::translate(
        "create_quantum.rocket.pad_at",
        vec![Text::literal("3"), Text::literal("-64")],
    )));
    let turn = |s: &Survey| {
        let mut out = Vec::new();
        s.encode(&mut out);
        Survey::decode(&out)
    };
    assert_eq!(turn(&s).as_ref(), Some(&s));
    assert_eq!(s.notice.as_ref().unwrap().args, ["3", "-64"]);
    assert_eq!(s.blocks().count(), 3);
    for spoil in [
        |s: &mut Survey| s.hull.clear(),
        |s: &mut Survey| s.hull[1][3] = 6,
        |s: &mut Survey| s.hull[1][0] = 900,
        |s: &mut Survey| s.size[1] = 0,
        |s: &mut Survey| s.notice.as_mut().unwrap().key = "k".repeat(129),
        |s: &mut Survey| s.notice.as_mut().unwrap().args = vec!["x".repeat(65)],
    ] {
        let mut bad = s.clone();
        spoil(&mut bad);
        assert_eq!(turn(&bad), None);
    }
}

#[test]
fn an_absurd_structure_or_message_still_opens_the_screen() {
    use aeronautics_physics::{BlockCell, Facing};
    let mut s = Survey::new("minecraft:overworld");
    s.outline(&[
        BlockCell::new([0, 0, 0], q::COCKPIT, Facing::North),
        BlockCell::new([0, 2000, -900], b::PANEL, Facing::North),
    ]);
    s.size = [1, 2001, 901];
    s.notice = Some(Notice::from(Text::translate(
        "another_mod.refusal",
        vec![Text::literal("long ".repeat(80)); 12],
    )));
    let mut out = Vec::new();
    s.encode(&mut out);
    assert_eq!(Survey::decode(&out), Some(s));
}
