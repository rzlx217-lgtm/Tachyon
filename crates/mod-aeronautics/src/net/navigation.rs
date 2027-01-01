//! Server-only telemetry. No orbital state is ever accepted from a pilot.
use super::*;
use aeronautics_physics::rocket::orbit::{BUDGET, Orbit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FlightMode {
    Pad,
    Countdown,
    Ascent,
    Separate,
    Orbit,
    Approach,
    Landing,
    Abort,
    Interstage,
    Recovering,
}

impl FlightMode {
    pub(crate) fn label(self) -> &'static str {
        use FlightMode::*;
        match self {
            Pad => "armed",
            Countdown => "countdown",
            Ascent => "ascent",
            Separate => "separate",
            Orbit => "orbit",
            Approach => "approach",
            Landing => "landing",
            Abort => "cancelled",
            Interstage => "interstage",
            Recovering => "recovering",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightPanel {
    pub mode: FlightMode,
    pub assist: bool,
    pub seconds: u8,
    pub boosters: u8,
    pub throttle: u8,
    pub hover: u8,
    pub rcs: u8,
    pub landing_legs: u8,
    pub manifolds: u8,
    pub radiators: u8,
    pub beacons: u8,
    pub height: f32,
    pub offset: [f32; 2],
    pub orbit: Option<Orbit>,
}

impl FlightPanel {
    pub(super) fn encode(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&[
            self.mode as u8,
            u8::from(self.assist),
            self.seconds,
            self.boosters,
            self.throttle,
            self.hover,
            self.rcs,
            self.landing_legs,
            self.manifolds,
            self.radiators,
            self.beacons,
        ]);
        for n in [self.height, self.offset[0], self.offset[1]] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        if let Some(o) = self.orbit {
            push_vec3(out, o.position);
            push_vec3(out, o.velocity);
            push_vec3(out, o.thrust);
            push_f64(out, o.remaining);
            push_f64(out, o.goal);
            out.push(u8::from(o.warp));
            out.extend_from_slice(&o.age.to_le_bytes());
            push_f64(out, o.bank);
        }
    }

    pub(super) fn decode(mut r: Reader<'_>) -> Option<Self> {
        use FlightMode::*;
        let mode = *[
            Pad, Countdown, Ascent, Separate, Orbit, Approach, Landing, Abort, Interstage,
            Recovering,
        ]
        .get(r.u8()? as usize)?;
        let assist = r.u8()?;
        let seconds = r.u8()?;
        let boosters = r.u8()?;
        let throttle = r.u8()?;
        let hover = r.u8()?;
        let rcs = r.u8()?;
        let landing_legs = r.u8()?;
        let manifolds = r.u8()?;
        let radiators = r.u8()?;
        let beacons = r.u8()?;
        let height = r.f32()?;
        let offset = [r.f32()?, r.f32()?];
        if assist > 1
            || seconds > 60
            || boosters > 4
            || throttle > 100
            || hover > 100
            || rcs > 16
            || landing_legs > 16
            || manifolds > 16
            || radiators > 16
            || beacons > 16
            || [height, offset[0], offset[1]]
                .iter()
                .any(|x| !x.is_finite() || x.abs() > 4096.)
        {
            return None;
        }
        let orbit = if mode == Orbit {
            let position = r.vec3()?;
            let velocity = r.vec3()?;
            let thrust = r.vec3()?;
            let remaining = r.f64()?;
            let goal = r.f64()?;
            let warp = r.u8()?;
            let age = r.u16()?;
            let bank = r.f64()?;
            if warp > 1
                || !matches!(goal, 1600. | 2100.)
                || !(0. ..=BUDGET).contains(&remaining)
                || !bank.is_finite()
                || bank.abs() > std::f64::consts::PI
                || !position
                    .iter()
                    .chain(&velocity)
                    .chain(&thrust)
                    .all(|v| v.is_finite() && v.abs() <= 5000.)
            {
                return None;
            }
            Some(aeronautics_physics::rocket::orbit::Orbit {
                position,
                velocity,
                thrust,
                remaining,
                goal,
                warp: warp == 1,
                age,
                bank,
            })
        } else {
            None
        };
        r.0.is_empty().then_some(Self {
            mode,
            assist: assist == 1,
            seconds,
            boosters,
            throttle,
            hover,
            rcs,
            landing_legs,
            manifolds,
            radiators,
            beacons,
            height,
            offset,
            orbit,
        })
    }
}

#[test]
fn nav_packet_has_no_partial_or_non_finite_states() {
    let mut panel = FlightPanel {
        mode: FlightMode::Orbit,
        assist: false,
        seconds: 0,
        boosters: 0,
        throttle: 30,
        hover: 42,
        rcs: 2,
        landing_legs: 4,
        manifolds: 1,
        radiators: 2,
        beacons: 1,
        height: 1200.,
        offset: [0.; 2],
        orbit: Some(Orbit::new(false)),
    };
    let packet = |p| ServerMsg::Rocket {
        vessel_id: 2,
        readout: RocketReadout {
            remaining: 18000,
            capacity: 32000,
            guided: true,
            flight: Some(p),
        },
    };
    let bytes = packet(panel).encode();
    assert_eq!(ServerMsg::decode(&bytes), Some(packet(panel)));
    for i in 0..bytes.len() {
        assert_eq!(ServerMsg::decode(&bytes[..i]), None);
    }
    panel.orbit.as_mut().unwrap().position[2] = f64::NAN;
    assert_eq!(ServerMsg::decode(&packet(panel).encode()), None);
    panel.orbit = None;
    panel.mode = FlightMode::Separate;
    assert_eq!(
        ServerMsg::decode(&packet(panel).encode()),
        Some(packet(panel))
    );
}
