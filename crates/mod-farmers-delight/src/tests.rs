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

fn stack(id: &str, count: u32) -> Option<Stack> {
    Some(Stack(id.to_owned(), count))
}

#[test]
fn onion_soup_with_gaps_and_a_bucket_survives_reload() {
    let mut p = Pot::default();
    let mut slots = p.slots();
    slots[0] = stack("farmersdelight:onion", 3);
    slots[2] = stack("minecraft:bread", 1);
    slots[3] = stack("farmersdelight:onion", 1);
    slots[5] = stack("minecraft:milk_bucket", 1);
    slots[7] = stack("minecraft:bowl", 2);
    assert_eq!(p.apply(&p.slots(), slots), Some(0.0));
    for _ in 0..100 {
        assert!(p.tick(true, |_| 64).is_none());
    }
    assert_eq!(p.arrow(), 12);
    let mut p: Pot = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    for _ in 0..99 {
        assert!(p.tick(true, |_| 64).is_none());
    }
    let stale = p.slots();
    let change = p.tick(true, |_| 64).unwrap();
    assert_eq!(change.output, vec![Stack("minecraft:bucket".into(), 1)]);
    assert_eq!(p.apply(&stale, stale.clone()), None);
    let served = p.slots();
    assert_eq!(served[0], stack("farmersdelight:onion", 2));
    assert_eq!(served[7], stack("minecraft:bowl", 1));
    assert_eq!(served[8], stack("farmersdelight:onion_soup", 1));
    assert!(served[1..7].iter().all(Option::is_none));
    let mut picked = served.clone();
    picked[8] = None;
    assert_eq!(p.apply(&served, picked.clone()), Some(1.0));
    assert_eq!(p.apply(&served, picked.clone()), None);
    assert_eq!(p.apply(&picked, picked.clone()), Some(0.0));
}

#[test]
fn legacy_pot_and_locked_slots() {
    let mut p: Pot = serde_json::from_str(
        r#"{"ingredients":["farmersdelight:rice"],"progress":99,"ready":null}"#,
    )
    .unwrap();
    assert_eq!(p.arrow(), 23);
    p.tick(true, |_| 64).unwrap();
    let meal = p.slots();
    assert_eq!(meal[6], stack("farmersdelight:cooked_rice", 1));
    for (i, bad) in [
        (6, None),
        (8, meal[6].clone()),
        (7, stack("minecraft:stone", 1)),
        (0, stack("farmersdelight:rice", 65)),
    ] {
        let mut after = meal.clone();
        after[i] = bad;
        assert_eq!(p.apply(&meal, after), None);
        assert_eq!(p.slots(), meal);
    }
}

#[test]
fn full_output_waits_and_serves_without_heat() {
    let mut p = Pot::default();
    let mut slots = p.slots();
    slots[1] = stack("farmersdelight:rice", 2);
    slots[7] = stack("minecraft:bowl", 2);
    p.apply(&p.slots(), slots).unwrap();
    for _ in 0..300 {
        p.tick(true, |_| 1);
    }
    let full = p.slots();
    assert_eq!(full[6], stack("farmersdelight:cooked_rice", 1));
    assert_eq!(full[7], stack("minecraft:bowl", 1));
    assert_eq!(full[8], full[6]);
    let mut picked = full.clone();
    picked[8] = None;
    assert_eq!(p.apply(&full, picked), Some(0.35));
    p.tick(false, |_| 1).unwrap();
    assert!(p.slots()[6].is_none() && p.slots()[7].is_none());
    assert_eq!(p.slots()[8], full[8]);
}

#[test]
fn every_recipe_cooks_and_serves_in_the_nine_slot_menu() {
    assert_eq!(cooking_recipes().len(), 28);
    for m in cooking_recipes() {
        let mut p = Pot::default();
        let mut slots = p.slots();
        for (i, choice) in m.0.iter().enumerate() {
            slots[5 - i] = stack(&choice[0], 1);
        }
        if let Some(id) = &m.4 {
            slots[7] = stack(id, m.2);
        }
        p.apply(&p.slots(), slots).unwrap();
        for _ in 0..m.3 {
            p.tick(true, |_| 64);
        }
        assert_eq!(p.slots()[8], stack(&m.1, m.2), "{}", m.1);
        assert!(p.slots()[..8].iter().all(Option::is_none));
    }
}

#[test]
fn tomato_stages_and_rope_limit() {
    assert_eq!(tomato_stage(BUD, 2, 1), Some((BUD, 3)));
    assert_eq!(tomato_stage(BUD, 3, 1), Some((VINE, 0)));
    assert_eq!(tomato_stage(BUD, 3, 4), Some((VINE, 3)));
    assert_eq!(tomato_stage(BUD, 6, 0), Some((VINE, 2)));
    assert_eq!(tomato_stage(VINE, 2, 2), Some((VINE, 3)));
    assert_eq!(tomato_stage(HANGING, 0, 1), Some((HANGING, 1)));
    assert_eq!(tomato_stage(ROPE, 0, 3), None);
    assert!(tomato_can_climb(
        ROPE,
        "minecraft:farmland",
        "minecraft:dirt"
    ));
    assert!(tomato_can_climb(ROPE, VINE, "minecraft:farmland"));
    assert!(!tomato_can_climb(ROPE, HANGING, VINE));
    assert!(!tomato_can_climb("minecraft:air", VINE, "minecraft:dirt"));
}

#[test]
fn recipe_book_fills_only_complete_recipes_and_never_charges_an_item_twice() {
    let mut pot = Pot::default();
    let index = cooking_recipes()
        .iter()
        .position(|m| m.1 == "farmersdelight:onion_soup")
        .unwrap();
    let mut inventory = vec![
        stack("minecraft:bread", 1),
        stack("farmersdelight:onion", 1),
        stack("minecraft:milk_bucket", 1),
    ];
    assert!(pot.fill_recipe(index, &inventory).is_none());
    assert_eq!(pot, Pot::default());
    inventory[1] = stack("farmersdelight:onion", 2);
    let mut used = pot.fill_recipe(index, &inventory).unwrap();
    used.sort();
    assert_eq!(used, vec![0, 1, 1, 2]);
    let mut empty = pot.slots();
    empty[1] = None;
    pot.apply(&pot.slots(), empty).unwrap();
    assert_eq!(pot.fill_recipe(index, &inventory), Some(vec![1]));
    assert!(pot.fill_recipe(index, &inventory).is_none());
    assert!(pot.fill_recipe(usize::MAX, &inventory).is_none());
}

#[test]
fn book_matches_all_meals_and_preserves_unrelated_slots() {
    for (i, m) in cooking_recipes().iter().enumerate() {
        let mut p = Pot::default();
        let mut inv = vec![None, stack("minecraft:dirt", 64)];
        inv.extend(m.0.iter().rev().map(|choices| stack(&choices[0], 1)));
        let mut used = p.fill_recipe(i, &inv).unwrap();
        used.sort();
        assert_eq!(used, (2..inv.len()).collect::<Vec<_>>());
        assert_eq!(p.status().unwrap().0, m.1);
        assert!(p.slots()[6..].iter().all(Option::is_none));
    }
}
