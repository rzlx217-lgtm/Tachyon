use super::*;

const CENTER: Vec3 = [0.5; 3];
const EAST: Vec3 = [1., 0., 0.];

fn raw(data: &Compound, key: &str) -> f64 {
    let Tag::Double(bits) = data[&key.into()] else {
        panic!("missing {key}")
    };
    f64::from_bits(bits)
}

#[test]
fn directional_receivers_filter_the_rear_and_side_and_include_the_range_boundary() {
    for face in Dir::ALL {
        let mut data = new_data(DIRECTIONAL);
        let axis = face.normal();
        let ahead = |n| axis.map(|x| x * n);
        let side = Dir::ALL
            .into_iter()
            .find(|d| d.axis() != face.axis())
            .unwrap()
            .normal();
        let sample = |data: &mut Compound, at| {
            evaluate(DIRECTIONAL, data, CENTER, axis.map(f64::from), [(at, 15)])
        };
        for at in [[0; 3], side, ahead(-1), ahead(257)] {
            assert_eq!(sample(&mut data, at), 0);
            assert_eq!(raw(&data, "ReceivedValue"), 0.);
        }
        assert_eq!(sample(&mut data, ahead(256)), 15);
        assert_eq!(raw(&data, "ReceivedValue"), 90.);
        assert_eq!(sample(&mut data, [0, 1, 2].map(|i| axis[i] + side[i])), 8);
        assert!((raw(&data, "ReceivedValue") - 45.).abs() < 1e-8);
    }
}

#[test]
fn strongest_adjusted_power_wins_and_a_tie_keeps_the_first_reading() {
    let mut data = new_data(DIRECTIONAL);
    let sources = [([1, 1, 0], 15), ([2, 0, 0], 9), ([1, 0, 0], 0)];
    assert_eq!(evaluate(DIRECTIONAL, &mut data, CENTER, EAST, sources), 9);
    assert_eq!(raw(&data, "ReceivedValue"), 90.);
    let sources = [([1, 1, 0], 15), ([2, 0, 0], 8)];
    assert_eq!(evaluate(DIRECTIONAL, &mut data, CENTER, EAST, sources), 8);
    assert!((raw(&data, "ReceivedValue") - 45.).abs() < 1e-8);
    assert_eq!(evaluate(DIRECTIONAL, &mut data, CENTER, EAST, []), 0);
    assert_eq!(raw(&data, "ReceivedValue"), 0.);
}

#[test]
fn modulating_range_is_linear_rounded_up_and_a_collapsed_range_is_inclusive() {
    let mut data = new_data(MODULATING);
    let sample =
        |data: &mut Compound, n: i32| evaluate(MODULATING, data, CENTER, EAST, [([0, 0, -n], 15)]);
    for (distance, expected) in [(0, 15), (8, 15), (36, 8), (63, 1), (64, 0), (65, 0)] {
        assert_eq!(sample(&mut data, distance), expected);
        assert_eq!(raw(&data, "DistanceToClosest"), f64::from(distance));
        assert_eq!(
            raw(&data, "ReceivedValue"),
            if expected == 0 {
                0.
            } else {
                f64::from(distance)
            }
        );
    }
    data.insert("MinRange".into(), Tag::Int(64));
    assert_eq!(sample(&mut data, 64), 15);
    assert_eq!(sample(&mut data, 65), 0);
    assert_eq!(sample(&mut data, 333), 0);
    assert_eq!(raw(&data, "DistanceToClosest"), 256.);
}

#[test]
fn nearest_active_transmitter_is_distinct_from_the_winning_transmitter() {
    let mut data = new_data(MODULATING);
    let sources = [([36, 0, 0], 15), ([1, 0, 0], 0), ([3, 0, 0], 2)];
    assert_eq!(evaluate(MODULATING, &mut data, CENTER, EAST, sources), 8);
    assert_eq!(raw(&data, "ReceivedValue"), 36.);
    assert_eq!(raw(&data, "DistanceToClosest"), 3.);
    assert_eq!(evaluate(MODULATING, &mut data, CENTER, EAST, []), 0);
    assert_eq!(raw(&data, "DistanceToClosest"), 256.);
}

#[test]
fn frequency_pairs_distinguish_order_and_both_dye_formats() {
    let mut data = new_data(MODULATING);
    let item = |color| {
        Tag::Compound(Compound::from([
            ("id".into(), Tag::String("minecraft:leather_boots".into())),
            (
                "components".into(),
                Tag::Compound(Compound::from([("minecraft:dyed_color".into(), color)])),
            ),
        ]))
    };
    assert_eq!(frequency(&data, FIRST), (String::new(), -1));
    data.insert(FIRST.into(), item(Tag::Int(0x88ff01)));
    data.insert(
        LAST.into(),
        item(Tag::Compound(Compound::from([(
            "rgb".into(),
            Tag::Int(0x99aa22),
        )]))),
    );
    assert_eq!(
        frequency(&data, FIRST),
        ("minecraft:leather_boots".into(), 0x88ff01)
    );
    assert_eq!(
        frequency(&data, LAST),
        ("minecraft:leather_boots".into(), 0x99aa22)
    );
}
