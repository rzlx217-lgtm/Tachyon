//! Local orbital frame used between two atmospheric flights. Positions are in
//! metres in a scaled system, velocities in metres per second. The origin is the
//! planet centre. A terrain block is never a kilometre-sized collision object.
use crate::PilotInput;
use crate::math::{Vec3, v_add, v_cross, v_dot, v_len, v_norm, v_scale, v_sub};
use serde::{Deserialize, Serialize};

pub const RADIUS: f64 = 1000.;
pub const PARKING: f64 = 1200.;
const MU: f64 = 9_810_000.;
const DT: f64 = 0.05;
const THRUST: f64 = 3.6;
/// Delta-v reserve in the orbital sandbox. The old value made a transfer feel
/// like a menu teleport because a few short burns exhausted the flight almost
/// immediately. This reserve supports a longer coast, correction burns and a
/// deliberate return leg.
pub const BUDGET: f64 = 900.;
/// Fixed simulation steps per tick while coasting with time acceleration.
/// The instruments print this value, so they cannot drift from the integrator.
pub const WARP: u8 = 4;
/// Ticks after insertion before a bare navigation set accepts a transfer.
pub const LOCK_TICKS: u16 = 240;

/// What the hull's support hardware changes in orbit. None of it adds delta-v.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fit {
    pub rcs: usize,
    pub radiators: usize,
}

impl Fit {
    /// Each reaction control unit rolls the hull 20% faster, up to four.
    fn authority(self) -> f64 {
        1. + 0.2 * self.rcs.min(4) as f64
    }

    /// A cooled engine may run 10% harder per radiator, up to four.
    pub fn thrust(self) -> f64 {
        THRUST * (1. + 0.1 * self.radiators.min(4) as f64)
    }
}

/// Each of the first two beacons takes three seconds off the navigation lock.
pub fn lock_ticks(beacons: usize) -> u16 {
    LOCK_TICKS - 60 * beacons.min(2) as u16
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Orbit {
    pub position: Vec3,
    pub velocity: Vec3,
    pub remaining: f64,
    pub goal: f64,
    pub warp: bool,
    pub thrust: Vec3,
    /// Real-time ticks since orbital insertion, used for the visual handoff.
    #[serde(default)]
    pub age: u16,
    /// Manual bank angle in the local orbital frame. Holding roll rotates the
    /// thrust axes gradually instead of only changing a HUD value.
    #[serde(default)]
    pub bank: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Track {
    pub radius: f64,
    pub radial: f64,
    pub speed: f64,
    pub periapsis: f64,
    pub apoapsis: f64,
    pub inclination: f64,
    pub axis: Vec3,
    pub pole: Vec3,
    pub eccentricity: f64,
    pub period: f64,
}

impl Track {
    /// Conic radius at true anomaly. An unbound orbit has no far turning point.
    pub fn point(&self, anomaly: f64) -> Option<Vec3> {
        let (s, c) = anomaly.sin_cos();
        let k = 1. + self.eccentricity * c;
        if k < 0.001 {
            return None;
        }
        let r = self.periapsis * (1. + self.eccentricity) / k;
        let other = v_cross(self.pole, self.axis);
        Some(v_add(v_scale(self.axis, r * c), v_scale(other, r * s)))
    }
}

fn gravity(p: Vec3) -> Vec3 {
    v_scale(p, -MU / v_len(p).max(1.).powi(3))
}

fn limited(v: Vec3, max: f64) -> Vec3 {
    v_scale(v, (max / v_len(v).max(1e-9)).min(1.))
}

impl Orbit {
    pub fn new(outer: bool) -> Self {
        Self {
            position: [PARKING, 0., 0.],
            velocity: [0., 0., (MU / PARKING).sqrt()],
            remaining: BUDGET,
            goal: if outer { 2100. } else { 1600. },
            warp: false,
            thrust: [0.; 3],
            age: 0,
            bank: 0.,
        }
    }

    pub fn track(&self) -> Track {
        let (p, v) = (self.position, self.velocity);
        let r = v_len(p).max(1.);
        let h = v_cross(p, v);
        let normal = v_norm(h);
        let eccentric = v_sub(v_scale(v_cross(v, h), 1. / MU), v_scale(p, 1. / r));
        let e = v_len(eccentric);
        let a = v_dot(h, h) / MU;
        let periapsis = a / (1. + e);
        let apoapsis = if e < 1. { a / (1. - e) } else { f64::INFINITY };
        let major = 0.5 * (periapsis + apoapsis);
        Track {
            radius: r,
            radial: v_dot(p, v) / r,
            speed: v_len(h) / r,
            periapsis,
            apoapsis,
            inclination: (-normal[1]).clamp(-1., 1.).acos().to_degrees(),
            pole: normal,
            axis: if e > 1e-7 {
                v_norm(eccentric)
            } else {
                v_norm(p)
            },
            eccentricity: e,
            period: std::f64::consts::TAU * (major.powi(3) / MU).sqrt(),
        }
    }

    pub fn aligned(&self) -> bool {
        let t = self.track();
        // Require a second burn at the high point. Simply crossing the target
        // radius on an escape trajectory does not establish a safe transfer.
        (t.radius - self.goal).abs() < 95.
            && t.periapsis >= self.goal - 170.
            && t.apoapsis <= self.goal + 170.
            && t.inclination < 8.
    }

    /// On target and past the navigation lock. Only then can a transfer start.
    pub fn ready(&self, beacons: usize) -> bool {
        self.age >= lock_ticks(beacons) && self.aligned()
    }

    /// How many times faster than real time the orbit currently runs.
    pub fn rate(&self) -> u8 {
        if self.warp { WARP } else { 1 }
    }

    pub fn unsafe_path(&self) -> bool {
        let r = v_len(self.position);
        !(RADIUS + 20. ..=4200.).contains(&r)
            || !v_len(self.velocity).is_finite()
            || self.remaining <= 0.
    }

    fn command(&self, input: PilotInput, assist: bool, thrust: f64) -> Vec3 {
        let u = v_norm(self.position);
        let pole = v_norm(v_cross(self.position, self.velocity));
        let forward = v_cross(pole, u);
        if !assist {
            let input = input.clamped();
            let (sin_bank, cos_bank) = self.bank.sin_cos();
            let bank_radial = v_add(v_scale(u, cos_bank), v_scale(pole, sin_bank));
            let bank_pole = v_add(v_scale(pole, cos_bank), v_scale(u, -sin_bank));
            return limited(
                v_scale(
                    v_add(
                        v_add(
                            v_scale(forward, f64::from(input.throttle)),
                            v_scale(bank_radial, f64::from(input.vertical)),
                        ),
                        v_scale(bank_pole, f64::from(input.yaw)),
                    ),
                    thrust,
                ),
                thrust,
            );
        }
        let r = v_len(self.position).max(1.);
        let tangent = v_norm([-self.position[2], 0., self.position[0]]);
        let radial = v_dot(self.velocity, u);
        let desired = ((self.goal - r) * 0.12).clamp(-29., 29.);
        let normal = [0., -self.position[1] * 0.05, 0.];
        let circular = (MU / r).sqrt();
        let desired_v = v_add(
            v_scale(tangent, circular),
            v_add(v_scale(u, desired), normal),
        );
        // The tangent rotates while we climb. Half the radial velocity times
        // angular speed is the torque needed to follow the circular-speed curve.
        limited(
            v_add(
                v_scale(v_sub(desired_v, self.velocity), 0.85),
                v_scale(tangent, 0.5 * radial * circular / r),
            ),
            thrust,
        )
    }

    /// Velocity Verlet, with short fixed substeps during time acceleration.
    /// Applying any manual thrust returns to real time immediately.
    pub fn step(&mut self, input: PilotInput, assist: bool) {
        self.step_fitted(input, assist, Fit::default());
    }

    /// Advance the orbit with the hull's support hardware. It changes how fast
    /// the vehicle rolls and burns. The budget and the integrator stay the same.
    pub fn step_fitted(&mut self, input: PilotInput, assist: bool, fit: Fit) {
        self.age = self.age.saturating_add(1);
        if assist {
            self.bank *= 0.92;
        } else {
            self.bank = (self.bank + f64::from(input.roll) * 0.035 * fit.authority())
                .clamp(-std::f64::consts::PI, std::f64::consts::PI);
        }
        let burn = self.command(input, assist, fit.thrust());
        if v_len(burn) > 0.0001 {
            self.warp = false;
        }
        // Warp is an acceleration of time, not a skip. Four fixed substeps keep
        // the trajectory smooth and leave enough time to react to an unsafe
        // periapsis or a plane-change burn.
        for _ in 0..self.rate() {
            if self.unsafe_path() {
                self.thrust = [0.; 3];
                break;
            }
            self.thrust = limited(burn, self.remaining / DT);
            let half = v_scale(v_add(gravity(self.position), self.thrust), 0.5 * DT);
            let velocity = v_add(self.velocity, half);
            self.position = v_add(self.position, v_scale(velocity, DT));
            self.velocity = v_add(
                velocity,
                v_scale(v_add(gravity(self.position), self.thrust), 0.5 * DT),
            );
            self.remaining = (self.remaining - v_len(self.thrust) * DT).max(0.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coasting_conserves_orbital_energy_with_or_without_time_warp() {
        let mut s = Orbit::new(false);
        let initial = s.track();
        for warp in [false, true] {
            s.warp = warp;
            for _ in 0..3000 {
                s.step(PilotInput::default(), false);
            }
            let t = s.track();
            assert!((t.radius - PARKING).abs() < 0.02);
            assert!((t.period - initial.period).abs() < 0.001);
            assert_eq!(s.remaining, BUDGET);
        }
    }

    #[test]
    fn prograde_coast_circularize_and_plane_change_are_independent() {
        for far in [false, true] {
            let mut s = Orbit::new(far);
            let burn = PilotInput {
                throttle: 1.,
                ..Default::default()
            };
            for _ in 0..180 {
                if s.track().apoapsis >= s.goal {
                    break;
                }
                s.step(burn, false);
            }
            assert!(!s.aligned() && s.track().apoapsis >= s.goal);
            assert!((s.track().periapsis - PARKING).abs() < 10.);
            s.warp = true;
            for _ in 0..300 {
                if s.track().radial <= 0. {
                    break;
                }
                s.step(Default::default(), false);
            }
            assert!((s.track().radius - s.goal).abs() < 30.);
            for _ in 0..180 {
                if s.aligned() {
                    break;
                }
                s.step(burn, false);
            }
            assert!(!s.warp && s.aligned(), "{:?}", s.track());
            for _ in 0..70 {
                s.step(
                    PilotInput {
                        yaw: 1.,
                        ..Default::default()
                    },
                    false,
                );
            }
            assert!(s.track().inclination > 8.);
            assert!(!s.aligned());
        }
    }

    #[test]
    fn the_printed_rate_matches_the_steps_taken_while_coasting() {
        let mut warped = Orbit::new(false);
        let mut real = warped;
        warped.warp = true;
        let rate = warped.rate();
        warped.step(PilotInput::default(), false);
        assert!(rate > 1 && warped.warp);
        for _ in 0..rate {
            real.step(PilotInput::default(), false);
        }
        assert_eq!(warped.position, real.position);
    }

    #[test]
    fn manual_roll_builds_a_real_bank_angle_and_assist_recentres_it() {
        let mut orbit = Orbit::new(false);
        for _ in 0..45 {
            orbit.step(
                PilotInput {
                    roll: 1.,
                    ..Default::default()
                },
                false,
            );
        }
        assert!((orbit.bank - 1.575).abs() < 0.02);
        for _ in 0..40 {
            orbit.step(PilotInput::default(), true);
        }
        assert!(orbit.bank.abs() < 0.08);
    }

    #[test]
    fn reaction_control_authority_changes_bank_rate_without_changing_budget() {
        let mut base = Orbit::new(false);
        let mut rcs = base;
        let input = PilotInput {
            roll: 1.,
            ..Default::default()
        };
        for _ in 0..20 {
            base.step(input, false);
            rcs.step_fitted(
                input,
                false,
                Fit {
                    rcs: 9,
                    radiators: 0,
                },
            );
        }
        // Units past the fourth add mass and nothing else.
        assert!((rcs.bank - 1.8 * base.bank).abs() < 1e-9);
        assert_eq!(base.remaining, rcs.remaining);
    }

    #[test]
    fn radiators_shorten_a_burn_without_adding_delta_v() {
        let burn = PilotInput {
            throttle: 1.,
            ..Default::default()
        };
        let empty = |radiators| {
            let mut o = Orbit::new(false);
            let mut ticks = 0;
            while o.remaining > BUDGET - 17.9 {
                o.step_fitted(burn, false, Fit { rcs: 0, radiators });
                ticks += 1;
            }
            ticks
        };
        assert_eq!((empty(0), empty(4)), (100, 72));
        assert_eq!(empty(4), empty(12));
    }

    #[test]
    fn beacons_shorten_the_lock_but_never_skip_it() {
        assert_eq!([0, 1, 2, 9].map(lock_ticks), [240, 180, 120, 120]);
        let mut o = Orbit::new(false);
        while !o.aligned() {
            o.step(PilotInput::default(), true);
        }
        o.age = 150;
        assert!(!o.ready(0) && !o.ready(1) && o.ready(2));
    }

    #[test]
    fn an_escape_or_a_suborbital_path_cannot_transfer() {
        let mut s = Orbit::new(false);
        s.velocity = [0., 0., 160.];
        assert!(s.track().apoapsis.is_infinite() && !s.aligned());
        for _ in 0..1200 {
            s.step(Default::default(), false);
        }
        assert!(s.unsafe_path());
        let mut s = Orbit::new(true);
        for _ in 0..450 {
            s.step(
                PilotInput {
                    throttle: -1.,
                    ..Default::default()
                },
                false,
            );
        }
        assert!(s.unsafe_path());
    }

    #[test]
    fn assist_can_finish_a_partially_flown_transfer_to_either_altitude() {
        for far in [false, true] {
            let mut s = Orbit::new(far);
            for _ in 0..30 {
                s.step(
                    PilotInput {
                        yaw: 0.6,
                        throttle: 0.8,
                        ..Default::default()
                    },
                    false,
                );
            }
            for _ in 0..2000 {
                if s.aligned() {
                    break;
                }
                s.step(Default::default(), true);
            }
            assert!(s.aligned() && s.remaining > 100., "{s:?} {:?}", s.track());
        }
    }
}
