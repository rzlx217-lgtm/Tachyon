use super::*;

fn put(station: &mut Station, item: &str) {
    let change = station.interact(Some(item), None, || 0.5).unwrap();
    assert!(change.consume && change.output.is_empty());
}

#[test]
fn all_recipes_have_reachable_inputs() {
    assert_eq!(RECIPES.cuts.len(), 106);
    assert_eq!(RECIPES.meals.len(), 28);
    for cut in &RECIPES.cuts {
        for id in &cut.0 {
            let mut b = Station::Board(id.clone());
            let hand = match cut.1.as_str() {
                "knife" => "farmersdelight:iron_knife".into(),
                "shears" => "minecraft:shears".into(),
                name => format!("minecraft:iron_{name}"),
            };
            let change = b.interact(Some(&hand), None, || 0.0).unwrap();
            assert!(change.wear && b.empty());
            assert_eq!(change.output[0].0, cut.2[0].0, "{id}");
        }
    }
    for r in &RECIPES.meals {
        let inputs: Vec<_> = r.0.iter().rev().map(|alts| alts[0].clone()).collect();
        assert_eq!(meal(&inputs).unwrap().1, r.1, "{inputs:?}");
    }
}

#[test]
fn board_requires_the_right_tool_and_rolls_optional_drops() {
    for (roll, n) in [(0.499, 2), (0.5, 1)] {
        let mut b = Station::new("farmersdelight:cutting_board").unwrap();
        put(&mut b, "farmersdelight:wild_cabbages");
        assert!(
            b.interact(Some("minecraft:iron_axe"), None, || 0.0)
                .is_none()
        );
        let got = b
            .interact(Some("farmersdelight:flint_knife"), None, || roll)
            .unwrap();
        assert_eq!(got.output.len(), n);
        assert_eq!(
            got.output[0],
            Stack("farmersdelight:cabbage_seeds".into(), 1)
        );
        assert!(b.empty());
    }
}

#[test]
fn soup_reuses_neither_a_slot_nor_a_bowl_and_survives_a_reload() {
    let mut p = Station::new("farmersdelight:cooking_pot").unwrap();
    for item in [
        "minecraft:milk_bucket",
        "farmersdelight:onion",
        "minecraft:bread",
    ] {
        put(&mut p, item)
    }
    for _ in 0..240 {
        assert!(p.tick(true).is_none())
    }
    put(&mut p, "farmersdelight:onion");
    for _ in 0..100 {
        assert!(p.tick(true).is_none())
    }
    let bytes = serde_json::to_vec(&p).unwrap();
    let mut restored: Station = serde_json::from_slice(&bytes).unwrap();
    for _ in 0..99 {
        assert!(restored.tick(true).is_none())
    }
    assert_eq!(
        restored.tick(true).unwrap().output,
        [Stack("minecraft:bucket".into(), 1)]
    );
    assert!(restored.interact(None, None, || 0.0).is_none());
    assert!(
        restored
            .interact(Some("minecraft:glass_bottle"), None, || 0.0)
            .is_none()
    );
    let take = restored
        .interact(Some("minecraft:bowl"), None, || 0.0)
        .unwrap();
    assert!(take.consume);
    assert_eq!(take.output, [Stack("farmersdelight:onion_soup".into(), 1)]);
    assert!(restored.empty());
}

#[test]
fn overlap_and_repeated_ingredients() {
    let alts = vec![vec!["a".into(), "b".into()], vec!["a".into()]];
    assert!(matches(&["a".into(), "b".into()], &alts, 0));
    assert!(!matches(&["b".into(), "b".into()], &alts, 0));
    let mut p = Station::new("farmersdelight:cooking_pot").unwrap();
    for s in [
        "farmersdelight:onion",
        "farmersdelight:wheat_dough",
        "minecraft:chicken",
        "farmersdelight:cabbage",
    ] {
        put(&mut p, s)
    }
    for _ in 0..200 {
        p.tick(true);
    }
    for _ in 0..2 {
        assert_eq!(
            p.interact(None, None, || 0.0).unwrap().output,
            [Stack("farmersdelight:dumplings".into(), 1)]
        );
    }
    assert!(p.empty());
}

#[test]
fn stove_and_skillet_cook_only_when_hot() {
    for (name, slots, ticks) in [("stove", 6, 600), ("skillet", 1, 120)] {
        let mut s = Station::new(&format!("farmersdelight:{name}")).unwrap();
        let cook = Some((Stack("farmersdelight:fried_egg".into(), 1), 600));
        for _ in 0..slots {
            assert!(
                s.interact(Some("minecraft:egg"), cook.clone(), || 0.0)
                    .unwrap()
                    .consume
            );
        }
        assert!(s.interact(Some("minecraft:egg"), cook, || 0.0).is_none());
        for _ in 0..600 {
            assert!(s.tick(false).is_none())
        }
        for _ in 1..ticks {
            assert!(s.tick(true).is_none())
        }
        assert_eq!(
            s.tick(true).unwrap().output,
            vec![Stack("farmersdelight:fried_egg".into(), 1); slots]
        );
        assert!(s.empty());
    }
}

#[test]
fn light_water_and_nearby_activators_accelerate_composting() {
    assert!(!compost_advances(1, false, 12, 0.08));
    assert!(compost_advances(1, false, 13, 0.08));
    assert!(!compost_advances(1, false, 15, 0.2));
    assert!(compost_advances(1, true, 15, 0.2));
    assert!(compost_advances(6, false, 15, 0.2));
    assert!(!compost_advances(27, true, 15, 0.8));
}

#[test]
fn serving_sequence_and_pot_progress() {
    assert_eq!(create_recipes().len(), 12);
    let mut pot = Station::new("farmersdelight:cooking_pot").unwrap();
    put(&mut pot, "farmersdelight:rice");
    assert_eq!(pot.status().unwrap().1, 0);
    for _ in 0..1000 {
        pot.tick(true);
    }
    assert_eq!(
        pot.status(),
        Some(("farmersdelight:cooked_rice", 100, Some("minecraft:bowl")))
    );
    let block = "farmersdelight:rice_roll_medley_block";
    assert_eq!(feast(block, 0), None);
    assert_eq!(feast(block, 1), Some(("farmersdelight:cod_roll", false)));
    assert_eq!(
        feast(block, 8),
        Some(("farmersdelight:kelp_roll_slice", false))
    );
}

#[test]
fn rice_grows_a_second_block_only_when_space_is_free() {
    assert_eq!(grow_rice(0, None, true, 3), Some((3, None)));
    assert_eq!(grow_rice(3, None, false, 1), None);
    assert_eq!(grow_rice(3, None, true, 1), Some((3, Some(0))));
    assert_eq!(grow_rice(2, None, true, 4), Some((3, Some(2))));
    assert_eq!(grow_rice(3, Some(1), false, 2), Some((3, Some(3))));
    assert_eq!(grow_rice(3, Some(3), false, 2), None);
}
