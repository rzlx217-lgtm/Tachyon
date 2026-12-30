//! Thrust-vector control for the vertical engine. The controller requests a
//! force at the mass centre. Rapier still owns integration, drag and contacts.
use crate::math::{v_len, v_scale, v_sub};
use crate::{GRAVITY, PilotInput, RigidContraption, Vec3, quat_rotate};

pub mod orbit;

const ENGINE_NEWTONS: f64 = 24_000.0;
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

    pub fn manual(body: &RigidContraption, engines: usize, input: PilotInput) -> Option<Self> {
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
        Self::toward(body, engines, target)
    }

    /// Wait for a dimension handoff without descending into the launch site.
    pub fn hold(body: &RigidContraption, engines: usize, target: Vec3) -> Option<Self> {
        let drift = v_sub(target, body.position);
        Self::toward(body, engines, drift.map(|d| d.clamp(-2., 2.)))
    }

    /// Hold the pad centreline. Slow the final few metres for touchdown.
    pub fn guided(
        body: &RigidContraption,
        engines: usize,
        anchor: Vec3,
        climb: bool,
    ) -> Option<Self> {
        let drift = v_sub(anchor, body.position);
        let vertical = if climb {
            10.
        } else {
            (drift[1] * 1.8).clamp(-5., -0.65)
        };
        Self::toward(
            body,
            engines,
            [drift[0].clamp(-2., 2.), vertical, drift[2].clamp(-2., 2.)],
        )
    }

    /// Unassisted vertical thrust. Chamber setting is a fraction of actual
    /// available thrust, not a velocity target. Drag depends on projected area.
    /// A small lateral gimbal holds the chosen touchdown line.
    pub fn metered(
        body: &RigidContraption,
        engines: usize,
        throttle: f64,
        area: usize,
        anchor: Vec3,
    ) -> Option<Self> {
        if engines == 0 || !throttle.is_finite() || throttle <= 0. {
            return None;
        }
        let power = ENGINE_NEWTONS * engines as f64 * throttle.clamp(0., 1.);
        let [vx, vy, vz] = body.velocity;
        let [x, _, z] = v_sub(anchor, body.position);
        let needed = [
            (x * 2. - vx * 3.) * body.mass.total_mass,
            (z * 2. - vz * 3.) * body.mass.total_mass,
        ];
        let max = (power * 0.16 / needed[0].hypot(needed[1]).max(0.001)).min(1.);
        let [fx, fz] = needed.map(|v| v * max);
        let drag = 0.5 * 1.225 * 0.45 * area as f64 * vy * vy.abs();
        let up = (power * power - fx * fx - fz * fz).max(0.).sqrt();
        Some(Self([fx, (up - drag).max(0.), fz]))
    }

    pub fn station(
        body: &RigidContraption,
        engines: usize,
        anchor: Vec3,
        rate: f64,
    ) -> Option<Self> {
        let drift = v_sub(anchor, body.position);
        Self::toward(
            body,
            engines,
            [
                (drift[0] * 1.5).clamp(-2., 2.),
                rate.clamp(-8., 14.),
                (drift[2] * 1.5).clamp(-2., 2.),
            ],
        )
    }

    fn toward(body: &RigidContraption, engines: usize, target: Vec3) -> Option<Self> {
        if engines == 0 || !target.iter().chain(&body.velocity).all(|v| v.is_finite()) {
            return None;
        }
        let [x, y, z] = v_sub(target, body.velocity);
        let up = (GRAVITY + 4.0 * y).clamp(0., 24.);
        // A gimballed nozzle can deflect ~32 degrees, never fire downwards.
        let lateral = (up * 0.62 / x.hypot(z).max(0.001)).min(3.);
        let desired = v_scale([x * lateral, up, z * lateral], body.mass.total_mass);
        let thrust = v_len(desired);
        if !thrust.is_finite() || thrust < 0.001 {
            return None;
        }
        Some(Self(v_scale(
            desired,
            (ENGINE_NEWTONS * engines as f64 / thrust).min(1.),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockCell, Facing, Pos, VesselDrive, step_vessels_with_drives};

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
    fn autopilot_lifts_the_payload_and_touches_down_in_the_original_grid() {
        let mut body = rocket();
        let anchor = body.position;
        for t in 0..80 {
            let burn = Burn::guided(&body, 1, anchor, true);
            let telemetry = step(&mut body, burn, 160);
            if t < 8 {
                assert!(telemetry.lift_ratio > 1.);
            }
        }
        assert!(body.position[1] > 92., "{:?}", body.position);
        for _ in 0..260 {
            let burn = Burn::guided(&body, 1, anchor, false);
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
            let burn = Burn::manual(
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
        assert!(Burn::manual(&body, 0, PilotInput::default()).is_none());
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
            let burn = Burn::manual(&body, engines, input).unwrap();
            assert!((burn.force()[1] - 24000. * engines as f64).abs() < 1e-6);
        }
        assert!(
            Burn::manual(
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
