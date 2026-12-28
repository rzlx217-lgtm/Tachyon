use super::*;

#[test]
fn bell_pull_stops_at_a_gap_and_includes_exactly_twenty_four_positions() {
    let column = |y| if y == 130 { "minecraft:bell" } else { ROPE };
    assert_eq!(rope_bell(129, column), Some(130));
    assert_eq!(rope_bell(106, column), Some(130));
    assert_eq!(rope_bell(105, column), None);
    for gap in [
        "minecraft:air",
        "quark:rope",
        HANGING,
        "minecraft:iron_chain",
    ] {
        assert_eq!(
            rope_bell(106, |y| if y == 111 { gap } else { column(y) }),
            None
        );
    }
}

#[test]
fn reel_removes_only_the_bottom_of_the_connected_run() {
    assert_eq!(rope_bottom(110, -64, |y| y != 77), 78);
    assert_eq!(rope_bottom(110, -64, |_| false), 110);
    assert_eq!(rope_bottom(-60, -64, |_| true), -64);
}

#[test]
fn safety_net_reflects_only_downward_motion_by_entity_type() {
    assert_eq!(net_rebound(SAFETY_NET, -2.5, true), Some(1.5));
    assert_eq!(net_rebound(SAFETY_NET, -2.5, false), Some(2.0));
    assert_eq!(net_rebound(SAFETY_NET, -0.05, true), Some(0.03));
    assert_eq!(net_rebound(SAFETY_NET, 0.0, true), None);
    assert_eq!(net_rebound(SAFETY_NET, 0.8, false), None);
    assert_eq!(net_rebound("minecraft:slime_block", -2.5, true), None);
}

fn put(station: &mut Station, item: &str) {
    let change = station.interact(Some(item), None, || 0.5).unwrap();
    assert!(change.consume && change.output.is_empty());
}

#[test]
fn placed_feasts_and_pies_report_their_remaining_portions() {
    for pie in [
        "apple_pie",
        "chocolate_pie",
        "pumpkin_pie",
        "sweet_berry_cheesecake",
    ] {
        for (bites, signal) in [("0", 4), ("1", 3), ("3", 1)] {
            assert_eq!(
                super::portion_signal(&format!("farmersdelight:{pie}"), Some(bites), None),
                Some(signal)
            );
        }
    }
    for feast in [
        "roast_chicken_block",
        "stuffed_pumpkin_block",
        "honey_glazed_ham_block",
        "shepherds_pie_block",
        "gleaming_salad_block",
        "rice_roll_medley_block",
    ] {
        for (servings, signal) in [("4", 4), ("1", 1), ("0", 0)] {
            assert_eq!(
                super::portion_signal(&format!("farmersdelight:{feast}"), None, Some(servings)),
                Some(signal)
            );
        }
    }
    assert_eq!(
        super::portion_signal("farmersdelight:rice_roll_medley_block", None, Some("8")),
        Some(8)
    );
    assert_eq!(
        super::portion_signal("minecraft:cake", Some("0"), None),
        None
    );
    assert_eq!(
        super::portion_signal("farmersdelight:pie", Some("0"), None),
        None
    );
}

#[test]
fn feast_servings_follow_the_jar_order_and_container_rules() {
    for (block, item) in [
        ("roast_chicken_block", "farmersdelight:roast_chicken"),
        ("stuffed_pumpkin_block", "farmersdelight:stuffed_pumpkin"),
        ("honey_glazed_ham_block", "farmersdelight:honey_glazed_ham"),
        ("shepherds_pie_block", "farmersdelight:shepherds_pie"),
        ("gleaming_salad_block", "farmersdelight:gleaming_salad"),
    ] {
        assert_eq!(
            super::feast(&format!("farmersdelight:{block}"), 4),
            Some((item, true))
        );
    }
    for (servings, item) in [
        (1, "farmersdelight:cod_roll"),
        (2, "farmersdelight:cod_roll"),
        (3, "farmersdelight:salmon_roll"),
        (5, "farmersdelight:salmon_roll"),
        (6, "farmersdelight:kelp_roll_slice"),
        (8, "farmersdelight:kelp_roll_slice"),
    ] {
        assert_eq!(
            super::feast("farmersdelight:rice_roll_medley_block", servings),
            Some((item, false))
        );
    }
    assert_eq!(super::feast("farmersdelight:roast_chicken_block", 0), None);
}

#[test]
fn all_recipes_have_reachable_inputs() {
    assert_eq!(RECIPES.cuts.len(), 106);
    assert_eq!(RECIPES.meals.len(), 28);
    for cut in &RECIPES.cuts {
        for id in &cut.0 {
            let mut b = Station::new("farmersdelight:cutting_board").unwrap();
            put(&mut b, id);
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
    for (roll, n) in [(0.499, 2), (0.5, 2), (0.501, 1)] {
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
fn cutting_board_keeps_the_remainder_and_rolls_each_unit_with_fortune() {
    let mut board = board::Board::default();
    let raw = "farmersdelight:wild_cabbages";
    assert_eq!(board.insert(raw, 2, Some("sample".into()), 64, false), 2);
    assert_eq!(board.insert(raw, 64, Some("sample".into()), 64, false), 62);
    let mut rolls = [0.99, 0.59, 0.61].into_iter();
    let change = board
        .cut("farmersdelight:iron_knife", 1, || rolls.next().unwrap())
        .unwrap();
    assert_eq!(
        change.output,
        [
            Stack("farmersdelight:cabbage_seeds".into(), 1),
            Stack("minecraft:yellow_dye".into(), 1)
        ]
    );
    assert_eq!(rolls.next(), None);
    let saved = serde_json::to_string(&Station::Board(board)).unwrap();
    let Station::Board(board) = serde_json::from_str(&saved).unwrap() else {
        panic!()
    };
    assert_eq!(board.stored(), Some((raw, 63, Some("sample"))));
    let mut old: Station = serde_json::from_str(r#"{"Board":"minecraft:beef"}"#).unwrap();
    assert_eq!(
        old.interact(None, None, || unreachable!()).unwrap().output,
        [Stack("minecraft:beef".into(), 1)]
    );
    assert!(old.empty());
}

#[test]
fn cutting_board_fortune_bonus_applies_per_level_and_can_be_disabled() {
    let mut board = board::Board::default();
    board.insert("farmersdelight:wild_cabbages", 2, None, 64, false);
    let knife = "farmersdelight:iron_knife";
    // Each dye has base chance 0.5. At level 2, 0.125 per level brings
    // the inclusive threshold to 0.75. The seed always drops.
    let mut rolls = [0.9, 0.75, 0.76].into_iter();
    let boosted = board
        .cut_with_bonus(knife, 2, 0.125, || rolls.next().unwrap())
        .unwrap();
    let seed = Stack("farmersdelight:cabbage_seeds".into(), 1);
    assert_eq!(
        boosted.output,
        [seed.clone(), Stack("minecraft:yellow_dye".into(), 1)]
    );
    let disabled = board.cut_with_bonus(knife, 3, 0.0, || 0.51).unwrap();
    assert_eq!(disabled.output, [seed]);
}

#[test]
fn cutting_board_automation_preserves_partial_stacks_and_empties_the_slot() {
    let mut board = board::Board::default();
    let raw = "minecraft:egg";
    board.insert(raw, 16, Some("named".into()), 16, false);
    assert_eq!(board.extract(0), 0);
    assert_eq!(board.extract(1), 1);
    assert_eq!(board.stored(), Some((raw, 15, Some("named"))));
    assert_eq!(board.signal(16), 14);
    assert_eq!(board.extract(64), 15);
    assert_eq!(board.stored(), None);
    assert_eq!(board.extract(1), 0);
    assert_eq!(board.insert("minecraft:iron_axe", 1, None, 1, true), 1);
    assert_eq!(board.extract(1), 1);
    assert_eq!(board.insert(raw, 2, None, 16, false), 2);
    assert_eq!(board.stored(), Some((raw, 2, None)));
}

#[test]
fn cutting_board_comparator_tracks_cuts_and_stack_limits() {
    let mut board = board::Board::default();
    assert_eq!(board.signal(64), 0);
    assert_eq!(board.insert("minecraft:beef", 32, None, 64, false), 32);
    assert_eq!(board.signal(64), 8);
    board.cut("farmersdelight:iron_knife", 0, || 0.5).unwrap();
    assert_eq!(board.signal(64), 7);
    assert_eq!(board.insert("minecraft:beef", 33, None, 99, false), 33);
    assert_eq!(board.signal(99), 15);

    let mut eggs = board::Board::default();
    eggs.insert("minecraft:egg", 8, None, 16, false);
    assert_eq!(eggs.signal(16), 8);
    let mut tool = board::Board::default();
    tool.insert("minecraft:iron_axe", 1, None, 1, true);
    assert_eq!(tool.signal(1), 15);
}

#[test]
fn cutting_board_carved_tool_survives_reload_and_cannot_be_processed() {
    let mut board = board::Board::default();
    assert_eq!(
        board.insert("minecraft:iron_axe", 1, Some("enchanted".into()), 1, true),
        1
    );
    let saved = serde_json::to_string(&Station::Board(board)).unwrap();
    let Station::Board(mut board) = serde_json::from_str(&saved).unwrap() else {
        panic!()
    };
    assert_eq!(board.insert("minecraft:beef", 1, None, 64, false), 0);
    assert!(
        board
            .cut("minecraft:iron_pickaxe", 0, || unreachable!())
            .is_none()
    );
    assert_eq!(
        board.stored(),
        Some(("minecraft:iron_axe", 1, Some("enchanted")))
    );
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
    assert_eq!(take.experience, 0.0);
    assert!(restored.display().is_empty());
    let Station::Pot(mut pot) = restored else {
        unreachable!()
    };
    assert_eq!(pot.serve_held("minecraft:bowl"), None);
    let rewards = pot.take_rewards();
    assert_eq!(rewards.recipes, ["farmersdelight:cooking/onion_soup"]);
    assert_eq!(rewards.orbs(|| unreachable!()).collect::<Vec<_>>(), [1]);
    assert!(pot.empty());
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
fn stove_cooling_survives_reload_and_stops_at_zero() {
    let mut station = Station::new("farmersdelight:stove").unwrap();
    let result = Stack("minecraft:cooked_cod".into(), 1);
    station
        .interact(Some("minecraft:cod"), Some((result.clone(), 10)), || 0.0)
        .unwrap();
    for _ in 0..7 {
        assert!(station.tick(true).is_none());
    }
    for _ in 0..2 {
        assert!(station.tick(false).is_none());
    }
    let saved = serde_json::to_string(&station).unwrap();
    let mut cooled: Station = serde_json::from_str(&saved).unwrap();
    for _ in 0..6 {
        assert!(cooled.tick(true).is_none());
    }
    assert_eq!(cooled.tick(true).unwrap().output, [result.clone()]);
    for _ in 0..4 {
        assert!(station.tick(false).is_none());
    }
    for _ in 0..9 {
        assert!(station.tick(true).is_none());
    }
    assert_eq!(station.tick(true).unwrap().output, [result]);
}

#[test]
fn stove_controls_pass_through_in_the_wrong_state() {
    use stove::{Action::*, action};
    for (item, shovel, water, on, off) in [
        (
            "minecraft:fire_charge",
            false,
            false,
            None,
            Some(FireCharge),
        ),
        ("minecraft:flint_and_steel", false, false, None, Some(Flint)),
        ("minecraft:iron_shovel", true, false, Some(Shovel), None),
        ("minecraft:water_bucket", false, false, Some(Water), None),
        ("other:water", false, true, Some(Water), None),
        ("minecraft:bucket", false, false, None, None),
    ] {
        assert_eq!(action(true, item, shovel, water), on);
        assert_eq!(action(false, item, shovel, water), off);
    }
}

#[test]
fn stove_only_ejects_for_outlines_crossing_the_grilling_area() {
    use stove::covers_grill;
    assert!(covers_grill([0., 0., 0., 1., 0.5, 1.]));
    assert!(covers_grill([0.4, 0., 0.4, 0.6, 1., 0.6]));
    assert!(!covers_grill([0., 0.5, 0., 1., 1., 1.]));
    assert!(!covers_grill([0., 0., 0., 3. / 16., 1., 1.]));
    assert!(!covers_grill([0., 1. / 16., 0., 1., 1., 1.]));
    assert!(!covers_grill([0., 0., 13. / 16., 1., 1., 1.]));
}

#[test]
fn stove_preserves_slots_and_returns_named_inputs_once_when_covered() {
    let mut s: Station = serde_json::from_str(r#"{"Stove":[{"raw":"minecraft:cod","cooked":["minecraft:cooked_cod",1],"total":600,"progress":599}]}"#).unwrap();
    let Station::Stove(grate) = &mut s else {
        unreachable!()
    };
    assert!(grate.insert(
        "minecraft:beef",
        Some("named".into()),
        Stack("minecraft:cooked_beef".into(), 1),
        600
    ));
    assert!(s.interact(None, None, || 0.).is_none());
    assert_eq!(
        s.tick(true).unwrap().output,
        [Stack("minecraft:cooked_cod".into(), 1)]
    );
    let mut s: Station = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(
        s.display(),
        [("minecraft:air".into(), 0), ("minecraft:beef".into(), 1)]
    );
    let Station::Stove(grate) = &mut s else {
        unreachable!()
    };
    assert!(grate.insert(
        "minecraft:egg",
        None,
        Stack("farmersdelight:fried_egg".into(), 1),
        600
    ));
    assert_eq!(
        grate.drain().collect::<Vec<_>>(),
        [
            ("minecraft:egg".into(), None),
            ("minecraft:beef".into(), Some("named".into()))
        ]
    );
    assert!(s.empty());
    assert!(s.tick(true).is_none());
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
    assert_eq!(grow_rice(0, None, false, true, || 2), Some((3, None)));
    assert_eq!(grow_rice(3, None, false, false, || 0), Some((3, None)));
    assert_eq!(grow_rice(2, None, false, false, || 3), Some((2, None)));
    assert_eq!(grow_rice(3, None, false, true, || 0), Some((3, Some(0))));
    assert_eq!(grow_rice(2, None, false, true, || 3), Some((3, Some(2))));
}

#[test]
fn rice_bonemeal_delegates_to_a_fresh_panicle_roll_unless_ripe() {
    // The stalk roll would advance the panicle if it were reused. The fresh
    // roll gives 2 / 3 = 0, still a successful use of one bone meal.
    let mut rolls = [3, 0].into_iter();
    assert_eq!(
        grow_rice(3, Some(1), false, false, || rolls.next().unwrap()),
        Some((3, Some(1)))
    );
    assert_eq!(grow_rice(3, Some(2), true, false, || 1), Some((3, Some(3))));
    for direct in [false, true] {
        assert_eq!(
            grow_rice(3, Some(3), direct, false, || unreachable!()),
            None
        );
    }
}

#[test]
fn rice_panicle_random_ticks_use_crop_soil_and_neighbour_speed() {
    assert_eq!(
        rice_panicle_tick_bound(0, [None; 9], false, false, false),
        Some(26)
    );
    assert_eq!(
        rice_panicle_tick_bound(2, [None; 9], false, false, false),
        Some(26)
    );
    assert_eq!(
        rice_panicle_tick_bound(3, [None; 9], false, false, false),
        None
    );

    let mut dry_center = [None; 9];
    dry_center[4] = Some(0);
    assert_eq!(
        rice_panicle_tick_bound(1, dry_center, false, false, false),
        Some(13)
    );

    let mut wet_center = [None; 9];
    wet_center[4] = Some(7);
    assert_eq!(
        rice_panicle_tick_bound(1, wet_center, false, false, false),
        Some(7)
    );
    assert_eq!(
        rice_panicle_tick_bound(1, wet_center, true, true, false),
        Some(13)
    );

    assert_eq!(
        rice_panicle_tick_bound(0, [Some(7); 9], false, false, false),
        Some(3)
    );
    assert_eq!(
        rice_panicle_tick_bound(0, [None; 9], false, false, true),
        Some(51)
    );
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
    let old: Pot = serde_json::from_str(
        r#"{"ingredients":[],"progress":0,"ready":["farmersdelight:cooked_rice",2]}"#,
    )
    .unwrap();
    assert_eq!(old.carried_container(), stack("minecraft:bowl", 1));
    assert_eq!(p.arrow(), 23);
    p.tick(true, |_| 64).unwrap();
    let meal = p.slots();
    assert_eq!(meal[6], stack("farmersdelight:cooked_rice", 1));
    for (i, bad) in [
        (6, None),
        (8, meal[6].clone()),
        (7, stack("minecraft:stone", 65)),
        (0, stack("farmersdelight:rice", 65)),
    ] {
        let mut after = meal.clone();
        after[i] = bad;
        assert_eq!(p.apply(&meal, after), None);
        assert_eq!(p.slots(), meal);
    }
}

#[test]
fn pot_automation_respects_faces_and_component_snapshots() {
    let mut pot = Pot::default();
    let rice = Stack("farmersdelight:rice".into(), 2);
    let bowl = Stack("minecraft:bowl".into(), 1);
    assert_eq!(pot.insert(true, &rice, 64, Some("A".into()), |_| false), 2);
    assert_eq!(pot.insert(true, &rice, 64, None, |v| v.is_none()), 2);
    assert_eq!(pot.insert(false, &bowl, 64, None, |_| true), 1);
    assert_eq!(pot.insert(false, &rice, 64, None, |_| true), 0);
    assert_eq!(pot.extract(false, 1, None), None);
    assert_eq!(pot.extract(true, 1, Some("minecraft:bowl")), None);
    let mut pot: Pot = serde_json::from_slice(&serde_json::to_vec(&pot).unwrap()).unwrap();
    assert_eq!(pot.extract(true, 64, None), Some((rice, Some("A".into()))));
    assert_eq!(
        pot.extract(true, 64, None),
        Some((Stack("farmersdelight:rice".into(), 2), None))
    );
    assert_eq!(pot.slots()[7], stack("minecraft:bowl", 1));
}

#[test]
fn pot_capability_uses_absolute_indices_and_never_spills_between_slots() {
    let mut pot = Pot::from_meal(Stack("farmersdelight:cooked_rice".into(), 2)).unwrap();
    let rice = Stack("farmersdelight:rice".into(), 17);
    let bowls = Stack("minecraft:bowl".into(), 1);
    assert_eq!(
        pot.insert_slot(true, 5, &rice, 16, Some("named"), |_| true),
        16
    );
    assert_eq!(pot.slot(0), None);
    assert_eq!(pot.insert_slot(false, 0, &rice, 64, None, |_| true), 0);
    for i in [6, 7, 8, 9, usize::MAX] {
        assert_eq!(pot.insert_slot(true, i, &bowls, 64, None, |_| true), 0);
        assert_eq!(pot.extract_slot(true, i, 1), None);
        assert_eq!(pot.extract_slot(false, i, 1), None);
    }
    assert_eq!(pot.extract_slot(false, 5, 1), None);
    assert_eq!(
        pot.extract_slot(true, 5, 1),
        Some((Stack(rice.0.clone(), 1), Some("named".into())))
    );
    assert_eq!(
        pot.insert_slot(true, 5, &rice, 16, None, |d| d.is_none()),
        0
    );
    assert_eq!(pot.slot(5), stack("farmersdelight:rice", 15).as_ref());
    assert_eq!(pot.insert_slot(false, 7, &bowls, 64, None, |_| true), 1);
    assert_eq!(pot.extract_slot(false, 7, 1), None);
    pot.tick(false, |_| 64);
    assert_eq!(pot.extract_slot(true, 8, 1), None);
    assert_eq!(
        pot.extract_slot(false, 8, 1),
        Some((Stack("farmersdelight:cooked_rice".into(), 1), None))
    );
    assert_eq!(pot.slot(6), stack("farmersdelight:cooked_rice", 1).as_ref());
}

#[test]
fn hopper_serving_does_not_claim_pot_experience() {
    let mut pot = Pot::default();
    assert_eq!(
        pot.insert(
            true,
            &Stack("farmersdelight:rice".into(), 1),
            64,
            None,
            |_| true
        ),
        1
    );
    assert_eq!(
        pot.insert(false, &Stack("minecraft:bowl".into(), 1), 64, None, |_| {
            true
        }),
        1
    );
    for _ in 0..100 {
        pot.tick(true, |_| 64);
    }
    assert_eq!(pot.slots()[6], None);
    assert_eq!(pot.slots()[8], stack("farmersdelight:cooked_rice", 1));
    assert_eq!(
        pot.extract(false, 1, Some("farmersdelight:cooked_rice")),
        Some((Stack("farmersdelight:cooked_rice".into(), 1), None))
    );
    assert_eq!(pot.dismantle().2, 0.35);
}

#[test]
fn pot_claims_group_recipes_after_hopper_and_hand_serving_across_reload() {
    let mut p = Pot::default();
    let mut s = p.slots();
    s[0] = stack("farmersdelight:rice", 2);
    s[7] = stack("minecraft:bowl", 1);
    p.apply(&p.slots(), s).unwrap();
    for _ in 0..200 {
        p.tick(true, |_| 16);
    }
    assert_eq!(
        p.extract(false, 1, None).unwrap().0,
        Stack("farmersdelight:cooked_rice".into(), 1)
    );
    assert_eq!(
        p.serve_held("minecraft:bowl"),
        stack("farmersdelight:cooked_rice", 1)
    );
    assert!(!p.empty());
    let mut p: Pot = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    let mut s = p.slots();
    s[0] = stack("farmersdelight:tomato", 1);
    s[1] = stack("farmersdelight:tomato", 1);
    s[7] = stack("minecraft:bowl", 1);
    p.apply(&p.slots(), s).unwrap();
    for _ in 0..100 {
        p.tick(true, |_| 16);
    }
    let mut after = p.slots();
    assert_eq!(after[8].take(), stack("farmersdelight:tomato_sauce", 1));
    let rewards = p
        .apply_inventory(&p.slots(), after, Default::default())
        .unwrap();
    assert_eq!(
        rewards.recipes,
        [
            "farmersdelight:cooking/cooked_rice",
            "farmersdelight:cooking/tomato_sauce"
        ]
    );
    // Two separate draws for 2 * 0.35 and 1 * 0.35. A combined 1.05
    // could never pay two points at a 0.3 draw.
    let mut rolls = [0.3, 0.3].into_iter();
    assert_eq!(
        rewards.orbs(|| rolls.next().unwrap()).collect::<Vec<_>>(),
        [1, 1]
    );
    assert!(rolls.next().is_none());
    assert!(p.empty());
    assert_eq!(p.dismantle().2, 0.0);
}

#[test]
fn pot_keeps_legacy_xp_without_inventing_recipe_unlocks() {
    let mut p: Pot =
        serde_json::from_str(r#"{"inputs":[],"progress":0,"experience":0.25,"served_xp":1.75}"#)
            .unwrap();
    let rewards = p.take_rewards();
    assert!(rewards.recipes.is_empty());
    assert_eq!(
        rewards
            .orbs(|| panic!("whole XP needs no roll"))
            .collect::<Vec<_>>(),
        [2]
    );
    assert!(p.empty());
}

#[test]
fn pot_signal_uses_all_nine_slots_and_the_stored_meal_limit() {
    let mut pot = Pot::default();
    assert_eq!(pot.signal(|_, _| 64), 0);
    let eggs = Stack("minecraft:egg".into(), 24);
    assert_eq!(pot.insert(true, &eggs, 16, None, |_| true), 24);
    assert_eq!(pot.signal(|_, _| 16), 3);
    assert_eq!(
        pot.extract(true, 16, None),
        Some((Stack("minecraft:egg".into(), 16), None))
    );
    assert_eq!(pot.signal(|_, _| 16), 1);
    let meal = Pot::from_meal(Stack("farmersdelight:cooked_rice".into(), 32)).unwrap();
    assert_eq!(meal.signal(|_, _| 16), 4);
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
    // Both batches were cooked before the first result click, even though
    // the second portion is still in the internal meal slot.
    assert_eq!(p.apply(&full, picked), Some(0.7));
    p.tick(false, |_| 1).unwrap();
    assert!(p.slots()[6].is_none() && p.slots()[7].is_none());
    assert_eq!(p.slots()[8], full[8]);
    let mut taken = p.slots();
    taken[8] = None;
    assert_eq!(p.apply(&p.slots(), taken), Some(0.0));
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
    for vine in [VINE, HANGING] {
        assert_eq!(tomato_stage(vine, 2, 1), Some((vine, 3)));
        assert_eq!(tomato_stage(vine, 2, 2), None);
        assert_eq!(tomato_stage(vine, 3, 1), None);
    }
    assert_eq!(tomato_stage(HANGING, 0, 1), Some((HANGING, 1)));
    assert_eq!(tomato_stage(ROPE, 0, 3), None);
    assert!(tomato_can_climb(
        ROPE,
        VINE,
        "minecraft:farmland",
        "minecraft:dirt"
    ));
    for source in ["farmersdelight", "quark", "supplementaries"] {
        let id = format!("{source}:rope");
        assert_eq!(rope_source(&id), Some(source));
        assert!(tomato_can_climb(&id, HANGING, VINE, "minecraft:farmland"));
        assert!(tomato_can_climb(&id, HANGING, HANGING, VINE));
        assert!(!tomato_can_climb(&id, HANGING, HANGING, HANGING));
    }
    assert!(!tomato_can_climb(
        "other:rope",
        HANGING,
        VINE,
        "minecraft:farmland"
    ));
    assert!(!tomato_can_climb(
        "minecraft:air",
        HANGING,
        VINE,
        "minecraft:dirt"
    ));
    assert!(tomato_can_bonemeal(BUD, 7, [("minecraft:air", 0); 2]));
    assert!(tomato_can_bonemeal(VINE, 2, [("minecraft:air", 0); 2]));
    assert!(!tomato_can_bonemeal(VINE, 3, [("minecraft:air", 0); 2]));
    assert!(tomato_can_bonemeal(
        VINE,
        3,
        [(ROPE, 0), ("minecraft:air", 0)]
    ));
    assert!(tomato_can_bonemeal(
        VINE,
        3,
        [(HANGING, 3), ("supplementaries:rope", 0)]
    ));
    assert!(tomato_can_bonemeal(
        VINE,
        3,
        [(HANGING, 2), ("minecraft:air", 0)]
    ));
    assert!(!tomato_can_bonemeal(VINE, 3, [(HANGING, 3), (HANGING, 3)]));
    assert!(tomato_can_bonemeal(HANGING, 3, [(HANGING, 3), (ROPE, 0)]));
    assert!(!tomato_can_climb(ROPE, HANGING, HANGING, HANGING));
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

#[test]
fn held_skillet_timing_and_flip_are_tick_based() {
    assert_eq!(skillet_ticks(600, 0), 120);
    assert_eq!(skillet_ticks(600, 1), 80);
    assert_eq!(skillet_ticks(600, 2), 60);
    assert_eq!(skillet_ticks(0, 0), 120);
    assert_eq!(skillet_ticks(40, 5), 40);
    assert_eq!(flip_progress(-1, 0.5), 0.);
    assert_eq!(flip_progress(0, 0.), 0.);
    assert_eq!(flip_progress(4, 0.5), 0.375);
    assert_eq!(flip_progress(6, 0.), 0.5);
    assert_eq!(flip_progress(12, 0.), 1.);
    assert_eq!(flip_progress(13, 0.), 1.);
}

#[test]
fn remote_work_tracks_cooking_and_rejects_invalid_packets() {
    let mut pan = Station::new("farmersdelight:skillet").unwrap();
    assert_eq!(pan.work_status(), None);
    pan.interact(
        Some("minecraft:beef"),
        Some((Stack("minecraft:cooked_beef".into(), 1), 600)),
        || 0.,
    )
    .unwrap();
    for _ in 0..60 {
        pan.tick(true);
    }
    let wire = pan.work_status().unwrap();
    assert_eq!(
        kitchen_status(&wire),
        Some(("minecraft:cooked_beef", 50, None))
    );
    assert_eq!(
        kitchen_status("farmersdelight:soup|100|minecraft:bowl"),
        Some(("farmersdelight:soup", 100, Some("minecraft:bowl")))
    );
    for s in [
        "",
        "minecraft:a|101|",
        "a:b|2|x:y|",
        "a:|12|",
        "x:y|NaN|",
        "x:y|0|\n",
    ] {
        assert!(kitchen_status(s).is_none());
    }
    assert!(kitchen_status(&format!("a:{}|1|", "b".repeat(255))).is_none());
}

#[test]
fn wild_crop_layers_preserve_soil_water_and_spread() {
    let overlay: serde_json::Value = serde_json::from_str(include_str!("overlay.json")).unwrap();
    let data = &overlay["patches"];
    let layers = |name: &str| {
        data[format!("data/farmersdelight/worldgen/feature/patch_{name}.json")]["features"]
            .as_array()
            .unwrap()
    };
    for (name, soil) in [
        ("wild_cabbages", "minecraft:sand"),
        ("wild_beetroots", "minecraft:sand"),
        ("wild_carrots", "minecraft:dirt"),
        ("wild_onions", "minecraft:dirt"),
        ("wild_potatoes", "minecraft:dirt"),
        ("wild_tomatoes", "farmersdelight:terrain"),
    ] {
        let patch = layers(name);
        let main = &patch[patch.len() - 2];
        let placement = &main["placement"];
        assert_eq!(placement[0]["count"], 64);
        assert_eq!(placement[1]["x"]["max"], 4);
        assert_eq!(placement[1]["y"]["max"], 3);
        assert_eq!(placement[2]["predicate"]["predicates"][1]["tag"], soil);
        assert_eq!(patch.last().unwrap()["placement"][1]["z"]["max"], 6);
    }
    assert_eq!(
        layers("wild_carrots")[0]["feature"]["to_place"]["id"],
        "minecraft:coarse_dirt"
    );
    let rice = &layers("wild_rice")[0];
    assert_eq!(rice["placement"][0]["count"], 96);
    let checks = &rice["placement"][2]["predicate"]["predicates"];
    assert_eq!(checks[0]["blocks"], "minecraft:water");
    assert_eq!(checks[1]["offset"], serde_json::json!([0, 1, 0]));
    let halves = &rice["feature"]["features"];
    assert_eq!(
        halves[0]["feature"]["to_place"]["properties"]["waterlogged"],
        "true"
    );
    assert_eq!(
        halves[1]["feature"]["to_place"]["properties"]["half"],
        "upper"
    );
    assert_eq!(halves[1]["placement"][0]["y"], 1);
    assert_eq!(
        layers("red_mushroom_colony")[0]["feature"]["to_place"]["entries"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn optional_integrations_use_the_players_jar() {
    let overlay: serde_json::Value = serde_json::from_str(include_str!("overlay.json")).unwrap();
    let files: Vec<_> = overlay["copy"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    let create_tags = [
        "data/create/tags/block/brittle.json",
        "data/create/tags/block/fan_transparent.json",
        "data/create/tags/block/passive_boiler_heaters.json",
        "data/create/tags/item/upright_on_belt.json",
        "data/createaddition/tags/item/plants.json",
        "data/createaddition/tags/item/plant_foods.json",
    ];
    let aliases = overlay["aliases"].as_object().unwrap();
    for tag in create_tags {
        let (file, _) = aliases.iter().find(|(_, source)| *source == tag).unwrap();
        assert_eq!(companion_tag(file).as_deref(), Some(tag));
    }
    assert_eq!(
        companion_tag("data/farmersdelight/tags/block/create/other.json"),
        None
    );
    assert!(files.contains(&"data/c/tags/block/ropes.json"));
    assert_eq!(
        files
            .iter()
            .filter(|p| p.contains("/integration/immersiveengineering/"))
            .count(),
        16
    );
}

#[test]
fn only_the_three_vanilla_soups_receive_nourishment() {
    for item in ["minecraft:mushroom_stew", "minecraft:beetroot_soup"] {
        assert_eq!(vanilla_soup(item), Some((3600, None)));
    }
    assert_eq!(
        vanilla_soup("minecraft:rabbit_stew"),
        Some((6000, Some((14, 21.0))))
    );
    assert_eq!(vanilla_soup("minecraft:suspicious_stew"), None);
    assert_eq!(vanilla_soup("other:rabbit_stew"), None);
}

#[test]
fn wild_plant_templates_support_their_patch_soil() {
    let overlay: serde_json::Value = serde_json::from_str(include_str!("overlay.json")).unwrap();
    let blocks = &overlay["patches"];
    for name in [
        "wild_cabbages",
        "wild_beetroots",
        "wild_tomatoes",
        "sandy_shrub",
    ] {
        let block = &blocks[format!("data/farmersdelight/horizon/block/{name}.json")];
        assert_eq!(block["template"], "minecraft:dead_bush");
    }
    for color in ["red", "brown"] {
        let block =
            &blocks[format!("data/farmersdelight/horizon/block/{color}_mushroom_colony.json")];
        assert_eq!(block["template"], format!("minecraft:{color}_mushroom"));
        assert_eq!(block["default_state"]["age"], "0");
        assert_eq!(
            block["state_properties"]["age"]["values"],
            serde_json::json!(["0", "1", "2", "3"])
        );
    }
}

#[test]
fn meal_survives_transport_without_duplicate_loose_drops() {
    let mut p = Pot::default();
    let mut slots = p.slots();
    slots[1] = stack("farmersdelight:rice", 64);
    slots[7] = stack("minecraft:bowl", 2);
    p.apply(&p.slots(), slots).unwrap();
    for _ in 0..6400 {
        p.tick(true, |_| 1);
    }
    let carried_container = p.carried_container();
    assert_eq!(carried_container, stack("minecraft:bowl", 1));
    let (meal, loose, xp) = p.dismantle();
    assert_eq!(meal, stack("farmersdelight:cooked_rice", 63));
    assert_eq!(
        loose,
        [
            Stack("minecraft:bowl".into(), 1),
            Stack("farmersdelight:cooked_rice".into(), 1)
        ]
    );
    assert!((xp - 22.4).abs() < 0.001);
    let mut pot = Pot::from_meal_with_container(meal.unwrap(), carried_container).unwrap();
    assert_eq!(
        pot.carried_container(),
        Some(Stack("minecraft:bowl".into(), 1))
    );
    assert_eq!(
        Pot::from_meal_with_container(
            Stack("farmersdelight:cooked_rice".into(), 1),
            Some(Stack("minecraft:glass_bottle".into(), 1)),
        ),
        None
    );
    assert_eq!(pot.serve_held("minecraft:glass_bottle"), None);
    for _ in 0..63 {
        assert_eq!(
            pot.serve_held("minecraft:bowl"),
            stack("farmersdelight:cooked_rice", 1)
        );
    }
    assert_eq!(pot.serve_held("minecraft:bowl"), None);
    assert!(pot.empty());
    assert_eq!(pot.carried_container(), None);
    for (id, count) in [
        ("minecraft:diamond", 1),
        ("farmersdelight:cooked_rice", 65),
        ("farmersdelight:cooked_rice", 0),
    ] {
        assert!(Pot::from_meal(Stack(id.into(), count)).is_none());
    }
}

#[test]
fn cooking_book_tracks_each_player_and_filters_by_available_units() {
    use std::collections::BTreeSet;
    let mut known = BTreeSet::new();
    let rice = "farmersdelight:rice";
    let id = "farmersdelight:cooking/cooked_rice";
    let i = recipe_ids().iter().position(|v| v == id).unwrap();
    assert_eq!(known_meals(&known, false), 0);
    assert_ne!(discovered_recipes([rice].into_iter()) & (1 << i), 0);
    known.insert(id.to_owned());
    assert_eq!(known_meals(&known, false), 1 << i);
    assert_eq!(known_meals(&known, true).count_ones(), 28);
    let mut pot = Pot::default();
    assert!(!pot.can_prepare(i, &[]));
    let items = [stack(rice, 1)];
    assert!(pot.can_prepare(i, &items));
    assert_eq!(pot, Pot::default());
    pot.fill_recipe(i, &items).unwrap();
    assert!(pot.can_prepare(i, &[]));
    assert!(!pot.can_prepare(28, &items));
}

#[test]
fn backstabbing_requires_a_rear_hit_and_counts_vertical_separation() {
    let hit = |level, origin| backstab(level, origin, [0.; 3], [0., 0., 1.]);
    for (level, boost) in [(0, 1.0), (1, 1.4), (2, 1.6), (3, 1.8)] {
        assert!((hit(level, [0., 0., -2.]) - boost).abs() < 1e-6);
        for pos in [[0.; 3], [0., 0., 1.], [2., 0., 0.], [0., 3., -1.]] {
            assert_eq!(hit(level, pos), 1.0);
        }
    }
    assert_eq!(backstab(3, [0., 0., -1.], [0.; 3], [0., 0., 0.5]), 1.0);
}

#[test]
fn animal_feed_checks_taming_and_target_before_granting_bonuses() {
    let dog = "farmersdelight:dog_food";
    let horse = "farmersdelight:horse_feed";
    assert_eq!(
        animal_feed(dog, "minecraft:wolf", true).unwrap(),
        [
            ("minecraft:speed", 0),
            ("minecraft:strength", 0),
            ("minecraft:resistance", 0)
        ]
    );
    for target in [
        "horse",
        "skeleton_horse",
        "zombie_horse",
        "donkey",
        "mule",
        "llama",
    ] {
        let id = format!("minecraft:{target}");
        assert_eq!(
            animal_feed(horse, &id, true).unwrap(),
            [("minecraft:speed", 1), ("minecraft:jump_boost", 0)]
        );
        assert!(animal_feed(horse, &id, false).is_none());
        assert!(animal_feed(dog, &id, true).is_none());
    }
    assert!(animal_feed(dog, "minecraft:wolf", false).is_none());
    assert!(animal_feed(horse, "minecraft:trader_llama", true).is_none());
    assert!(animal_feed(horse, "minecraft:wolf", true).is_none());
}

#[test]
fn cooking_advancements_cover_all_meals() {
    assert_eq!(RECIPES.unlocks.len(), cooking_recipes().len());
    assert_eq!(discovered_recipes(["minecraft:stone"].into_iter()), 0);
    for (i, choices) in RECIPES.unlocks.iter().enumerate() {
        assert!(!choices.is_empty());
        for id in choices {
            assert_ne!(
                discovered_recipes(std::iter::once(id.as_str())) & (1 << i),
                0
            );
        }
    }
}

#[test]
fn skillet_attack_uses_charge_before_reset() {
    assert_eq!(
        skillet_hit(0.8, 0.75),
        ("farmersdelight:item.skillet.attack.weak", 0.8, 0.9)
    );
    let (sound, volume, pitch) = skillet_hit(0.81, 0.5);
    assert_eq!(
        (sound, volume, pitch),
        ("farmersdelight:item.skillet.attack.strong", 1.0, 1.0)
    );
}

#[test]
fn advancement_catalog_preserves_recipe_rewards_and_main_tree() {
    let overlay: serde_json::Value = serde_json::from_str(include_str!("overlay.json")).unwrap();
    let patches = overlay["patches"].as_object().unwrap();
    let main = "data/farmersdelight/advancement/main/";
    let count = overlay["copy"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v.as_str().unwrap().starts_with(main))
        .count();
    assert_eq!(
        count + patches.keys().filter(|k| k.starts_with(main)).count(),
        21
    );
    let mut rewards = std::collections::BTreeSet::new();
    for (path, entry) in patches {
        if !path.starts_with("data/farmersdelight/advancement/recipes/") {
            continue;
        }
        let recipe = entry["rewards"]["recipes"][0].as_str().unwrap();
        let unlocked = entry["criteria"]
            .as_object()
            .unwrap()
            .values()
            .find(|c| c["trigger"] == "minecraft:recipe_unlocked")
            .unwrap();
        assert_eq!(unlocked["conditions"]["recipes"], recipe);
        assert!(rewards.insert(recipe));
    }
    assert_eq!(rewards.len(), 197);
    // VanillaCrateEnabledCondition defaults to true. The recipe and its
    // unlock must both load without the NeoForge condition codec.
    for crop in ["beetroot", "carrot", "potato"] {
        let name = format!("{crop}_crate");
        for folder in ["recipe", "advancement/recipes/building_blocks"] {
            let path = format!("data/farmersdelight/{folder}/{name}.json");
            assert!(
                !patches[&path]
                    .as_object()
                    .unwrap()
                    .contains_key("neoforge:conditions")
            );
        }
        assert!(rewards.contains(format!("farmersdelight:{name}").as_str()));
    }
    assert!(
        recipe_ids()
            .iter()
            .all(|key| rewards.contains(key.as_str()))
    );
}

#[test]
fn server_predicates_keep_block_states_and_projectile_constraints() {
    let overlay: serde_json::Value = serde_json::from_str(include_str!("overlay.json")).unwrap();
    let mut placements = 0;
    let mut harvest = 0;
    let mut hit = 0;
    for (path, entry) in overlay["patches"].as_object().unwrap() {
        if !path.starts_with("data/farmersdelight/advancement/main/") {
            continue;
        }
        for criterion in entry["criteria"].as_object().unwrap().values() {
            let conditions = &criterion["conditions"];
            match criterion["trigger"].as_str().unwrap() {
                "minecraft:placed_block" => {
                    assert_eq!(conditions["location"]["type"], "minecraft:match_block");
                    assert!(conditions["location"]["blocks"].is_string());
                    placements += 1;
                }
                "minecraft:default_block_use" => {
                    let loc = &conditions["location"];
                    assert_eq!(loc["type"], "minecraft:match_block");
                    assert_eq!(loc["blocks"], "farmersdelight:tomatoes_on_rope");
                    assert_eq!(loc["state"]["age"], "0");
                    harvest += 1;
                }
                "minecraft:player_hurt_entity" => {
                    let damage = &conditions["damage"]["type"];
                    assert_eq!(
                        damage["direct_entity"]["minecraft:entity_type"],
                        "farmersdelight:rotten_tomato"
                    );
                    assert_eq!(damage["tags"][0]["id"], "#minecraft:is_projectile");
                    assert_eq!(
                        conditions["entity"]["predicate"]["minecraft:entity_type"],
                        "#minecraft:raiders"
                    );
                    hit += 1;
                }
                _ => {}
            }
        }
    }
    assert_eq!((placements, harvest, hit), (31, 1, 1));
}

#[test]
fn placed_skillet_keeps_tool_and_cooks_one_unit_per_cycle_after_reload() {
    let mut pan = Skillet::default();
    pan.tool = Some("named pan".into());
    let beef = Stack("minecraft:beef".into(), 3);
    let steak = Stack("minecraft:cooked_beef".into(), 1);
    assert!(!pan.insert(Stack(beef.0.clone(), 0), None, steak.clone(), 600, 1));
    assert!(pan.insert(
        beef.clone(),
        Some("named beef".into()),
        steak.clone(),
        600,
        1
    ));
    assert!(!pan.insert(beef, None, steak.clone(), 600, 1));
    let mut station = Station::Skillet(pan);
    for _ in 0..40 {
        assert!(station.tick(true).is_none());
    }
    assert!(station.tick(false).is_none());
    let mut station: Station =
        serde_json::from_str(&serde_json::to_string(&station).unwrap()).unwrap();
    for _ in 0..41 {
        assert!(station.tick(true).is_none());
    }
    assert_eq!(station.tick(true).unwrap().output, vec![steak.clone()]);
    assert_eq!(station.display(), vec![("minecraft:beef".into(), 2)]);
    assert_eq!(station.status().unwrap().1, 0);
    for _ in 0..79 {
        assert!(station.tick(true).is_none());
    }
    assert_eq!(station.tick(true).unwrap().output, vec![steak]);
    let Station::Skillet(pan) = &mut station else {
        panic!()
    };
    assert_eq!(
        pan.take(),
        Some((Stack("minecraft:beef".into(), 1), Some("named beef".into())))
    );
    assert_eq!(pan.take(), None);
    assert_eq!(pan.tool.as_deref(), Some("named pan"));
    assert!(!station.empty());
    assert!(station.tick(true).is_none());
}

#[test]
fn legacy_skillet_finishes_its_single_ingredient_once() {
    let mut pan: Station = serde_json::from_str(r#"{"Skillet":[{"raw":"minecraft:cod","cooked":["minecraft:cooked_cod",1],"total":120,"progress":119}]}"#).unwrap();
    assert_eq!(
        pan.tick(true).unwrap().output,
        vec![Stack("minecraft:cooked_cod".into(), 1)]
    );
    assert!(pan.empty());
    assert!(pan.tick(true).is_none());
}
