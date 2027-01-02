//! Thrust-vector control for the vertical engine. The controller requests a
//! force at the mass centre. Rapier still owns integration, drag and contacts.
use crate::math::{v_len, v_scale, v_sub};
use crate::{GRAVITY, PilotInput, Quat, RigidContraption, Vec3, quat_rotate};

pub mod orbit;

pub const ENGINE_NEWTONS: f64 = 24_000.0;
pub const PAYLOAD_KG: f64 = 1_200.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burn(Vec3);

impl Burn {
    pub fn force(self) -> Vec3 {
        self.0
    }

    /// Energy is billed per 50 ms server tick, including station keeping.
    pub fn cost(self) -> i32 {
        (v_len(self.0) / 1_600.).ceil().max(1.) as i32
    }

    /// Unassisted vertical thrust. Chamber setting is a fraction of actual
    /// available thrust, with aerodynamic drag accounted for separately.
    /// A small lateral gimbal holds the chosen touchdown line.
    pub fn metered(
        body: &RigidContraption,
        engines: usize,
        throttle: f64,
        anchor: Vec3,
    ) -> Option<Self> {
        if engines == 0 || !throttle.is_finite() || throttle <= 0. {
            return None;
        }
        let power = ENGINE_NEWTONS * engines as f64 * throttle.clamp(0., 1.);
        let [vx, _, vz] = body.velocity;
        let [x, _, z] = v_sub(anchor, body.position);
        let needed = [
            (x * 2. - vx * 3.) * body.mass.total_mass,
            (z * 2. - vz * 3.) * body.mass.total_mass,
        ];
        let max = (power * 0.16 / needed[0].hypot(needed[1]).max(0.001)).min(1.);
        let [fx, fz] = needed.map(|v| v * max);
        let up = (power * power - fx * fx - fz * fz).max(0.).sqrt();
        Some(Self([fx, up, fz]))
    }
}

/// Local weight and the vertical pressure drag of the assembled hull.
/// The default leaves other Aeronautics vehicles completely unchanged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Environment {
    gravity: f64,
    drag_area: Option<f64>,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            gravity: GRAVITY,
            drag_area: None,
        }
    }
}

impl Environment {
    pub fn vacuum(relative_gravity: f64) -> Self {
        if !relative_gravity.is_finite() {
            return Self::default();
        }
        Self {
            gravity: GRAVITY * relative_gravity.clamp(0.05, 1.),
            drag_area: Some(0.),
        }
    }

    pub fn atmosphere(drag_area: f64) -> Self {
        Self {
            gravity: GRAVITY,
            drag_area: Some(if drag_area.is_finite() {
                drag_area.clamp(0., 300.)
            } else {
                0.
            }),
        }
    }

    pub fn gravity(self) -> f64 {
        self.gravity
    }

    /// Signed force opposing ascent or descent. It continues at engine cutoff.
    pub(crate) fn drag(self, vy: f64) -> Option<f64> {
        self.drag_area.map(|a| -0.5 * 1.225 * a * vy * vy.abs())
    }

    /// Leave enough room to coast to a stop under local gravity if the
    /// transfer pauses. A bottom-mounted nozzle cannot brake an ascent.
    pub fn speed_limit(self, clearance: f64) -> f64 {
        (1.6 * self.gravity * clearance.max(0.)).sqrt().min(12.)
    }
    pub fn manual(
        self,
        body: &RigidContraption,
        engines: usize,
        input: PilotInput,
    ) -> Option<Burn> {
        let input = input.clamped();
        if body.grounded && (input.vertical <= 0. || input.brake) {
            return None;
        }
        let mut target = quat_rotate(body.orientation, [0., 0., -12. * f64::from(input.throttle)]);
        let vertical = f64::from(input.vertical);
        target[1] = if vertical < 0. {
            vertical * 4.
        } else {
            vertical * 10.
        };
        if input.brake {
            target = [0.; 3];
        }
        self.toward(body, engines, target)
    }

    /// The attitude jets move the hull in the local orbital frame. The same
    /// commands spend delta-v in Orbit::step. Opposed jets cancel the small
    /// residual station gravity and brake drift when a stick is released.
    pub fn translate(
        self,
        body: &RigidContraption,
        engines: usize,
        centre: Vec3,
        input: PilotInput,
    ) -> Option<Burn> {
        let axes = [-input.yaw, input.vertical, -input.throttle];
        let mut force = [0.; 3];
        for (i, axis) in axes.into_iter().enumerate() {
            let reach = if i == 1 { 12. } else { 64. };
            let offset = body.position[i] - centre[i];
            let target = (offset + f64::from(axis) * 8.).clamp(-reach, reach);
            let rate = (target - offset).clamp(-8., 8.);
            force[i] = ((rate - body.velocity[i]) * 2.).clamp(-5., 5.);
        }
        force[1] += self.gravity;
        let demand = v_scale(force, body.mass.total_mass);
        let magnitude = v_len(demand);
        (engines > 0 && magnitude.is_finite() && magnitude > 0.001).then(|| {
            Burn(v_scale(
                demand,
                (engines as f64 * ENGINE_NEWTONS / magnitude).min(1.),
            ))
        })
    }

    /// Wait for a dimension handoff without descending into the launch site.
    pub fn hold(self, body: &RigidContraption, engines: usize, target: Vec3) -> Option<Burn> {
        let drift = v_sub(target, body.position);
        self.toward(body, engines, drift.map(|d| d.clamp(-2., 2.)))
    }

    /// Hold the pad centreline. Slow the final few metres for touchdown.
    pub fn guided(
        self,
        body: &RigidContraption,
        engines: usize,
        anchor: Vec3,
        climb: bool,
        ceiling: f64,
    ) -> Option<Burn> {
        let drift = v_sub(anchor, body.position);
        let vertical = if climb {
            self.speed_limit(ceiling + drift[1] + 3.).min(10.)
        } else {
            (drift[1] * 1.8).clamp(-5., -0.65)
        };
        self.toward(
            body,
            engines,
            [drift[0].clamp(-2., 2.), vertical, drift[2].clamp(-2., 2.)],
        )
    }

    pub fn station(
        self,
        body: &RigidContraption,
        engines: usize,
        anchor: Vec3,
        rate: f64,
    ) -> Option<Burn> {
        let drift = v_sub(anchor, body.position);
        self.toward(
            body,
            engines,
            [
                (drift[0] * 1.5).clamp(-2., 2.),
                rate.clamp(-8., 14.),
                (drift[2] * 1.5).clamp(-2., 2.),
            ],
        )
    }

    fn toward(self, body: &RigidContraption, engines: usize, target: Vec3) -> Option<Burn> {
        if engines == 0 || !target.iter().chain(&body.velocity).all(|v| v.is_finite()) {
            return None;
        }
        let [x, y, z] = v_sub(target, body.velocity);
        let up = (self.gravity + 4.0 * y).clamp(0., 24.);
        // A gimballed nozzle can deflect ~32 degrees, never fire downwards.
        let lateral = (up * 0.62 / x.hypot(z).max(0.001)).min(3.);
        let desired = v_scale([x * lateral, up, z * lateral], body.mass.total_mass);
        let thrust = v_len(desired);
        if !thrust.is_finite() || thrust < 0.001 {
            return None;
        }
        Some(Burn(v_scale(
            desired,
            (ENGINE_NEWTONS * engines as f64 / thrust).min(1.),
        )))
    }
}

/// The hull's attitude at an orbital bank. Positive angles lift the right side.
pub fn banked(bank: f64) -> Quat {
    let (s, c) = (bank * 0.5).sin_cos();
    [c, 0., 0., s]
}

/// Station keeping works in the level frame. Turn a pilot's stick into it, so
/// "up" stays above the pilot's head at any bank.
pub fn level(input: PilotInput, bank: f64) -> PilotInput {
    let (s, c) = (bank as f32).sin_cos();
    PilotInput {
        yaw: input.yaw * c + input.vertical * s,
        vertical: input.vertical * c - input.yaw * s,
        ..input
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockCell, Facing, Pos, VesselDrive, step_vessels_with_drives};

    #[test]
    fn a_banked_stick_pushes_along_the_hulls_own_axes() {
        for bank in [0., 0.7, -1.2, std::f64::consts::FRAC_PI_2] {
            let side = quat_rotate(banked(bank), [-1., 0., 0.]);
            let up = quat_rotate(banked(bank), [0., 1., 0.]);
            for (stick, axis) in [
                (
                    PilotInput {
                        yaw: 1.,
                        ..Default::default()
                    },
                    side,
                ),
                (
                    PilotInput {
                        vertical: 1.,
                        ..Default::default()
                    },
                    up,
                ),
            ] {
                let flat = level(stick, bank);
                // The station frame points yaw at -X and vertical at +Y.
                assert!((-f64::from(flat.yaw) - axis[0]).abs() < 1e-6, "{bank}");
                assert!((f64::from(flat.vertical) - axis[1]).abs() < 1e-6, "{bank}");
            }
        }
    }

    fn rocket() -> RigidContraption {
        let cells = [
            "create_quantum:rocket_cockpit",
            "create_quantum:rocket_tank",
            "create_quantum:cargo_module",
            "create_quantum:rocket_engine",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, id)| BlockCell::new([0, -(i as i32), 0], id, Facing::North))
        .collect();
        RigidContraption::from_blocks(1, [0., 68., 0.], cells)
    }

    fn step(
        body: &mut RigidContraption,
        rocket: Option<Burn>,
        ceiling: i32,
    ) -> crate::StepTelemetry {
        let floor = |p: Pos| -> &[[f64; 6]] {
            if p[1] <= 64 || p[1] == ceiling {
                &[[0., 0., 0., 1., 1., 1.]]
            } else {
                &[]
            }
        };
        step_vessels_with_drives(
            &mut [body],
            &[VesselDrive {
                rocket,
                ..Default::default()
            }],
            0.05,
            &floor,
        )[0]
    }

    #[test]
    fn coasting_keeps_local_gravity_and_opposes_both_directions_only_in_air() {
        let coast = |surface: Environment, vy: f64| {
            let mut body = rocket();
            body.position[1] = 120.;
            body.velocity[1] = vy;
            for _ in 0..10 {
                step_vessels_with_drives(
                    &mut [&mut body],
                    &[VesselDrive {
                        environment: surface,
                        ..Default::default()
                    }],
                    0.05,
                    &|_| &[],
                );
            }
            body.velocity[1]
        };
        let moon = coast(Environment::vacuum(1. / 6.), 0.);
        let belt = coast(Environment::vacuum(1. / 10.), 0.);
        let earth = coast(Environment::vacuum(1.), 0.);
        assert!(earth < -4. && (earth - 6. * moon).abs() < 0.05);
        assert!((earth - 10. * belt).abs() < 0.05);
        for speed in [-10., 10.] {
            let thin = coast(Environment::atmosphere(2.), speed);
            let wide = coast(Environment::atmosphere(18.), speed);
            assert!((thin - wide) * speed > 1.);
        }
    }

    #[test]
    fn autopilot_lifts_the_payload_and_touches_down_in_the_original_grid() {
        let mut body = rocket();
        let anchor = body.position;
        for t in 0..80 {
            let burn = Environment::default().guided(&body, 1, anchor, true, 44.);
            let telemetry = step(&mut body, burn, 160);
            if t < 8 {
                assert!(telemetry.lift_ratio > 1.);
            }
        }
        assert!(body.position[1] > 92., "{:?}", body.position);
        for _ in 0..260 {
            let burn = Environment::default().guided(&body, 1, anchor, false, 44.);
            if step(&mut body, burn, 160).grounded {
                break;
            }
        }
        assert!(
            body.grounded && v_len(v_sub(body.position, anchor)) < 0.08,
            "{:?}",
            body.position
        );
        assert_eq!(body.landing_anchor(0), [0, 68, 0]);
    }

    #[test]
    fn manual_control_costs_energy_and_stops_at_world_colliders() {
        let mut body = rocket();
        let mut fuel = 4000;
        let mut highest: f64 = 0.;
        for _ in 0..60 {
            let burn = Environment::default()
                .manual(
                    &body,
                    1,
                    PilotInput {
                        vertical: 1.,
                        throttle: 1.,
                        ..Default::default()
                    },
                )
                .unwrap();
            fuel -= burn.cost();
            step(&mut body, Some(burn), 78);
            // The local origin can pass Y=77 as the hull tips on contact.
            // Check the eight actual corners of the four-block stack.
            for x in [0., 1.] {
                for y in [-3., 1.] {
                    for z in [0., 1.] {
                        let top = body.local_to_world([x, y, z])[1];
                        highest = highest.max(top);
                        assert!(top <= 78.05, "hull entered ceiling at {top}");
                    }
                }
            }
        }
        assert!(highest > 77.95 && body.position[2] < -4.);
        assert!((0..4000).contains(&fuel));
        assert!(
            Environment::default()
                .manual(&body, 0, PilotInput::default())
                .is_none()
        );
        for _ in 0..50 {
            step(&mut body, None, 78);
        }
        assert!(body.local_to_world(body.mass.center_of_mass)[1] < 68.);
    }

    #[test]
    fn vectoring_obeys_engine_count_and_does_not_accept_nan() {
        let mut body = rocket();
        body.mass.total_mass = 4000.;
        let input = PilotInput {
            vertical: 1.,
            ..Default::default()
        };
        for engines in [1, 2] {
            let burn = Environment::default()
                .manual(&body, engines, input)
                .unwrap();
            assert!((burn.force()[1] - 24000. * engines as f64).abs() < 1e-6);
        }
        assert!(
            Environment::default()
                .manual(
                    &body,
                    1,
                    PilotInput {
                        throttle: f32::NAN,
                        ..input
                    }
                )
                .is_none()
        );
    }
}
