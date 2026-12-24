use super::*;
use crate::net::ServerMsg;
use aeronautics_physics::Facing;
use std::sync::Arc;

const DIM: &str = "minecraft:overworld";

fn link() -> Link {
    let holder = |pos, facing, winch| Holder {
        anchor: Anchor {
            vessel: None,
            pos,
            facing,
        },
        winch,
    };
    Link {
        dimension: DIM.into(),
        ends: [
            holder([0; 3], Facing::Up, true),
            holder([6, 0, 0], Facing::West, false),
        ],
        length: 8.,
        stretch_timer: 0,
        guides: Vec::new(),
    }
}

#[test]
fn codec_rejects_partial_messages_and_impossible_links() {
    let encode = |link: &Link| {
        ServerMsg::Rope(Update::Put {
            previous: link.ends[0].anchor,
            link: link.clone(),
        })
        .encode()
    };
    let mut pair = link();
    let mut bytes = encode(&pair);
    assert_eq!(bytes[0], 19);
    assert!(matches!(
        ServerMsg::decode(&bytes),
        Some(ServerMsg::Rope(Update::Put { link, .. })) if link == pair
    ));
    for n in 0..bytes.len() {
        assert!(ServerMsg::decode(&bytes[..n]).is_none());
    }
    bytes.resize(2050, b' ');
    assert!(ServerMsg::decode(&bytes).is_none());
    for invalid in [0.99, 40.01, f64::NAN] {
        pair.length = invalid;
        assert!(ServerMsg::decode(&encode(&pair)).is_none());
    }
    pair.length = 40.;
    pair.ends[1].winch = true;
    assert!(ServerMsg::decode(&encode(&pair)).is_none());
    pair.ends[1].winch = false;
    pair.ends[1].anchor.pos = [0; 3];
    assert!(ServerMsg::decode(&encode(&pair)).is_none());
    pair.ends[1].anchor.vessel = Some(0);
    assert!(ServerMsg::decode(&encode(&pair)).is_none());
    pair.ends[1].anchor.vessel = Some(7);
    assert!(ServerMsg::decode(&encode(&pair)).is_some());
    pair.dimension.clear();
    assert!(ServerMsg::decode(&encode(&pair)).is_none());
}

#[test]
fn lift_replaces_only_the_local_pair_and_disconnect_clears_preview_and_links() {
    let mut client = Client::default();
    let mut pair = link();
    let first = pair.ends[0];
    let other = "minecraft:the_end";
    for dim in [DIM, other] {
        client.apply(Update::Put {
            previous: first.anchor,
            link: Link {
                dimension: dim.into(),
                ..pair.clone()
            },
        });
    }
    client.apply(Update::Select(Some(Start {
        dimension: DIM.into(),
        holder: first,
    })));
    pair.ends[0].anchor.vessel = Some(5);
    for length in [7., 6.] {
        pair.length = length;
        client.apply(Update::Put {
            previous: first.anchor,
            link: pair.clone(),
        });
    }
    // Server updates arrive before the next client tick. The transient render
    // state therefore still shows the previous rope length until interpolation
    // advances it.
    assert_eq!(client.view(DIM), (Some(first), vec![(pair.ends, 7.)]));
    client.client_tick();
    assert_eq!(client.view(DIM), (Some(first), vec![(pair.ends, 6.)]));
    client.apply(Update::Remove {
        dimension: DIM.into(),
        first: pair.ends[0].anchor,
    });
    assert_eq!(client.view(DIM), (Some(first), vec![]));
    assert_eq!(client.view(other), (None, vec![(link().ends, 8.)]));
    client.apply(Update::Reset);
    for dim in [DIM, other] {
        assert_eq!(client.view(dim), (None, vec![]));
    }
}

#[test]
fn winch_length_is_interpolated_between_client_ticks() {
    let mut client = Client::default();
    let pair = link();
    client.apply(Update::Put {
        previous: pair.ends[0].anchor,
        link: pair.clone(),
    });
    assert_eq!(client.view_at(DIM, 0.5).1, vec![(pair.ends, 8.)]);

    let mut shorter = pair.clone();
    shorter.length = 6.;
    client.apply(Update::Put {
        previous: shorter.ends[0].anchor,
        link: shorter.clone(),
    });
    // The target changes immediately, while the rendered length still starts
    // at the previous tick's value until the client tick advances it.
    assert_eq!(client.view(DIM).1, vec![(pair.ends, 8.)]);
    client.client_tick();
    assert_eq!(client.view_at(DIM, 0.0).1, vec![(pair.ends, 8.)]);
    assert_eq!(client.view_at(DIM, 0.5).1, vec![(pair.ends, 7.)]);
    assert_eq!(client.view_at(DIM, 1.0).1, vec![(pair.ends, 6.)]);
    client.client_tick();
    assert_eq!(client.view(DIM).1, vec![(pair.ends, 6.)]);
}

#[test]
fn recessed_eye_rotates_around_the_vessel_center_and_waits_for_its_pose() {
    let [winch, mut connector] = link().ends;
    assert_eq!(winch.sockets(&[]), Some([[0.5; 3]; 2]));
    assert_eq!(
        connector.sockets(&[]),
        Some([[6.75, 0.5, 0.5], [6.6875, 0.5, 0.5]])
    );
    connector.anchor.vessel = Some(2);
    assert_eq!(connector.sockets(&[]), None);
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let mut vessels = [RenderVessel {
        id: 2,
        position: [10., 64., 20.],
        orientation: [h, 0., h, 0.],
        center_of_mass: [0.5; 3],
        drives: Arc::default(),
        name: Arc::from(""),
        engine_rpm: 0.,
        burner_heat: 0,
        propeller_angle: 0.,
        wheel_visuals: vec![],
        cannons: Default::default(),
        blocks: Arc::default(),
    }];
    let [eye, pin] = connector.sockets(&vessels).unwrap();
    assert!(v_len(v_sub(pin, [10.5, 64.5, 14.3125])) < 1e-9);
    assert!(v_len(v_sub(eye, [10.5, 64.5, 14.25])) < 1e-9);
    vessels[0].position[0] = f64::NAN;
    assert_eq!(connector.sockets(&vessels), None);
}

#[test]
fn selected_holder_must_still_match_the_vessel_block_and_its_orientation() {
    use aeronautics_physics::{BlockCell, RigidContraption, StepTelemetry};
    struct Host;
    impl mod_api::Host for Host {}
    mod_api::impl_host_areas!(Host);
    impl ClientHost for Host {}
    mod_api::impl_client_host_areas!(Host);

    let mut selected = link().ends[1];
    selected.anchor.vessel = Some(2);
    let body = RigidContraption::from_blocks(
        2,
        [0.; 3],
        vec![BlockCell::new(selected.anchor.pos, CONNECTOR, Facing::West)],
    );
    let snap = crate::net::snapshot_from(&body, DIM, None, StepTelemetry::default());
    let mut vessels = [RenderVessel {
        id: 2,
        position: [8., 20., 4.],
        orientation: [1., 0., 0., 0.],
        center_of_mass: snap.center_of_mass,
        drives: Arc::default(),
        name: Arc::from(""),
        engine_rpm: 0.,
        burner_heat: 0,
        propeller_angle: 0.,
        wheel_visuals: vec![],
        cannons: Default::default(),
        blocks: Arc::new(snap.blocks),
    }];
    assert!(selected.present(&Host, &vessels));
    Arc::make_mut(&mut vessels[0].blocks)[0].facing = Facing::North;
    assert!(!selected.present(&Host, &vessels));
    let block = &mut Arc::make_mut(&mut vessels[0].blocks)[0];
    block.facing = Facing::West;
    block.block_id = WINCH.into();
    assert!(!selected.present(&Host, &vessels));
    vessels[0].blocks = Arc::default();
    assert!(!selected.present(&Host, &vessels));
}

#[test]
fn slack_cable_sags_between_fixed_eyes_and_respects_the_shared_line_budget() {
    let a = [0., 10., 0.];
    let b = [6., 10., 0.];
    let mut lines = vec![];
    cable(&mut lines, 16, a, b, 10., 0xffffffff);
    assert_eq!(lines.first().unwrap().from, a);
    assert_eq!(lines.last().unwrap().to, b);
    assert!(lines.iter().any(|l| l.to[1] < 9.0));
    assert!(lines.iter().all(|l| matches!(l.depth, WorldDepth::Tested)));
    assert!(lines.windows(2).all(|l| l[0].to == l[1].from));
    lines.clear();
    cable(&mut lines, 16, a, b, 4., 0xffffffff);
    assert_eq!(lines.len(), 1);
    cable(&mut lines, 2, b, a, 10., 0xffffffff);
    cable(&mut lines, 2, b, a, 10., 0xffffffff);
    assert_eq!(lines.len(), 2);
    assert_eq!((lines[1].from, lines[1].to), (b, a));
}

#[test]
fn model_segments_meet_at_the_eyes_without_stretching_the_cross_section() {
    let start = [12., 81., -3.];
    for (end, length) in [
        ([12., 77., -3.], 4.),
        ([18., 81., -3.], 6.),
        ([17., 83., -2.], 8.),
    ] {
        let copies = strand_copies(start, end, length, 0xffffffff);
        let mut previous = start;
        for copy in copies {
            let point = |x: f32, y: f32, z: f32| {
                [0, 1, 2].map(|r| {
                    let m = &copy.transform[4 * r..];
                    copy.origin[r] + f64::from(m[0] * x + m[1] * y + m[2] * z + m[3])
                })
            };
            let base = point(0.5, 0., 0.5);
            assert!(v_len(v_sub(base, previous)) < 1e-6);
            for side in [point(1., 0., 0.5), point(0.5, 0., 1.)] {
                assert!((v_len(v_sub(side, base)) - 0.5).abs() < 1e-6);
            }
            previous = point(0.5, 1., 0.5);
        }
        assert!(v_len(v_sub(previous, end)) < 1e-6);
    }
}

#[test]
fn winch_takes_up_the_fractional_piece_without_sliding_or_scaling_knots() {
    for winch in [0., 0.125, 0.25] {
        let pieces = strand_copies([winch, 0., 0.], [4.375, 0., 0.], 4.375 - winch, 0xffffffff);
        assert_eq!(pieces.len(), 5);
        for (i, piece) in pieces[1..].iter().enumerate() {
            let knot = joint(piece);
            assert!(v_len(v_sub(knot.origin, [i as f64 + 0.375, 0., 0.])) < 1e-9);
            for row in knot.transform.chunks_exact(4) {
                assert!((0.5 * (row[0] + row[1] + row[2]) + row[3]).abs() < 1e-6);
            }
        }
    }
    let pieces = strand_copies([0.; 3], [5.0, 0., 0.], 4.001, 0xffffffff);
    assert_eq!(pieces.len(), 4);
    assert_eq!(pieces[0].origin, [0.; 3]);
    assert_eq!(joint(&pieces[1]).transform[1], 1.0);
}

#[test]
fn slack_knots_fall_with_inertia_interpolate_and_stop_at_a_slab() {
    let ends = [[4., 2., 0.], [0., 2., 0.]];
    let mut strand = slack::Strand::default();
    let floor =
        |from: Vec3, to: Vec3| (from[1] > 0.5 && to[1] <= 0.5).then_some([to[0], 0.5, to[2]]);
    strand.tick(ends, 6., floor);
    let first = strand.points(ends, 6., 1.).unwrap();
    assert!((first[3][1] - (2. - 9.81 * 0.05 * 0.05)).abs() < 1e-9);
    strand.tick(ends, 6., floor);
    let second = strand.points(ends, 6., 1.).unwrap();
    let middle = strand.points(ends, 6., 0.5).unwrap();
    assert!(first[3][1] - second[3][1] > 2. - first[3][1]);
    assert!((middle[3][1] - (first[3][1] + second[3][1]) / 2.).abs() < 1e-9);
    for _ in 0..80 {
        strand.tick(ends, 6., floor);
        let points = strand.points(ends, 6., 1.).unwrap();
        assert_eq!([points[0], points[6]], ends);
        assert!(points.iter().all(|p| p[1] >= 0.625 - 1e-8));
    }
    let supported = strand.points(ends, 6., 1.).unwrap();
    assert!((supported[3][1] - 0.625).abs() < 1e-7);
    assert!(
        supported
            .windows(2)
            .all(|pair| v_len(v_sub(pair[0], pair[1])) <= 1.012)
    );
    for _ in 0..8 {
        strand.tick(ends, 6., |_, _| None);
    }
    assert!(strand.points(ends, 6., 1.).unwrap()[3][1] < 0.5);
}

#[test]
fn reeling_preserves_far_knots_while_teleporting_drops_old_swing() {
    let ends = [[5., 10., 0.], [0., 10., 0.]];
    let mut strand = slack::Strand::default();
    for _ in 0..30 {
        strand.tick(ends, 7.2, |_, _| None);
    }
    let old = strand.points(ends, 7.2, 1.).unwrap();
    assert!(old[4][1] < 8.5);
    strand.tick(ends, 6.95, |_, _| None);
    let previous = strand.points(ends, 6.95, 0.).unwrap();
    assert_eq!(&previous[1..], &old[2..]);
    let moved = ends.map(|p| v_add(p, [1024., 80., 0.]));
    strand.tick(moved, 6.95, |_, _| None);
    let relocated = strand.points(moved, 6.95, 0.5).unwrap();
    assert!(relocated.iter().all(|p| p[0] >= 1024. && p[1] > 89.9));
    assert_eq!(strand.points(moved, 5., 1.), None);
}

#[test]
fn winding_across_a_whole_block_keeps_knots_on_the_floor_between_ticks() {
    let ends = [[4., 2., 0.], [0., 2., 0.]];
    let floor =
        |from: Vec3, to: Vec3| (from[1] > 0.5 && to[1] <= 0.5).then_some([to[0], 0.5, to[2]]);
    let mut strand = slack::Strand::default();
    for _ in 0..80 {
        strand.tick(ends, 6.125, floor);
    }
    let old = strand.points(ends, 6.125, 1.).unwrap();
    strand.tick(ends, 5.875, floor);
    assert_eq!(strand.points(ends, 6.125, 0.).unwrap(), old);
    for (before, after) in [(6.125, 5.875), (5.875, 6.125)] {
        if after > before {
            strand.tick(ends, after, floor);
        }
        for t in [0.0, 0.25, 0.499, 0.5, 0.501, 0.75, 1.] {
            let length = before + t * (after - before);
            let path = strand.points(ends, length, t).unwrap();
            assert_eq!(path.len(), length.ceil() as usize + 1);
            assert_eq!([path[0], *path.last().unwrap()], ends);
            assert!((path[path.len() - 4][1] - 0.625).abs() < 1e-6);
            if length > 6. && length < 6.001 {
                assert!(v_len(v_sub(path[1], ends[0])) < 0.002);
            }
        }
    }
}

#[test]
fn guide_packets_keep_the_line_on_the_support_while_both_free_ends_sag() {
    let mut pair = link();
    pair.guides = vec![[2., 1., 0.], [4., 1., 0.]];
    let packet = |link: Link| {
        ServerMsg::Rope(Update::Put {
            previous: link.ends[0].anchor,
            link,
        })
        .encode()
    };
    let Some(ServerMsg::Rope(Update::Put { link: decoded, .. })) =
        ServerMsg::decode(&packet(pair.clone()))
    else {
        panic!()
    };
    let path = routed_points([0., 1., 0.], &decoded.guides, [6., 1., 0.], 8.);
    assert_eq!(path.len(), 9);
    assert_eq!(&path[3..6], &[[2., 1., 0.], [3., 1., 0.], [4., 1., 0.]]);
    assert!(path[1][1] < 1. && path[7][1] < 1.);
    pair.guides = vec![[0.; 3]; routing::MAX_GUIDES + 1];
    assert!(ServerMsg::decode(&packet(pair)).is_none());
}

#[test]
fn fractional_contact_does_not_reset_knot_spacing_at_an_edge() {
    let a = [0., 1., 0.];
    let b = [5.5, 1., 0.];
    let guides = [[1.125, 1., 0.], [3.125, 1., 0.]];
    let path = routed_points(a, &guides, b, 5.5);
    assert_eq!(
        path.iter().map(|p| p[0]).collect::<Vec<_>>(),
        [0., 0.5, 1.125, 1.5, 2.5, 3.125, 3.5, 4.5, 5.5]
    );
    assert!(routed_points([f64::NAN; 3], &guides, b, 5.5).is_empty());
}

#[test]
fn limited_lines_keep_the_terrain_route_or_skip_the_strand() {
    let a = [0., 1., 0.];
    let b = [6., 1., 0.];
    let guides = [[2., 2., 0.], [4., 2., 0.]];
    let path = routed_points(a, &guides, b, 9.);
    let mut lines = Vec::new();
    path_lines(&mut lines, 2, &path, &guides, 0xffffffff);
    assert!(lines.is_empty());
    path_lines(&mut lines, 3, &path, &guides, 0xffffffff);
    let spans: Vec<_> = lines.iter().map(|l| (l.from, l.to)).collect();
    assert_eq!(
        spans,
        [(a, guides[0]), (guides[0], guides[1]), (guides[1], b)]
    );
    let deck = [3., 0.625, 0.];
    path_lines(
        &mut lines,
        5,
        &[a, [1., 0.8, 0.], deck, [5., 0.8, 0.], b],
        &[],
        0xffffffff,
    );
    assert_eq!((lines[3].from, lines[3].to, lines[4].to), (a, deck, b));
    assert_eq!(lines.len(), 5);
}

#[test]
fn rope_guide_snaps_to_the_eye_but_applies_the_server_limit_at_the_pin() {
    let [first, mut target] = link().ends;
    let mut client = Client::default();
    client.apply(Update::Select(Some(Start {
        dimension: DIM.into(),
        holder: first,
    })));
    let check = |target, limit| {
        let mut lines = Vec::new();
        let tip = preview(
            &client,
            DIM,
            &[],
            Some(Aim::Rope {
                hand: [1.; 3],
                target,
                cut: false,
            }),
            0.,
            &mut lines,
            limit,
        )
        .unwrap();
        (tip, lines)
    };
    let (tip, lines) = check(Some(target), 1);
    assert_eq!(tip.detail, "connect_winch");
    assert_eq!(tip.values, [6.1875]);
    assert_eq!(lines[0].to, [6.75, 0.5, 0.5]);
    assert_eq!(lines[0].from, [0.5; 3]);
    assert!(!tip.warning);
    assert_eq!(check(None, 1).1[0].to, [1.; 3]);
    assert_eq!(check(Some(first), 1).0.detail, "same");
    assert_eq!(
        check(
            Some(Holder {
                winch: true,
                ..target
            }),
            0
        )
        .0
        .detail,
        "two_winches"
    );
    target.anchor.pos[0] = 40;
    assert_eq!(check(Some(target), 0).0.detail, "range");
    target.anchor.facing = Facing::East;
    assert!(!check(Some(target), 0).0.warning);
    assert_eq!(placement_length(40.), None);
    assert_eq!(placement_length(0.5), Some(1.));
    assert_eq!(placement_length(f64::NAN), None);
}

#[test]
fn inspection_uses_routed_distance_and_warns_at_the_same_winch_threshold() {
    let pair = link();
    let mut visual = VisualLink::new(pair.ends, 8.);
    let info = inspect(&visual, &[], 1., false).unwrap();
    assert_eq!(info.detail, "slack");
    assert_eq!(info.values, [8., 6.1875]);
    visual.guides = vec![[3., 8., 0.]];
    let info = inspect(&visual, &[], 1., false).unwrap();
    assert_eq!(info.detail, "blocked_winch");
    assert!(info.warning && info.values[1] > 10.);
    assert_eq!(inspect(&visual, &[], 0., true).unwrap().detail, "cut");
    visual.ends[0].winch = false;
    assert_eq!(
        inspect(&visual, &[], 0., false).unwrap().detail,
        "stretched"
    );
    visual.ends[0].anchor.vessel = Some(19);
    assert!(inspect(&visual, &[], 0., false).is_none());
}

#[test]
fn preview_checks_occupancy_on_either_end_in_the_selected_dimension() {
    let pair = link();
    let mut client = Client::default();
    client.apply(Update::Put {
        previous: pair.ends[0].anchor,
        link: pair.clone(),
    });
    let mut free = pair.ends[1];
    free.anchor.pos[2] = 2;
    let check = |client: &Client, target, dim| {
        preview(
            client,
            dim,
            &[],
            Some(Aim::Rope {
                hand: [0.; 3],
                target: Some(target),
                cut: false,
            }),
            1.,
            &mut vec![],
            0,
        )
        .unwrap()
    };
    assert_eq!(check(&client, pair.ends[1], DIM).title, "winch");
    for (holder, target) in [(free, pair.ends[1]), (pair.ends[0], free)] {
        client.apply(Update::Select(Some(Start {
            dimension: DIM.into(),
            holder,
        })));
        assert_eq!(check(&client, target, DIM).detail, "occupied");
        assert_eq!(
            check(&client, target, "minecraft:the_nether").detail,
            "first"
        );
    }
}
