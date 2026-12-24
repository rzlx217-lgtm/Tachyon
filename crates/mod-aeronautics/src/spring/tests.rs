use super::*;
use crate::net::ServerMsg;

const DIM: &str = "minecraft:overworld";

fn coil() -> Coil {
    Coil {
        ends: [
            Anchor::on_face(None, [0, 0, 0], Dir::Up).unwrap(),
            Anchor::on_face(None, [0, 6, 0], Dir::Down).unwrap(),
        ],
        length: 5.,
        size: Size::Medium,
    }
}

#[test]
fn codec_rejects_truncation_oversize_duplicates_bad_ids_and_out_of_range_lengths() {
    let encode = |coil: Coil| {
        ServerMsg::Spring(Update::Put {
            dimension: DIM.into(),
            previous: coil.ends[0],
            coil,
        })
        .encode()
    };
    let mut c = coil();
    let mut bytes = encode(c);
    assert!(
        matches!(ServerMsg::decode(&bytes),Some(ServerMsg::Spring(Update::Put{coil,..})) if coil == c)
    );
    for n in 0..bytes.len() {
        assert!(ServerMsg::decode(&bytes[..n]).is_none());
    }
    bytes.resize(2050, b' ');
    assert!(ServerMsg::decode(&bytes).is_none());
    for length in [0.99, 9.01, f64::INFINITY] {
        assert!(ServerMsg::decode(&encode(Coil { length, ..c })).is_none());
    }
    c.ends[1].pos = c.ends[0].pos;
    assert!(ServerMsg::decode(&encode(c)).is_none());
    c.ends[1].vessel = Some(0);
    assert!(ServerMsg::decode(&encode(c)).is_none());
    c.ends[1].vessel = Some(42);
    assert!(ServerMsg::decode(&encode(c)).is_some());
    c.ends[1].pos[0] = i32::MIN;
    assert!(ServerMsg::decode(&encode(c)).is_none());
}

#[test]
fn replacing_a_pair_preserves_the_other_dimension_and_disconnect_clears_both() {
    let mut client = Client::default();
    let mut c = coil();
    let first = c.ends[0];
    let other = "minecraft:the_end";
    for dim in [DIM, other] {
        client.apply(Update::Put {
            dimension: dim.into(),
            previous: first,
            coil: c,
        });
    }
    client.apply(Update::Select(Some(Start {
        dimension: DIM.into(),
        anchor: first,
    })));
    assert!(client.view(other).1.is_none());
    assert_eq!(client.view(DIM).1, Some(first));
    c.ends[0].vessel = Some(12);
    for _ in 0..2 {
        client.apply(Update::Put {
            dimension: DIM.into(),
            previous: first,
            coil: c,
        });
    }
    let links = client.view(DIM).0.unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[&c.ends[0]].coil, c);
    client.apply(Update::Remove {
        dimension: DIM.into(),
        first: c.ends[0],
    });
    assert!(client.view(DIM).0.is_none());
    assert_eq!(client.view(other).0.unwrap()[&first].coil, coil());
    client.apply(Update::Reset);
    assert_eq!(client.view(DIM), (None, None));
    assert_eq!(client.view(other), (None, None));
}

#[test]
fn spring_length_is_interpolated_between_client_ticks() {
    let mut client = Client::default();
    let c = coil();
    client.apply(Update::Put {
        dimension: DIM.into(),
        previous: c.ends[0],
        coil: c,
    });
    let mut shorter = c;
    shorter.length = 4.75;
    client.apply(Update::Put {
        dimension: DIM.into(),
        previous: shorter.ends[0],
        coil: shorter,
    });

    let before = client.view(DIM).0.unwrap();
    let initial = before[&c.ends[0]];
    assert_eq!(initial.length_at(0.0), 5.0);
    assert_eq!(initial.length_at(1.0), 5.0);

    client.client_tick();
    let after = client.view(DIM).0.unwrap();
    let rendered = after[&c.ends[0]];
    assert_eq!(rendered.length_at(0.0), 5.0);
    assert!((rendered.length_at(0.5) - 4.975).abs() < 1e-9);
    assert!((rendered.length_at(1.0) - 4.95).abs() < 1e-9);
    client.client_tick();
    assert!((client.view(DIM).0.unwrap()[&c.ends[0]].length_at(1.0) - 4.91).abs() < 1e-9);
}

#[test]
fn stressed_spring_pulses_after_the_render_threshold_and_saturates_at_snap() {
    use std::f64::consts::FRAC_PI_2;
    // Render length 4.75, target 3: onset at 11, break at 14 blocks.
    let tint = |d, time| sleeve::stress(d, 4.75, 3., time);
    assert_eq!(tint(11., 0.), 0x00eb3230);
    assert_eq!(tint(12.5, 3. * FRAC_PI_2) >> 24, 38);
    assert_eq!(tint(14., 3. * FRAC_PI_2) >> 24, 76);
    assert_eq!(tint(16., 9. * FRAC_PI_2) >> 24, 19);
}

#[test]
fn textured_spring_spans_both_eyes_and_repeats_over_its_rest_length() {
    let ends = coil().ends.map(|e| e.mount(&[]).unwrap());
    for (size, radius, width, repeats) in [
        (Size::Small, 0.1875, 0.375, 4.25),
        (Size::Medium, 0.25, 0.5, 4.25),
        (Size::Large, 0.3125, 0.3125, 2.125),
    ] {
        let mut quads = Vec::new();
        sleeve::build(
            &mut quads,
            ends,
            Material::for_size(size),
            5.,
            [0.5, 3., 10.],
            0,
        );
        let mut eyes = [0, 0];
        let mut sides = [false; 2];
        for quad in quads {
            let inner = quad.uv[0][0] > 0.;
            sides[usize::from(inner)] = true;
            assert_eq!((quad.uv[0][0] - quad.uv[3][0]).abs(), width);
            for ([x, y, z], [_, v]) in quad.corners.into_iter().zip(quad.uv) {
                assert!(((x - 0.5).abs() - radius).abs() < 1e-8);
                assert!(((z - 0.5).abs() - radius).abs() < 1e-8);
                let expected = (y - 1.25) / 4.5 * repeats;
                assert!((f64::from(v) - if inner { -expected } else { expected }).abs() < 1e-5);
                for (i, height) in [1.25, 5.75].into_iter().enumerate() {
                    if (y - height).abs() < 1e-8 {
                        eyes[i] += 1;
                    }
                }
            }
        }
        assert_eq!(eyes, [8, 8]);
        assert_eq!(sides, [true, true]);
    }
}

#[test]
fn curved_spring_follows_rolled_mount_without_gaps_or_invalid_geometry() {
    let [a, mut b] = coil().ends.map(|e| e.mount(&[]).unwrap());
    b.center[0] += 2.;
    b.normal = [-1., 0., 0.];
    let (sin, cos) = 0.34_f64.sin_cos();
    b.right = [0., cos, sin];
    let mut quads = Vec::new();
    let material = Material::for_size(Size::Medium);
    sleeve::build(&mut quads, [a, a], material, 5., [0.; 3], 0);
    sleeve::build(&mut quads, [a, b], material, f64::NAN, [0.; 3], 0);
    assert!(quads.is_empty());
    sleeve::build(&mut quads, [a, b], material, 5., [0.; 3], 0);
    let mut far = 0;
    for quad in &quads {
        for (p, uv) in quad.corners.into_iter().zip(quad.uv) {
            assert!(p.into_iter().all(f64::is_finite));
            if uv[1].abs() == 4.25 {
                let delta = v_sub(p, b.eye());
                assert!(v_dot(delta, b.normal).abs() < 1e-9);
                assert!((v_dot(delta, b.right).abs() - 0.25).abs() < 1e-9);
                far += 1;
            } else if uv[1] != 0. {
                assert_eq!(
                    quads
                        .iter()
                        .filter(|other| other.corners.contains(&p))
                        .count(),
                    4
                );
            }
        }
    }
    assert_eq!(far, 8);
}

#[test]
fn vertical_winding_starts_and_ends_at_the_recessed_eyes_and_grows_with_size() {
    let mounts = coil().ends.map(|e| e.mount(&[]).unwrap());
    let mut previous = 0.;
    for size in [Size::Small, Size::Medium, Size::Large] {
        let mut mesh = Mesh::new([5., 4., 10.], 4096, 4096);
        mesh.coil(mounts, size, 5., geometry::Ink::Metal(0));
        assert!(!mesh.quads.is_empty());
        let start = mesh.quads.first().unwrap().corners;
        let end = mesh.quads.last().unwrap().corners;
        let midpoint = |a, b| v_scale(v_add(a, b), 0.5);
        assert!(v_len(v_sub(midpoint(start[0], start[1]), [0.5, 1.25, 0.5])) < 1e-9);
        assert!(v_len(v_sub(midpoint(end[2], end[3]), [0.5, 5.75, 0.5])) < 1e-9);
        let mut radius: f64 = 0.;
        for quad in mesh.quads {
            assert!(quad.corners.into_iter().flatten().all(f64::is_finite));
            let [x, _, z] = midpoint(quad.corners[0], quad.corners[1]);
            radius = radius.max((x - 0.5).hypot(z - 0.5));
        }
        assert!(radius > previous);
        previous = radius;
    }
}

#[test]
fn preview_uses_center_distance_and_does_not_exceed_shared_geometry_capacity() {
    let [a, mut b] = coil().ends.map(|e| e.mount(&[]).unwrap());
    assert_eq!(placement_length(0.), None);
    assert_eq!(placement_length(v_len(v_sub(a.center, b.center))), Some(5.));
    b.center[1] = 10.5;
    assert_eq!(placement_length(v_len(v_sub(a.center, b.center))), Some(9.));
    b.center[1] += 0.01;
    assert_eq!(placement_length(v_len(v_sub(a.center, b.center))), None);
    let mut mesh = Mesh::new([0.; 3], 10, 2);
    mesh.marker(a, PIN);
    mesh.marker(b, BAD);
    mesh.coil([a, b], Size::Medium, 9., geometry::Ink::Metal(0));
    assert_eq!(mesh.lines.last().unwrap().to, b.eye());
    assert!(mesh.lines.len() <= 10 && mesh.quads.len() <= 2);
    let mut invalid = Mesh::new([0.; 3], 4096, 4096);
    invalid.coil([a, a], Size::Medium, 1., geometry::Ink::Metal(0));
    b.center[0] = f64::NAN;
    invalid.coil([a, b], Size::Medium, 1., geometry::Ink::Metal(0));
    assert!(invalid.lines.is_empty() && invalid.quads.is_empty());
}

fn support_vessel() -> RenderVessel {
    use aeronautics_physics::{BlockCell, RigidContraption, StepTelemetry};
    let body = RigidContraption::from_blocks(
        3,
        [0.; 3],
        vec![BlockCell::new([0; 3], "minecraft:stone", Facing::Up)],
    );
    let snap = crate::net::snapshot_from(&body, DIM, None, StepTelemetry::default());
    let h = std::f64::consts::FRAC_1_SQRT_2;
    RenderVessel {
        id: 3,
        position: [0.; 3],
        orientation: [h, 0., h, 0.],
        center_of_mass: [0.5; 3],
        drives: Arc::default(),
        name: Arc::from(""),
        engine_rpm: 0.,
        burner_heat: 0,
        propeller_angle: 0.,
        wheel_visuals: vec![],
        cannons: Default::default(),
        blocks: Arc::new(snap.blocks),
    }
}

#[test]
fn winding_rotates_with_its_support_even_when_the_axis_passes_through_vertical() {
    let mut v = support_vessel();
    let mut ends = coil().ends;
    for end in &mut ends {
        end.vessel = Some(v.id);
    }
    let draw = |v: &RenderVessel| {
        let mounts = ends.map(|e| e.mount(std::slice::from_ref(v)).unwrap());
        let mut mesh = Mesh::new([0.; 3], 4096, 0);
        mesh.coil(mounts, Size::Medium, 5., geometry::Ink::Preview(GOOD));
        mesh.lines
    };
    v.center_of_mass = [0.; 3];
    v.orientation = [1., 0., 0., 0.];
    let before = draw(&v);
    let h = std::f64::consts::FRAC_1_SQRT_2;
    v.orientation = [h, h, 0., 0.];
    let after = draw(&v);
    assert!(before.len() > 1);
    assert_eq!(before.len(), after.len());
    for (original, rotated) in before.iter().zip(after) {
        let [x, y, z] = original.to;
        assert!(v_len(v_sub(rotated.to, [x, -z, y])) < 1e-8);
    }
}

#[test]
fn rotated_vessel_preview_hits_local_face_only_in_front_of_world_obstruction() {
    let mut vessels = [support_vessel()];
    let eye = [0.5, 0.5, -3.];
    let dir = [0., 0., 1.];
    assert!(crate::guide::aboard(&vessels, eye, dir, 2.9).is_none());
    let hit = crate::guide::aboard(&vessels, eye, dir, 4.5).unwrap();
    assert_eq!(hit.cube_face(), Some(Dir::East));
    let a = Anchor::on_face(Some(3), hit.local, Dir::East).unwrap();
    assert!(a.mount(&[]).is_none());
    assert!(v_len(v_sub(a.mount(&vessels).unwrap().eye(), [0.5, 0.5, -0.25])) < 1e-9);
    vessels[0].position[0] = f64::NAN;
    assert!(a.mount(&vessels).is_none());
}

#[test]
fn both_spring_eyes_follow_the_same_partial_tick_as_the_moving_hulls() {
    use aeronautics_physics::{BlockCell, RigidContraption, StepTelemetry};
    let _guard = solid::SOLID_TEST_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    solid::clear();
    let mut pair = coil();
    for (index, anchor) in pair.ends.iter_mut().enumerate() {
        let id = 11 + index as u64;
        anchor.vessel = Some(id);
        anchor.pos = [0; 3];
        let body = RigidContraption::from_blocks(
            id,
            [0., index as f64 * 4., 0.],
            vec![BlockCell::new([0; 3], BLOCK, anchor.facing)],
        );
        let mut snap = crate::net::snapshot_from(&body, DIM, None, StepTelemetry::default());
        solid::apply_snapshot(snap.clone());
        snap.position[0] += if index == 0 { 4. } else { -4. };
        solid::apply_snapshot(snap);
    }
    solid::client_tick();
    let vessels = solid::render_vessels(DIM, 0.25);
    let [a, b] = pair.ends.map(|e| e.mount(&vessels).unwrap().eye());
    assert_eq!(a, [1.5, 0.25, 0.5]);
    assert_eq!(b, [-0.5, 4.75, 0.5]);
    solid::remove_vessel(11);
    assert!(
        pair.ends[0]
            .mount(&solid::render_vessels(DIM, 0.5))
            .is_none()
    );
    solid::clear();
}

#[test]
fn spring_warning_tracks_the_moving_controller_even_when_the_world_mount_is_first() {
    let mut link = coil();
    link.length = 3.;
    let [fixed, mut moving] = link.ends.map(|e| e.mount(&[]).unwrap());
    link.ends[1].vessel = Some(7);
    // The controller eye is 14 blocks from the fixed block centre. The
    // visible eye-to-eye span is only 13.75 on this reversed support.
    let mut fixed = fixed;
    fixed.normal = [0., -1., 0.];
    moving.center[1] = fixed.center[1] + 13.75;
    let time = 3. * std::f64::consts::FRAC_PI_2;
    assert_eq!(
        VisualCoil::new(link).stress([fixed, moving], 3., time) >> 24,
        76
    );
    link.ends.reverse();
    assert_eq!(
        VisualCoil::new(link).stress([moving, fixed], 3., time) >> 24,
        76
    );
    link.ends[1].vessel = Some(7);
    assert_eq!(
        VisualCoil::new(link).stress([moving, fixed], 3., time) >> 24,
        0
    );
}

#[test]
fn spring_inspection_tracks_target_length_and_only_offers_allowed_edits() {
    let mut visual = VisualCoil::new(coil());
    let tip = inspect(visual, &[], false, false).unwrap();
    assert_eq!(tip.values, [5., 4.]);
    assert_eq!((tip.title, tip.detail), ("medium", "adjust"));
    assert_eq!(inspect(visual, &[], true, false).unwrap().detail, "resize");
    assert_eq!(inspect(visual, &[], false, true).unwrap().detail, "cancel");
    visual.coil.size = Size::Large;
    visual.coil.length = 9.;
    let tip = inspect(visual, &[], false, false).unwrap();
    assert_eq!((tip.title, tip.detail), ("large", "shorten"));
    assert_eq!(tip.values, [9., 4.]);
    visual.coil.length = 1.;
    assert_eq!(
        inspect(visual, &[], false, false).unwrap().detail,
        "lengthen"
    );
}

#[test]
fn spring_inspection_snap_warning_requires_a_loaded_moving_controller() {
    let mut c = coil();
    c.length = 1.;
    c.ends[1].vessel = Some(3);
    let mut v = support_vessel();
    v.position[1] = 1.75;
    let read = |c, vessels: &[RenderVessel]| inspect(VisualCoil::new(c), vessels, false, false);
    assert!(read(c, &[]).is_none());
    // Physical eye is exactly 6 blocks away. The server starts its timer only above 6.
    assert!(!read(c, &[v.clone()]).unwrap().warning);
    v.position[1] += 0.01;
    assert_eq!(read(c, &[v.clone()]).unwrap().detail, "snap");
    c.ends.reverse();
    assert!(read(c, &[v.clone()]).unwrap().warning);
    c.ends[1].vessel = Some(3);
    assert!(!read(c, &[v]).unwrap().warning);
}
