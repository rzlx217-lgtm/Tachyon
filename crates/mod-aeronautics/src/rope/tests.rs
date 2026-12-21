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
fn recessed_eye_rotates_around_the_vessel_center_and_waits_for_its_pose() {
    let [winch, mut connector] = link().ends;
    assert_eq!(winch.world(&[]), Some([0.5; 3]));
    assert_eq!(connector.world(&[]), Some([6.75, 0.5, 0.5]));
    connector.anchor.vessel = Some(2);
    assert_eq!(connector.world(&[]), None);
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
        blocks: Arc::default(),
    }];
    let eye = connector.world(&vessels).unwrap();
    assert!(v_len(v_sub(eye, [10.5, 64.5, 14.25])) < 1e-9);
    vessels[0].position[0] = f64::NAN;
    assert_eq!(connector.world(&vessels), None);
}

#[test]
fn slack_cable_sags_between_fixed_eyes_and_respects_the_shared_line_budget() {
    let a = [0., 10., 0.];
    let b = [6., 10., 0.];
    let mut lines = vec![];
    cable(&mut lines, 16, a, b, 10., 0xffffffff);
    assert_eq!(lines.first().unwrap().from, a);
    assert_eq!(lines.last().unwrap().to, b);
    assert!(lines.iter().any(|l| l.to == [3., 6., 0.]));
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
