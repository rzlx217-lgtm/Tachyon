//! Raycast and direct right-click interaction with blocks on active 6-DOF vessels.

use aeronautics_physics::math::{Pos, Vec3, v_add, v_scale, v_sub};
use aeronautics_physics::{RigidContraption, is_seat};
use create_kinetics::rules::nixie_tube::look_vector;
use mod_api::{Host, PlayerRef};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct VesselHit {
    pub vessel_id: u64,
    pub block_index: usize,
    pub local: Pos,
    pub local_point: Vec3,
    pub hit_face: Option<create_kinetics::Dir>,
    pub block_id: String,
    pub distance: f64,
}

/// The inductor has a single unsided slot, even when the ray enters the side of the coil.
pub(crate) fn inductor_panel(pos: Pos, point: Vec3) -> bool {
    use create_kinetics::rules::value_box::{Props, Slot};
    let props = Props::new(crate::server::inductor::BLOCK, &|_| None);
    Slot::Inductor.test_hit(
        &props,
        create_kinetics::Dir::Up,
        v_sub(point, pos.map(f64::from)),
    )
}

pub(crate) const VALUE_STEERING_LIMIT: u8 = 1;
pub(crate) const VALUE_WHEEL_STIFFNESS: u8 = 2;
pub(crate) const VALUE_THROTTLE_TRIM: u8 = 3;
pub(crate) const VALUE_ALTITUDE_MIN: u8 = 4;
pub(crate) const VALUE_ALTITUDE_MAX: u8 = 5;
pub(crate) const VALUE_VELOCITY_MAX: u8 = 6;
pub(crate) const VALUE_RPM: u8 = 7;
pub(crate) const VALUE_SIGNAL: u8 = 8;
pub(crate) const VALUE_TORSION: u8 = 9;
pub(crate) const VALUE_GIMBAL_BASE: u8 = 10;
pub(crate) const VALUE_STEAM: u8 = VALUE_GIMBAL_BASE + 6;
pub(crate) const VALUE_HOT_AIR: u8 = VALUE_STEAM + 1;
pub(crate) const STEAM_STEP: i32 = 50;
pub(crate) const HOT_AIR_STEP: i32 = 5;

pub(crate) fn gas_kind(block: &str) -> Option<u8> {
    match block {
        crate::server::steam_vent::BLOCK => Some(VALUE_STEAM),
        crate::server::burner::BLOCK => Some(VALUE_HOT_AIR),
        _ => None,
    }
}

pub(crate) fn ground_step(kind: u8) -> i32 {
    match kind {
        VALUE_STEAM => STEAM_STEP,
        VALUE_HOT_AIR => HOT_AIR_STEP,
        _ => 1,
    }
}

pub(crate) fn ground_range(kind: u8) -> Option<std::ops::RangeInclusive<i32>> {
    match kind {
        VALUE_WHEEL_STIFFNESS => Some(aeronautics_physics::wheels::STRENGTH),
        VALUE_STEAM => Some(STEAM_STEP..=aeronautics_physics::buoyancy::STEAM_VENT_CAPACITY),
        VALUE_HOT_AIR => Some(HOT_AIR_STEP..=aeronautics_physics::buoyancy::BURNER_CAPACITY),
        _ => gimbal_face(kind).map(|_| -90..=90),
    }
}

/// SteamVentValueBoxTransform places its four side panels at (8, 5, 13.75)
/// sixteenths before rotation. The imported hull sometimes has a full-cube
/// collision box, so project hits through the outer wall onto that panel.
pub(crate) fn gas_panel(kind: u8, pos: Pos, point: Vec3) -> bool {
    let normal_offset = match kind {
        VALUE_STEAM => 5.75 / 16.,
        VALUE_HOT_AIR => 7.75 / 16.,
        _ => return false,
    };
    let [x, y, z] = v_sub(point, pos.map(|p| f64::from(p) + 0.5));
    let radius = f64::from(0.45_f32) / 3.;
    let side = |normal: f64, lateral: f64| {
        (normal_offset - radius..=0.500001).contains(&normal.abs())
            && lateral.hypot(y + 3. / 16.) < radius
    };
    side(x, z) || side(z, x) || ((y + 0.5).abs() < 1e-5 && x.hypot(z) < radius)
}

pub(crate) fn gas_tool(held: &str) -> bool {
    matches!(held, "" | "create:wrench")
}

pub(crate) fn gimbal_kind(face: create_kinetics::Dir) -> u8 {
    VALUE_GIMBAL_BASE + face as u8
}

pub(crate) fn gimbal_face(kind: u8) -> Option<create_kinetics::Dir> {
    (kind >= VALUE_GIMBAL_BASE)
        .then(|| {
            create_kinetics::Dir::ALL
                .get((kind - VALUE_GIMBAL_BASE) as usize)
                .copied()
        })
        .flatten()
}
pub(crate) const DIAGRAM_ITEM: &str = "simulated:contraption_diagram";

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum VesselInteraction {
    Crank {
        vessel_id: u64,
        block_index: usize,
    },
    OpenDiagram {
        vessel_id: u64,
        block_index: usize,
    },
    OpenAltitudeSensor {
        vessel_id: u64,
        block_index: usize,
    },
    OpenLinkedTypewriter {
        vessel_id: u64,
        block_index: usize,
    },
    OpenNameplate {
        vessel_id: u64,
        block_index: usize,
    },
    Lever,
    Steer,
    TogglePilot {
        vessel_id: u64,
        seat: Pos,
    },
    CycleBurner {
        vessel_id: u64,
    },
    GrabToggle {
        vessel_id: u64,
        hit_point_local: Vec3,
        distance: f64,
    },
    HandleGrabToggle {
        vessel_id: u64,
        block_index: usize,
        hit_point_local: Vec3,
        distance: f64,
    },
    ToggleBlock {
        vessel_id: u64,
        block_index: usize,
    },
    OpenContainer {
        vessel_id: u64,
        block_index: usize,
    },
    ConfigureOptics {
        vessel_id: u64,
        block_index: usize,
    },
    OpenValueBox {
        vessel_id: u64,
        block_index: usize,
        kind: u8,
    },
    Disassemble {
        vessel_id: u64,
    },
}

pub(crate) fn reversible_propeller(id: &str) -> bool {
    matches!(
        id,
        "aeronautics:wooden_propeller"
            | "aeronautics:andesite_propeller"
            | "aeronautics:smart_propeller"
    )
}

pub(crate) fn is_toggleable_onboard_block(block_id: &str) -> bool {
    if matches!(block_id, "minecraft:iron_door" | "minecraft:iron_trapdoor") {
        return false;
    }
    matches!(
        block_id,
        "minecraft:lever"
            | "minecraft:comparator"
            | "simulated:redstone_inductor"
            | "simulated:redstone_accumulator"
            | "simulated:throttle_lever"
            | "minecraft:redstone_lamp"
            | "minecraft:copper_bulb"
    ) || block_id.ends_with("_button")
        || block_id.ends_with("_door")
        || block_id.ends_with("_trapdoor")
        || block_id.ends_with("_fence_gate")
}

pub(crate) fn ray_aabb(
    origin: Vec3,
    dir: Vec3,
    max_t: f64,
    box_min: Vec3,
    box_max: Vec3,
) -> Option<f64> {
    let mut t_min = 0.0_f64;
    let mut t_max = max_t;
    for i in 0..3 {
        if dir[i].abs() < 1e-12 {
            if origin[i] < box_min[i] || origin[i] > box_max[i] {
                return None;
            }
        } else {
            let inv = 1.0 / dir[i];
            let t1 = (box_min[i] - origin[i]) * inv;
            let t2 = (box_max[i] - origin[i]) * inv;
            t_min = t_min.max(t1.min(t2));
            t_max = t_max.min(t1.max(t2));
            if t_min > t_max {
                return None;
            }
        }
    }
    (t_min >= 0.0 && t_min <= max_t).then_some(t_min)
}

/// Intersects a world-space ray `(eye, eye + dir * max_dist)` against every block box of `vessels`.
pub(crate) fn raycast_vessel_blocks(
    vessels: &[(u64, &RigidContraption)],
    eye: Vec3,
    dir: Vec3,
    max_dist: f64,
) -> Option<VesselHit> {
    if max_dist <= 0.0 || !max_dist.is_finite() {
        return None;
    }
    let far = v_add(eye, v_scale(dir, max_dist));
    let mut best: Option<VesselHit> = None;
    for &(vessel_id, body) in vessels {
        let local_eye = body.world_to_local(eye);
        let local_far = body.world_to_local(far);
        let blocks = body.blocks.iter().map(|b| {
            let shape = if b.id == aeronautics_physics::docking::CONNECTOR {
                b.dock
                    .and_then(|d| crate::net::dock_shape(b.facing, d.step))
                    .map(Cow::Owned)
            } else {
                b.machine
                    .as_ref()
                    .and_then(|m| m.outline.as_deref())
                    .or(b.shape.as_deref())
                    .map(Cow::Borrowed)
            };
            (b.local, b.id.as_str(), shape, None)
        });
        raycast_rotors(
            &mut best,
            vessel_id,
            local_eye,
            local_far,
            max_dist,
            &body_rotors(body),
            blocks,
        );
    }
    best
}

pub(crate) fn body_rotors(
    body: &RigidContraption,
) -> std::collections::HashMap<usize, crate::solid::RotorTransform> {
    let blocks = body
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (i, b.local, b.id.as_str(), b.facing));
    let mut result = std::collections::HashMap::new();
    for (i, members) in aeronautics_physics::aero::borehead::cutting_faces(blocks.clone()) {
        let bearing = &body.blocks[i];
        let Some((_, angle, _)) = body.cutter_drive(bearing.local) else {
            continue;
        };
        let transform =
            crate::solid::rotor_transform(bearing.local, bearing.facing.unit(), angle, None);
        result.extend(members.into_iter().map(|m| (m, transform)));
    }
    for (i, members) in aeronautics_physics::aero::sail_rotors(blocks) {
        let bearing = &body.blocks[i];
        let angle = body
            .rotor_angles
            .binary_search_by_key(&bearing.local, |(p, _)| *p)
            .map_or(body.propeller_angle, |j| body.rotor_angles[j].1);
        let transform = crate::solid::rotor_transform(
            bearing.local,
            bearing.facing.unit(),
            angle,
            body.gyro_axis(bearing.local),
        );
        result.extend(members.into_iter().map(|m| (m, transform)));
    }
    result
}

/// Same local-space hit test for current server bodies and interpolated client meshes.
pub(crate) fn raycast_rotors<'a>(
    best: &mut Option<VesselHit>,
    vessel_id: u64,
    eye: Vec3,
    far: Vec3,
    reach: f64,
    rotors: &std::collections::HashMap<usize, crate::solid::RotorTransform>,
    blocks: impl Iterator<Item = (Pos, &'a str, Option<Cow<'a, [[f32; 6]]>>, Option<&'a str>)>,
) {
    let dir = v_sub(far, eye);
    for (block_index, (local, id, shape, state)) in blocks.enumerate() {
        let inverse = rotors.get(&block_index).map(|&(p, n, a)| (p, n, -a));
        let eye = crate::solid::rotor_point(inverse, eye);
        let dir = crate::solid::rotor_look(rotors.get(&block_index).copied(), dir);
        let outline = state
            .or_else(|| is_seat(id).then_some(""))
            .and_then(|text| crate::shapes::vessel_outline(id, text));
        for b in outline
            .as_deref()
            .or(shape.as_deref())
            .unwrap_or(&[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]])
        {
            let min = [0, 1, 2].map(|i| f64::from(local[i]) + f64::from(b[i]));
            let max = [0, 1, 2].map(|i| f64::from(local[i]) + f64::from(b[i + 3]));
            if let Some(frac) = ray_aabb(eye, dir, 1.0, min, max) {
                let distance = frac * reach;
                if best.as_ref().is_none_or(|b| distance < b.distance) {
                    let local_point = v_add(eye, v_scale(dir, frac));
                    let hit_face = create_kinetics::Dir::ALL.into_iter().find(|side| {
                        let k = side.axis().index();
                        let n = f64::from(side.normal()[k]);
                        let wall = if n > 0. { max[k] } else { min[k] };
                        n * dir[k] < 0. && (local_point[k] - wall).abs() < 1e-6
                    });
                    *best = Some(VesselHit {
                        vessel_id,
                        block_index,
                        local,
                        local_point,
                        hit_face,
                        block_id: id.to_owned(),
                        distance,
                    });
                }
            }
        }
    }
}

impl VesselHit {
    /// Surface of the actual intersected box, including inset sail canvas.
    pub(crate) fn face(&self, fallback: create_kinetics::Dir) -> create_kinetics::Dir {
        self.hit_face
            .or_else(|| self.cube_face())
            .unwrap_or(fallback)
    }

    /// The piston selects its owning cargo slot, but is not a fixed face
    /// on which to glue a neighbour or anchor a spring.
    pub(crate) fn on_piston(&self) -> bool {
        self.block_id == aeronautics_physics::docking::CONNECTOR
            && (0..3)
                .any(|k| (self.local_point[k] - (f64::from(self.local[k]) + 0.5)).abs() > 0.500001)
    }

    pub(crate) fn cube_face(&self) -> Option<create_kinetics::Dir> {
        if self.on_piston() {
            return None;
        }
        let rel = v_sub(self.local_point, self.local.map(|v| f64::from(v) + 0.5));
        create_kinetics::Dir::ALL.into_iter().find(|dir| {
            let n = dir.normal().map(f64::from);
            (aeronautics_physics::math::v_dot(n, rel) - 0.5).abs() < 1e-6
        })
    }
}

pub(crate) fn classify_hit(
    hit: &VesselHit,
    held_id: &str,
    sneaking: bool,
) -> Option<VesselInteraction> {
    // Inspection takes precedence even on an assembler, helm or container.
    if held_id == DIAGRAM_ITEM {
        return Some(VesselInteraction::OpenDiagram {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
        });
    }
    if sneaking && (held_id == "simulated:creative_physics_staff" || held_id == "create:wrench") {
        return Some(VesselInteraction::Disassemble {
            vessel_id: hit.vessel_id,
        });
    }
    if hit.block_id == crate::assembler::ID && held_id != "simulated:creative_physics_staff" {
        return Some(VesselInteraction::Lever);
    }
    if held_id == "simulated:creative_physics_staff" {
        return Some(VesselInteraction::GrabToggle {
            vessel_id: hit.vessel_id,
            hit_point_local: hit.local_point,
            distance: hit.distance,
        });
    }
    if aeronautics_physics::handle::is_handle(&hit.block_id) {
        return Some(VesselInteraction::HandleGrabToggle {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
            hit_point_local: hit.local_point,
            distance: hit.distance,
        });
    }
    if !sneaking
        && gas_tool(held_id)
        && let Some(kind) = gas_kind(&hit.block_id)
        && gas_panel(kind, hit.local, hit.local_point)
    {
        return Some(VesselInteraction::OpenValueBox {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
            kind,
        });
    }
    match hit.block_id.as_str() {
        create_kinetics::rules::value_box_blocks::TORSION if !sneaking => {
            return Some(VesselInteraction::OpenValueBox {
                vessel_id: hit.vessel_id,
                block_index: hit.block_index,
                kind: VALUE_TORSION,
            });
        }
        "create:hand_crank"
        | "create_connected:crank_wheel"
        | "create_connected:large_crank_wheel" => {
            return Some(VesselInteraction::Crank {
                vessel_id: hit.vessel_id,
                block_index: hit.block_index,
            });
        }
        "create:creative_motor" | "create:rotation_speed_controller" | "create:analog_lever" => {
            return Some(VesselInteraction::OpenValueBox {
                vessel_id: hit.vessel_id,
                block_index: hit.block_index,
                kind: if hit.block_id == "create:analog_lever" {
                    VALUE_SIGNAL
                } else {
                    VALUE_RPM
                },
            });
        }
        _ => {}
    }
    if hit.block_id == "aeronautics:adjustable_burner" {
        return Some(VesselInteraction::CycleBurner {
            vessel_id: hit.vessel_id,
        });
    }
    let configuring = sneaking || held_id == "create:wrench";
    if hit.block_id == "simulated:steering_wheel" {
        if configuring {
            return Some(VesselInteraction::OpenValueBox {
                vessel_id: hit.vessel_id,
                block_index: hit.block_index,
                kind: VALUE_STEERING_LIMIT,
            });
        }
        // Holding Use steers from the existing seat. Consume the click so it
        // cannot board the wheel or activate a world block behind it.
        return Some(VesselInteraction::Steer);
    }
    if hit.block_id == "offroad:wheel_mount" {
        return Some(VesselInteraction::OpenValueBox {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
            kind: VALUE_WHEEL_STIFFNESS,
        });
    }
    if hit.block_id == "simulated:throttle_lever" && configuring {
        return Some(VesselInteraction::OpenValueBox {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
            kind: VALUE_THROTTLE_TRIM,
        });
    }
    if hit.block_id == "simulated:altitude_sensor" {
        return Some(VesselInteraction::OpenAltitudeSensor {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
        });
    }
    if hit.block_id == "simulated:linked_typewriter" {
        return Some(VesselInteraction::OpenLinkedTypewriter {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
        });
    }
    if crate::is_nameplate(&hit.block_id) {
        return Some(VesselInteraction::OpenNameplate {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
        });
    }
    if hit.block_id == "simulated:gimbal_sensor" && configuring {
        return Some(VesselInteraction::OpenValueBox {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
            kind: gimbal_kind(hit.face(create_kinetics::Dir::North)),
        });
    }
    if crate::server::optics::supports_item(&hit.block_id, held_id) {
        return Some(VesselInteraction::ConfigureOptics {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
        });
    }
    if hit.block_id == "simulated:velocity_sensor" {
        return Some(VesselInteraction::OpenValueBox {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
            kind: VALUE_VELOCITY_MAX,
        });
    }
    if is_seat(&hit.block_id)
        && !configuring
        && !held_id.ends_with("_dye")
        && !matches!(held_id, "simulated:honey_glue" | "create:super_glue")
    {
        return Some(VesselInteraction::TogglePilot {
            vessel_id: hit.vessel_id,
            seat: hit.local,
        });
    }
    if crate::transfer::is_container_block(&hit.block_id) {
        return Some(VesselInteraction::OpenContainer {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
        });
    }
    if is_toggleable_onboard_block(&hit.block_id)
        || (held_id == "create:wrench" && reversible_propeller(&hit.block_id))
    {
        return Some(VesselInteraction::ToggleBlock {
            vessel_id: hit.vessel_id,
            block_index: hit.block_index,
        });
    }
    None
}

/// Visual feet and the base for interaction rays. Keep the collision anchor
/// above the cushion, but seat the player at the same height as a ground rider.
pub(crate) fn rider_feet(pos: Pos, id: &str) -> Option<Vec3> {
    if !crate::pilot_station(id) {
        return None;
    }
    let mut feet = create_kinetics::rules::seat::marker_position(pos);
    if id.starts_with("create:") {
        feet[1] -= 0.6;
    } else {
        feet[1] = f64::from(pos[1]) + 0.56;
    }
    Some(feet)
}

pub(crate) fn client_eye_and_look(
    host: &dyn Host,
    player: PlayerRef,
    frame: &[crate::solid::RenderVessel],
) -> Option<(Vec3, Vec3)> {
    let (eye, look) = player_eye_and_look(host, player)?;
    let height = player.entity().eye_height(host).unwrap_or(1.62);
    Some((
        crate::solid::local_rider_eye(frame, height).unwrap_or(eye),
        look,
    ))
}

pub(crate) fn player_eye_and_look(host: &dyn Host, player: PlayerRef) -> Option<(Vec3, Vec3)> {
    let entity = player.entity();
    let pos = entity.position(host)?;
    let eye_h = entity.eye_height(host).unwrap_or(1.62);
    let [yaw, pitch] = entity.rotation(host).unwrap_or([0.0; 2]);
    let eye = [pos[0], pos[1] + eye_h, pos[2]];
    Some((eye, look_vector(yaw, pitch)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aeronautics_physics::{BlockCell, Facing, quat_from_euler};

    #[test]
    fn gimbal_value_box_kind_keeps_the_clicked_local_face() {
        for face in create_kinetics::Dir::ALL {
            let kind = gimbal_kind(face);
            assert_eq!(gimbal_face(kind), Some(face));
            assert_eq!(
                classify_hit(
                    &VesselHit {
                        vessel_id: 4,
                        block_index: 2,
                        local: [0, 0, 0],
                        local_point: face.normal().map(|n| f64::from(n) * 0.5 + 0.5),
                        hit_face: Some(face),
                        block_id: "simulated:gimbal_sensor".into(),
                        distance: 2.0,
                    },
                    "create:wrench",
                    false,
                ),
                Some(VesselInteraction::OpenValueBox {
                    vessel_id: 4,
                    block_index: 2,
                    kind,
                })
            );
        }
        assert_eq!(gimbal_face(VALUE_GIMBAL_BASE + 6), None);
    }

    #[test]
    fn all_handle_variants_classify_as_onboard_grab_points() {
        for name in aeronautics_physics::handle::VARIANTS {
            let hit = VesselHit {
                vessel_id: 71,
                block_index: 9,
                local: [2, 3, 4],
                local_point: [2.75, 3.5, 4.25],
                hit_face: Some(create_kinetics::Dir::East),
                block_id: format!("simulated:{name}"),
                distance: 3.25,
            };
            assert_eq!(
                classify_hit(&hit, "minecraft:air", false),
                Some(VesselInteraction::HandleGrabToggle {
                    vessel_id: 71,
                    block_index: 9,
                    hit_point_local: hit.local_point,
                    distance: 3.25,
                })
            );
        }
    }

    #[test]
    fn onboard_optical_sensors_open_their_filter_containers() {
        for id in ["simulated:optical_sensor", "simulated:laser_sensor"] {
            let hit = VesselHit {
                vessel_id: 12,
                block_index: 5,
                local: [1, 2, 3],
                local_point: [1.5, 2.5, 3.5],
                hit_face: Some(create_kinetics::Dir::North),
                block_id: id.into(),
                distance: 2.0,
            };
            assert!(crate::transfer::is_container_block(id));
            assert_eq!(
                classify_hit(&hit, "minecraft:air", false),
                Some(VesselInteraction::OpenContainer {
                    vessel_id: 12,
                    block_index: 5,
                })
            );
        }
    }

    #[test]
    fn supported_optical_items_classify_for_onboard_configuration() {
        let mut hit = VesselHit {
            vessel_id: 12,
            block_index: 5,
            local: [1, 2, 3],
            local_point: [1.5, 2.5, 3.5],
            hit_face: Some(create_kinetics::Dir::North),
            block_id: "simulated:optical_sensor".into(),
            distance: 2.0,
        };
        for (block, held) in [
            ("simulated:optical_sensor", "minecraft:gray_dye"),
            ("simulated:laser_pointer", "minecraft:red_dye"),
            ("simulated:laser_pointer", "minecraft:nether_star"),
            ("simulated:laser_pointer", "minecraft:amethyst_shard"),
        ] {
            hit.block_id = block.into();
            assert_eq!(
                classify_hit(&hit, held, false),
                Some(VesselInteraction::ConfigureOptics {
                    vessel_id: 12,
                    block_index: 5,
                })
            );
        }

        hit.block_id = "simulated:optical_sensor".into();
        assert_eq!(
            classify_hit(&hit, "minecraft:red_dye", false),
            Some(VesselInteraction::OpenContainer {
                vessel_id: 12,
                block_index: 5,
            })
        );
    }

    #[test]
    fn diagram_inspects_the_first_visible_vessel_without_activating_its_assembler() {
        let vessel = |id, z| {
            RigidContraption::from_blocks(
                id,
                [0.0, 70.0, z],
                vec![
                    BlockCell::new([1, 0, 0], "minecraft:stone", Facing::North),
                    BlockCell::new([0, 0, 0], "simulated:physics_assembler", Facing::North),
                ],
            )
        };
        let far = vessel(2, 3.0);
        let near = vessel(9, 1.0);
        let candidates = [(2, &far), (9, &near)];
        let cast =
            |reach| raycast_vessel_blocks(&candidates, [0.5, 70.5, -1.0], [0.0, 0.0, 1.0], reach);
        assert!(cast(1.5).is_none());
        let hit = cast(5.0).unwrap();
        assert_eq!(
            classify_hit(&hit, DIAGRAM_ITEM, true),
            Some(VesselInteraction::OpenDiagram {
                vessel_id: 9,
                block_index: 1
            })
        );
        assert_eq!(
            classify_hit(&hit, "", false),
            Some(VesselInteraction::Lever)
        );
    }

    #[test]
    fn spinning_sail_is_picked_at_the_rotated_tip_on_a_banked_ship() {
        let mut body = RigidContraption::from_blocks(
            8,
            [4., 65., 15.],
            vec![
                BlockCell::new([0; 3], "aeronautics:propeller_bearing", Facing::Up),
                BlockCell::new([0, 1, 0], "simulated:white_symmetric_sail", Facing::Up),
                BlockCell::new([1, 1, 0], "simulated:white_symmetric_sail", Facing::Up),
            ],
        );
        body.orientation = quat_from_euler(0.22, 0.14, -0.5);
        body.rotor_angles
            .push(([0; 3], std::f32::consts::FRAC_PI_2));
        let aim = |p| {
            raycast_vessel_blocks(
                &[(8, &body)],
                body.local_to_world(p),
                aeronautics_physics::math::quat_rotate(body.orientation, [0., -1., 0.]),
                4.,
            )
        };
        assert!(aim([1.5, 3., 0.5]).is_none());
        let hit = aim([0.5, 3., -0.5]).unwrap();
        assert_eq!(hit.local, [1, 1, 0]);
        assert!((hit.local_point[0] - 1.5).abs() < 1e-6);
        assert_eq!(hit.hit_face, Some(create_kinetics::Dir::Up));
    }

    #[test]
    fn sail_outline_misses_open_space_and_reports_the_inset_face() {
        use create_kinetics::Dir;
        let aim = |eye, far| {
            let mut best = None;
            raycast_rotors(
                &mut best,
                2,
                eye,
                far,
                3.,
                &Default::default(),
                std::iter::once((
                    [0; 3],
                    "simulated:white_symmetric_sail",
                    None,
                    Some("axis=y"),
                )),
            );
            best
        };
        assert!(aim([0.5, 0.9, -1.], [0.5, 0.9, 2.]).is_none());
        let hit = aim([0.5, 2., 0.5], [0.5, -1., 0.5]).unwrap();
        assert_eq!(hit.face(Dir::North), Dir::Up);
        assert!((hit.local_point[1] - 10. / 16.).abs() < 1e-6);
    }

    #[test]
    fn raycast_hits_rotated_vessel_seat_and_respects_max_distance() {
        let blocks = vec![
            BlockCell::new([0, 0, 0], "minecraft:oak_planks", Facing::North),
            BlockCell::new([2, 0, 0], "create:red_seat", Facing::North),
        ];
        let mut body = RigidContraption::from_blocks(7, [10.0, 64.0, 10.0], blocks);
        // Rotate 90 degrees CCW around Y so local +X rotates to -Z.
        body.orientation = quat_from_euler(std::f64::consts::FRAC_PI_2, 0.0, 0.0);
        let seat_world = body.local_to_world([2.5, 0.5, 0.5]);
        let eye = [seat_world[0] - 3.0, seat_world[1], seat_world[2]];
        let dir = [1.0, 0.0, 0.0];

        let hit = raycast_vessel_blocks(&[(7, &body)], eye, dir, 5.0).expect("must hit seat");
        assert_eq!(hit.vessel_id, 7);
        assert_eq!(hit.local, [2, 0, 0]);
        assert_eq!(hit.block_id, "create:red_seat");
        assert!((hit.distance - 2.5).abs() < 0.05);

        assert!(raycast_vessel_blocks(&[(7, &body)], eye, dir, 2.0).is_none());
    }

    #[test]
    fn raycast_distinguishes_front_block_from_back_block() {
        let blocks = vec![
            BlockCell::new([0, 0, 0], "aeronautics:adjustable_burner", Facing::North),
            BlockCell::new([0, 0, 1], "simulated:steering_wheel", Facing::North),
        ];
        let body = RigidContraption::from_blocks(3, [0.0, 70.0, 0.0], blocks);
        let eye = [0.5, 70.5, -2.0];
        let dir = [0.0, 0.0, 1.0];
        let hit = raycast_vessel_blocks(&[(3, &body)], eye, dir, 6.0).expect("must hit front");
        assert_eq!(hit.local, [0, 0, 0]);
        assert_eq!(hit.block_id, "aeronautics:adjustable_burner");

        let from_back = [0.5, 70.5, 4.0];
        let back_dir = [0.0, 0.0, -1.0];
        let back_hit =
            raycast_vessel_blocks(&[(3, &body)], from_back, back_dir, 6.0).expect("must hit back");
        assert_eq!(back_hit.local, [0, 0, 1]);
        assert_eq!(back_hit.block_id, "simulated:steering_wheel");
        assert_eq!(
            classify_hit(&back_hit, "", false),
            Some(VesselInteraction::Steer)
        );
        assert!(matches!(
            classify_hit(&back_hit, "simulated:creative_physics_staff", false),
            Some(VesselInteraction::GrabToggle { vessel_id: 3, .. })
        ));
        assert_eq!(
            classify_hit(&back_hit, "simulated:creative_physics_staff", true),
            Some(VesselInteraction::Disassemble { vessel_id: 3 })
        );
    }

    #[test]
    fn wrench_reverses_propellers_without_changing_the_mount() {
        for id in [
            "aeronautics:wooden_propeller",
            "aeronautics:andesite_propeller",
            "aeronautics:smart_propeller",
        ] {
            let hit = VesselHit {
                vessel_id: 4,
                block_index: 2,
                local: [0, 0, 0],
                local_point: [0.5; 3],
                hit_face: None,
                block_id: id.into(),
                distance: 2.,
            };
            assert_eq!(classify_hit(&hit, "", false), None);
            assert!(matches!(
                classify_hit(&hit, "create:wrench", false),
                Some(VesselInteraction::ToggleBlock { .. })
            ));
            assert!(matches!(
                classify_hit(&hit, "create:wrench", true),
                Some(VesselInteraction::Disassemble { .. })
            ));
            let props = if id.ends_with("smart_propeller") {
                "axis=x,ceiling=true"
            } else {
                "facing=west"
            };
            let state = format!("{id}[{props},reversed=false]");
            let (new, active, ..) = crate::server::toggle_onboard_block_state(id, &state).unwrap();
            assert!(active && new.contains("reversed=true"));
            let (back, active, ..) = crate::server::toggle_onboard_block_state(id, &new).unwrap();
            assert!(!active);
            assert_eq!(back, state);
        }
    }

    #[test]
    fn toggleable_onboard_blocks_classify_without_iron_doors() {
        for id in [
            "minecraft:lever",
            "minecraft:oak_button",
            "minecraft:oak_door",
            "minecraft:spruce_trapdoor",
            "minecraft:oak_fence_gate",
            "simulated:redstone_inductor",
            "simulated:throttle_lever",
        ] {
            let hit = VesselHit {
                vessel_id: 4,
                block_index: 2,
                local: [0, 1, 0],
                local_point: [0.5, 1.5, 0.5],
                hit_face: None,
                block_id: id.into(),
                distance: 2.0,
            };
            assert_eq!(
                classify_hit(&hit, "minecraft:air", false),
                Some(VesselInteraction::ToggleBlock {
                    vessel_id: 4,
                    block_index: 2,
                })
            );
        }
        assert!(!is_toggleable_onboard_block("minecraft:iron_door"));
        assert!(!is_toggleable_onboard_block("minecraft:iron_trapdoor"));
        assert!(!is_toggleable_onboard_block("minecraft:oak_planks"));

        let wheel_hit = VesselHit {
            vessel_id: 5,
            block_index: 1,
            local: [0, 1, 0],
            local_point: [0.5, 1.5, 0.5],
            hit_face: None,
            block_id: "offroad:wheel_mount".into(),
            distance: 2.0,
        };
        assert_eq!(
            classify_hit(&wheel_hit, "minecraft:air", false),
            Some(VesselInteraction::OpenValueBox {
                vessel_id: 5,
                block_index: 1,
                kind: VALUE_WHEEL_STIFFNESS,
            })
        );

        let chest_hit = VesselHit {
            block_id: "minecraft:chest".into(),
            ..wheel_hit.clone()
        };
        assert_eq!(
            classify_hit(&chest_hit, "minecraft:air", false),
            Some(VesselInteraction::OpenContainer {
                vessel_id: 5,
                block_index: 1,
            })
        );

        let helm_hit = VesselHit {
            block_id: "simulated:steering_wheel".into(),
            ..wheel_hit.clone()
        };
        assert_eq!(
            classify_hit(&helm_hit, "create:wrench", false),
            Some(VesselInteraction::OpenValueBox {
                vessel_id: 5,
                block_index: 1,
                kind: VALUE_STEERING_LIMIT,
            })
        );

        let alt_hit = VesselHit {
            block_id: "simulated:altitude_sensor".into(),
            ..wheel_hit.clone()
        };
        assert_eq!(
            classify_hit(&alt_hit, "minecraft:air", false),
            Some(VesselInteraction::OpenAltitudeSensor {
                vessel_id: 5,
                block_index: 1
            })
        );
        assert_eq!(
            classify_hit(&alt_hit, "minecraft:air", true),
            Some(VesselInteraction::OpenAltitudeSensor {
                vessel_id: 5,
                block_index: 1
            })
        );

        let typewriter_hit = VesselHit {
            block_id: "simulated:linked_typewriter".into(),
            ..wheel_hit.clone()
        };
        assert_eq!(
            classify_hit(&typewriter_hit, "minecraft:air", false),
            Some(VesselInteraction::OpenLinkedTypewriter {
                vessel_id: 5,
                block_index: 1
            })
        );

        for id in [
            "simulated:white_nameplate",
            "simulated:light_blue_nameplate",
        ] {
            let hit = VesselHit {
                block_id: id.into(),
                ..wheel_hit.clone()
            };
            assert_eq!(
                classify_hit(&hit, "minecraft:air", false),
                Some(VesselInteraction::OpenNameplate {
                    vessel_id: 5,
                    block_index: 1
                })
            );
            assert!(matches!(
                classify_hit(&hit, DIAGRAM_ITEM, false),
                Some(VesselInteraction::OpenDiagram { .. })
            ));
        }

        let vel_hit = VesselHit {
            block_id: "simulated:velocity_sensor".into(),
            ..wheel_hit
        };
        assert_eq!(
            classify_hit(&vel_hit, "minecraft:air", false),
            Some(VesselInteraction::OpenValueBox {
                vessel_id: 5,
                block_index: 1,
                kind: VALUE_VELOCITY_MAX,
            })
        );
    }
}
