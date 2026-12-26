//! The client locks the first visible handle for one Use press. Keeping the
//! target through the drag also prevents auto-repeat when the blocks move.
use crate::{guide, net::ClientMsg, solid};
use aeronautics_physics::{Pos, Vec3};

pub const ID: &str = "simulated:physics_assembler";
pub const LEVER: &str = "simulated:block/physics_assembler/lever";
pub const BASE: &str = "simulated:block/physics_assembler/tachyon_base";

/// A deliberate hold can start before the ordinary mining timer. Reserve the first
/// 18 dp for finger drift. Fast swipes outside this radius still turn the camera.
pub const TOUCH_HOLD: std::time::Duration = std::time::Duration::from_millis(140);
pub const TOUCH_TRAVEL_DP: f32 = 32.;
/// The model's hinge is one voxel below the centre of the base.
pub const LEVER_PIVOT_Y: f32 = 7. / 16.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchIntent {
    Wait,
    Pull,
    Look,
}

pub fn touch_intent(age: std::time::Duration, distance_dp: f32) -> TouchIntent {
    if age >= TOUCH_HOLD || (age.as_millis() >= 80 && distance_dp >= 12.) {
        TouchIntent::Pull
    } else if distance_dp > 18. {
        TouchIntent::Look
    } else {
        TouchIntent::Wait
    }
}

/// Preserve the native size and ten-pixel offset unless the GUI is so
/// short that the track would run under the hotbar or off the top edge.
pub fn track_layout(w: i32, h: i32) -> Option<[f32; 3]> {
    let clear_h = (h - 24) as f32;
    let clear_w = (w - w / 2 - 8) as f32;
    let scale = (clear_h / 72.).min(clear_w / 18.).min(1.);
    if scale <= 0. {
        return None;
    }
    let x = (w / 2 + 8) as f32 + 2. * scale;
    let y = ((h / 2) as f32 - 36. * scale)
        .min(clear_h - 72. * scale)
        .max(0.);
    Some([x, y, scale])
}

/// Top, six repeats, bottom and handle on Simulated's 32 x 32 assembler sheet.
/// Each tuple is (UV, destination), relative to the upper-left of the track.
pub fn track_parts(value: f32) -> [([f32; 4], [f32; 2]); 9] {
    std::array::from_fn(|i| match i {
        0 => ([0., 0., 14., 6.], [0., 0.]),
        7 => ([0., 18., 14., 6.], [0., 66.]),
        8 => ([14., 0., 18., 14.], [-2., 54. - 51. * value.clamp(0., 1.)]),
        _ => ([0., 7., 14., 10.], [0., 6. + (i - 1) as f32 * 10.]),
    })
}

/// Preserve the tools that handle Use before the lever on the server.
pub fn can_pull(held: &str, sneaking: bool) -> bool {
    held.is_empty()
        || (!sneaking
            && !matches!(
                held,
                "simulated:creative_physics_staff"
                    | "simulated:honey_glue"
                    | crate::interact::DIAGRAM_ITEM
                    | crate::plunger::ITEM
                    | crate::spring::BLOCK
            ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub vessel_id: u64,
    pub pos: Pos,
}

pub(crate) fn mount_anchor(pos: Pos, state: &str) -> Option<Vec3> {
    let bounds = crate::shapes::block_boxes(ID, state, false)?;
    let pad = bounds.first()?;
    Some([0, 1, 2].map(|i| f64::from(pos[i]) + f64::from(pad[i] + pad[i + 3]) * 0.5))
}

pub fn target(
    dim: &str,
    partial: f64,
    eye: Vec3,
    look: Vec3,
    reach: f64,
    terrain: Option<(Pos, bool)>,
) -> Option<Target> {
    if solid::has_vessels_in(dim)
        && let Some(hit) = guide::aboard(&solid::render_vessels(dim, partial), eye, look, reach)
    {
        return (hit.block_id == ID).then_some(Target {
            vessel_id: hit.vessel_id,
            pos: hit.local,
        });
    }
    terrain
        .filter(|(_, assembler)| *assembler)
        .map(|(pos, _)| Target { vessel_id: 0, pos })
}

#[derive(Debug)]
pub struct Pull {
    pub target: Target,
    progress: f64,
    direction: Option<[f64; 2]>,
    pending: [f64; 2],
}
impl Pull {
    pub fn new(target: Target) -> Self {
        Self {
            target,
            progress: 0.,
            direction: None,
            pending: [0.; 2],
        }
    }
    /// Lock the stroke to the first deliberate movement. Wall, floor and
    /// ceiling mounts may be approached from either side of the pivot.
    pub fn motion(&mut self, dx: f32, dy: f32, travel: f32) -> Option<ClientMsg> {
        if !dx.is_finite() || !dy.is_finite() || !travel.is_finite() || travel <= 0. {
            return None;
        }
        // Accumulate in double precision so high-rate input reaches the same
        // endpoint as one coalesced event, even on high-density touchscreens.
        let (dx, dy, travel) = (f64::from(dx), f64::from(dy), f64::from(travel));
        let delta = if let Some([x, y]) = self.direction {
            (dx * x + dy * y) / travel
        } else {
            // A tiny wobble on press must not lock out the intended direction.
            // Count the full movement once the first 8% of travel is clear.
            let [x, y] = [self.pending[0] + dx / travel, self.pending[1] + dy / travel];
            let length = x.hypot(y);
            if !length.is_finite() {
                return None;
            }
            if length < 0.08 {
                self.pending = [x, y];
                return None;
            }
            self.pending = [0.; 2];
            self.direction = Some([x / length, y / length]);
            length
        };
        let message = self.advance(delta);
        if self.progress == 0. {
            self.direction = None;
        }
        message
    }
    pub fn progress(&self) -> f32 {
        self.progress as f32
    }
    /// The handle moves up on assembly, down on disassembly.
    pub fn fraction(&self) -> f32 {
        if self.target.vessel_id == 0 {
            self.progress()
        } else {
            1. - self.progress()
        }
    }

    /// PhysicsAssemblerGUIHandler quantizes the stroke into four detents. Coalesced
    /// touch events play a single tick or shift at the new position.
    pub fn detent(&self, previous: f32) -> Option<(&'static str, f32)> {
        let value = self.fraction();
        let step = (value * 4.).round() as u8;
        if (previous * 4.).round() as u8 == step {
            return None;
        }
        let event = if step == 0 || step == 4 {
            "simulated:block.physics_assembler.shift"
        } else {
            "simulated:block.physics_assembler.tick"
        };
        Some((event, 0.8 + value * 0.3))
    }

    /// Signed fraction of one stroke. Backtracking undoes a partial stroke.
    pub fn drag(&mut self, delta: f32) -> Option<ClientMsg> {
        self.advance(f64::from(delta))
    }
    fn advance(&mut self, delta: f64) -> Option<ClientMsg> {
        if !delta.is_finite() || self.progress >= 1. {
            return None;
        }
        self.progress = (self.progress + delta).clamp(0., 1.);
        // Snap at the precision of the input samples, in both directions.
        if self.progress <= f64::from(f32::EPSILON) {
            self.progress = 0.;
        }
        if self.progress < 1. - f64::from(f32::EPSILON) {
            return None;
        }
        self.progress = 1.;
        Some(ClientMsg::PullAssembler {
            vessel_id: self.target.vessel_id,
            pos: self.target.pos,
        })
    }
}

/// The active pose is the other end of the same arc.
pub fn angle(pull: Option<&Pull>, target: Target) -> f32 {
    let p = pull
        .filter(|p| p.target == target)
        .map_or(0., Pull::progress);
    (if target.vessel_id == 0 { p } else { 1. - p }) * 45_f32.to_radians()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pull_anchor_lies_inside_the_visible_mount_and_collision_on_all_twelve_poses() {
        for face in ["floor", "wall", "ceiling"] {
            for facing in ["north", "south", "east", "west"] {
                let state = format!("{ID}[face={face},facing={facing}]");
                let pos = [3, -2, 10];
                let point = mount_anchor(pos, &state).unwrap();
                for collision in [true, false] {
                    assert!(
                        crate::shapes::block_boxes(ID, &state, collision)
                            .unwrap()
                            .iter()
                            .any(|b| {
                                (0..3).all(|i| {
                                    let v = (point[i] - f64::from(pos[i])) as f32;
                                    b[i] < v && v < b[i + 3]
                                })
                            })
                    );
                }
            }
        }
    }

    #[test]
    fn touch_reserves_drift_and_distinguishes_fast_swipes_from_pulls() {
        use std::time::Duration;
        let at = |ms, dp| touch_intent(Duration::from_millis(ms), dp);
        assert_eq!(at(50, 16.), TouchIntent::Wait);
        assert_eq!(at(50, 19.), TouchIntent::Look);
        assert_eq!(at(80, 12.), TouchIntent::Pull);
        assert_eq!(at(139, 1.), TouchIntent::Wait);
        assert_eq!(at(140, 0.), TouchIntent::Pull);
        for density in [1., 1.5, 2., 3., 4.] {
            let mut p = Pull::new(Target {
                vessel_id: 0,
                pos: [0; 3],
            });
            let travel = TOUCH_TRAVEL_DP * density;
            assert_eq!(p.motion(0., travel * 0.5, travel), None);
            assert!(p.motion(0., travel * 0.5, travel).is_some());
        }
    }

    #[test]
    fn assembler_sheet_and_detents_reverse_without_replaying_a_stationary_step() {
        for vessel_id in [0, 7] {
            let mut p = Pull::new(Target {
                vessel_id,
                pos: [0; 3],
            });
            let start = p.fraction();
            assert_eq!(start, if vessel_id == 0 { 0. } else { 1. });
            assert_eq!(p.detent(start), None);
            assert!(p.drag(0.5).is_none());
            assert_eq!(
                p.detent(start).unwrap().0,
                "simulated:block.physics_assembler.tick"
            );
            assert!(p.drag(0.5).is_some());
            assert_eq!(
                p.detent(0.5).unwrap().0,
                "simulated:block.physics_assembler.shift"
            );
            assert_eq!(p.fraction(), 1. - start);
            let parts = track_parts(p.fraction());
            assert_eq!(parts[8].1, [-2., if vessel_id == 0 { 3. } else { 54. }]);
            for ([u, v, w, h], [_, y]) in parts {
                assert!(u + w <= 32. && v + h <= 32. && y >= 0. && y + h <= 72.);
            }
            for pair in parts[..8].windows(2) {
                assert_eq!(pair[0].1[1] + pair[0].0[3], pair[1].1[1]);
            }
        }
    }

    #[test]
    fn track_and_knob_fit_above_the_hotbar_at_high_gui_scales() {
        assert_eq!(track_layout(320, 180), Some([170., 54., 1.]));
        assert!(track_layout(48, 24).is_none());
        for (w, h) in [(128, 80), (95, 95), (48, 72), (321, 121)] {
            let [x, y, k] = track_layout(w, h).unwrap();
            for value in [0., 0.5, 1.] {
                for ([_, _, width, height], [dx, dy]) in track_parts(value) {
                    assert!(
                        x + dx * k >= (w / 2 + 8) as f32 - 0.0001
                            && x + (dx + width) * k <= w as f32 + 0.0001
                    );
                    assert!(y + dy * k >= 0. && y + (dy + height) * k <= (h - 24) as f32 + 0.0001);
                }
            }
        }
    }

    #[test]
    fn tools_and_sneak_placement_keep_their_use_action() {
        for tool in [
            "simulated:honey_glue",
            "simulated:creative_physics_staff",
            crate::interact::DIAGRAM_ITEM,
            crate::plunger::ITEM,
            crate::spring::BLOCK,
        ] {
            assert!(!can_pull(tool, false));
        }
        assert!(!can_pull("create:wrench", true));
        assert!(!can_pull("minecraft:stone", true));
        assert!(can_pull("minecraft:stone", false));
        assert!(can_pull("", true));
        assert!(can_pull("", false));
    }

    #[test]
    fn coalesced_and_single_pixel_strokes_complete_at_the_same_distance() {
        let target = Target {
            vessel_id: 0,
            pos: [0; 3],
        };
        for travel in [56, 84, 112, 168, 224] {
            let mut pull = Pull::new(target);
            for _ in 1..travel {
                assert_eq!(pull.motion(0., 1., travel as f32), None);
            }
            let mut single = Pull::new(target);
            let expected = single.motion(0., travel as f32, travel as f32).unwrap();
            assert_eq!(pull.motion(0., 1., travel as f32), Some(expected));
            assert_eq!(pull.motion(0., 1., travel as f32), None);
        }
    }

    #[test]
    fn a_small_sideways_wobble_does_not_lock_the_stroke() {
        let target = Target {
            vessel_id: 0,
            pos: [0; 3],
        };
        let mut p = Pull::new(target);
        assert_eq!(p.motion(1., 0., 84.), None);
        assert_eq!(p.motion(0., -2., 84.), None);
        assert_eq!(angle(Some(&p), target), angle(None, target));
        assert!(p.motion(0., -82., 84.).is_some());
        assert_eq!(p.motion(0., -100., 84.), None);
        let mut p = Pull::new(target);
        for _ in 0..31 {
            assert_eq!(p.motion(1., 0., 32.), None);
        }
        assert!(p.motion(1., 0., 32.).is_some());
    }
    #[test]
    fn drag_is_relative_to_the_first_motion_and_requires_a_full_stroke() {
        let target = Target {
            vessel_id: 0,
            pos: [0; 3],
        };
        for (dx, dy) in [(1., 0.), (0., -1.), (-1., 0.), (0., 1.)] {
            let mut p = Pull::new(target);
            assert!(p.motion(f32::NAN, 0., 80.).is_none());
            assert!(p.motion(40. * dx, 40. * dy, 80.).is_none());
            assert!(p.motion(-80. * dy, 80. * dx, 80.).is_none());
            assert!(p.motion(-20. * dx, -20. * dy, 80.).is_none());
            assert!(p.motion(60. * dx, 60. * dy, 80.).is_some());
            assert!(p.motion(80. * dx, 80. * dy, 80.).is_none());
        }
    }
    #[test]
    fn lever_reverses_on_a_vessel_and_only_completes_one_full_stroke() {
        for vessel_id in [0, 43] {
            let target = Target {
                vessel_id,
                pos: [-10, 70, 12],
            };
            let mut pull = Pull::new(target);
            let start = angle(None, target);
            assert_eq!(pull.drag(0.), None);
            assert_eq!(pull.drag(-1.), None);
            assert_eq!(pull.drag(0.5), None);
            assert_eq!(angle(Some(&pull), target), 22.5_f32.to_radians());
            assert_eq!(pull.drag(-0.25), None);
            assert_eq!(pull.drag(0.5), None);
            let msg = pull.drag(0.25).unwrap();
            assert_eq!(ClientMsg::decode(&msg.encode()), Some(msg.clone()));
            assert_eq!(ClientMsg::decode(&msg.encode()[..21]), None);
            assert_eq!(pull.drag(-0.5), None);
            assert_eq!(pull.drag(1.), None);
            assert_eq!(
                (angle(Some(&pull), target) - start).abs(),
                45_f32.to_radians()
            );
            assert_eq!(angle(None, target), start);
        }
    }
}
