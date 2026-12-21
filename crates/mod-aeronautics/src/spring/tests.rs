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
    assert!(rendered.length_at(0.5) < 5.0);
    assert!(rendered.length_at(1.0) < 5.0);
    assert!(rendered.length_at(1.0) > shorter.length);
}

#[test]
fn vertical_winding_starts_and_ends_at_the_recessed_eyes_and_grows_with_size() {
    let mounts = coil().ends.map(|e| e.mount(&[]).unwrap());
    let mut previous = 0.;
    for size in [Size::Small, Size::Medium, Size::Large] {
        let mut mesh = Mesh::new([5., 4., 10.], 4096, 4096);
        mesh.coil(mounts, size, 5., None);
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
    mesh.coil([a, b], Size::Medium, 9., None);
    assert_eq!(mesh.lines.last().unwrap().to, b.eye());
    assert!(mesh.lines.len() <= 10 && mesh.quads.len() <= 2);
    let mut invalid = Mesh::new([0.; 3], 4096, 4096);
    invalid.coil([a, a], Size::Medium, 1., None);
    b.center[0] = f64::NAN;
    invalid.coil([a, b], Size::Medium, 1., None);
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
        mesh.coil(mounts, Size::Medium, 5., Some(GOOD));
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
    assert!(aboard(&vessels, eye, dir, 2.9).is_none());
    let hit = aboard(&vessels, eye, dir, 4.5).unwrap();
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
