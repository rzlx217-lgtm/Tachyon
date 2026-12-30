//! Server-side stroke of a Slice & Dice slicer. The host owns the actual
//! item stacks and passes only plain stacks it can commit atomically.
use super::{Product, Slicer, valid_id};
use crate::machines::Recipes;

pub(super) const CONTACT: u16 = 120;
const END: u16 = 240;
const MAX_STEP: u16 = 60;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SlicerBlock {
    ticks: Option<u16>,
}

/// The active kinetic network supplies RPM and the speed requirement check.
/// Both switches follow the `[slicer]` section of sliceanddice-common.toml.
#[derive(Debug, Clone, Copy)]
pub struct SlicerDrive {
    pub rpm: f32,
    pub speed_requirement_met: bool,
    pub ignore_rotation: bool,
    pub consume_tool_durability: bool,
}

/// Borrow the live mounted tool, input and output on every tick. A zero
/// count or zero remaining uses tells the host to remove the empty stack.
pub struct SlicerInventory<'a> {
    pub tool_id: &'a str,
    pub remaining_uses: &'a mut u32,
    pub input: &'a mut Product,
    pub outputs: &'a mut Vec<Option<Product>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SlicerTick {
    Idle,
    Moving,
    Cut,
    Blocked(String),
    Finished,
}

impl SlicerBlock {
    /// Save alongside the host's inventories. A value above contact means the
    /// stroke has already been paid for and must not produce a second cut.
    pub fn progress(self) -> Option<u16> {
        self.ticks
    }

    pub fn restore(ticks: Option<u16>) -> Result<Self, String> {
        if ticks.is_some_and(|value| value > END + MAX_STEP) {
            return Err("invalid slicer stroke".into());
        }
        Ok(Self { ticks })
    }

    /// Tick a held stack at a `sliceanddice:slicer`. Resolve the active cut
    /// again at contact, including after a tool swap, chunk load or pack reload.
    pub fn tick(
        &mut self,
        recipes: &Recipes,
        drive: SlicerDrive,
        inventory: SlicerInventory<'_>,
        item_tag: impl Fn(&str, &str) -> bool,
        stack_limit: impl Fn(&str) -> u32,
        draw: impl FnMut() -> f32,
    ) -> SlicerTick {
        self.tick_into(
            recipes,
            drive,
            inventory,
            item_tag,
            |slots, item| super::insert(slots, item, stack_limit(&item.id)),
            draw,
        )
    }

    pub(super) fn tick_into(
        &mut self,
        recipes: &Recipes,
        drive: SlicerDrive,
        inventory: SlicerInventory<'_>,
        item_tag: impl Fn(&str, &str) -> bool,
        place: impl Fn(&mut [Option<Product>], &Product) -> Result<(), String>,
        draw: impl FnMut() -> f32,
    ) -> SlicerTick {
        let rpm = drive.rpm;
        if !rpm.is_finite()
            || rpm == 0.0
            || !drive.speed_requirement_met
            || (!drive.ignore_rotation && rpm > 0.0)
        {
            return SlicerTick::Idle;
        }
        let before = self.ticks.unwrap_or(0);
        if before > END {
            self.ticks = None;
            return SlicerTick::Finished;
        }
        let step = (1.0 + (rpm.abs() / 512.0).min(1.0) * f32::from(MAX_STEP - 1)) as u16;
        let next = if before < CONTACT {
            (before + step).min(CONTACT)
        } else {
            before + step
        };
        // The upstroke must return even after the last item or the last tool use.
        if before > CONTACT {
            self.ticks = Some(next);
            return SlicerTick::Moving;
        }
        let SlicerInventory {
            tool_id,
            remaining_uses,
            input,
            outputs,
        } = inventory;
        let cut = if (1..=64).contains(&input.count) && *remaining_uses != 0 && valid_id(tool_id) {
            recipes.find_cut_with_tags(&input.id, tool_id, &item_tag)
        } else {
            None
        };
        let Some(cut) = cut else {
            self.ticks = None;
            return SlicerTick::Idle;
        };
        if before < CONTACT {
            self.ticks = Some(next);
            return SlicerTick::Moving;
        }
        let mut machine = Slicer {
            input: input.clone(),
            tool_tag: cut.tool_tag().to_owned(),
            durability: *remaining_uses,
            outputs: std::mem::take(outputs),
        };
        let result = machine.complete_into(cut, rpm, item_tag, place, draw);
        *outputs = machine.outputs;
        if let Err(error) = result {
            return SlicerTick::Blocked(error);
        }
        input.count = machine.input.count;
        if drive.consume_tool_durability {
            *remaining_uses = machine.durability;
        }
        self.ticks = Some(next);
        SlicerTick::Cut
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slicer::{DepotData, DepotGap, SlicerData, SlicerRegistry};
    use serde_json::json;

    fn recipes(createfood: bool) -> Recipes {
        let cut = br#"{"type":"farmersdelight:cutting","ingredients":[{"tag":"c:foods/dough"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"test:base","count":2},"chance":0.5}]}"#;
        let overlay = String::from_utf8(cut.to_vec())
            .unwrap()
            .replace("test:base", "createfood:slice");
        let files = [
            (
                "recipe/farmersdelight:cutting/tag_dough".to_owned(),
                vec![cut.to_vec()],
            ),
            (
                "recipe/createfood:tachyon/farmersdelight/cutting/tag_dough".to_owned(),
                vec![overlay.into_bytes()],
            ),
        ];
        let (recipes, errors) =
            Recipes::from_resolved_files(&files, |id| createfood || id != "createfood");
        assert!(errors.is_empty());
        recipes
    }

    fn tags(tag: &str, id: &str) -> bool {
        matches!(
            (tag, id),
            ("c:foods/dough", "test:dough") | ("c:tools/knife", "test:knife")
        )
    }

    fn drive(rpm: f32) -> SlicerDrive {
        SlicerDrive {
            rpm,
            speed_requirement_met: true,
            ignore_rotation: false,
            consume_tool_durability: true,
        }
    }

    #[test]
    fn native_depot_restores_tool_at_contact_and_never_repeats_a_committed_cut() {
        let recipes = recipes(true);
        let mut slots = std::array::from_fn(|_| None);
        slots[0] = Some(Product {
            id: "test:dough".into(),
            count: 2,
        });
        let registry = SlicerRegistry {
            max_damage: &|_| Some(15),
            item_tag: &tags,
            stack_limit: &|_| 64,
        };
        let mut advance = |progress, tool| {
            let mut head = SlicerData::for_native_depot(progress, tool).unwrap();
            let mut settings = drive(-256.0);
            settings.consume_tool_durability = false;
            let result = head
                .tick_depot(&recipes, settings, &mut slots, &registry, || 0.0)
                .unwrap();
            (head.progress(), result)
        };
        assert_eq!(advance(Some(120), None), (None, SlicerTick::Idle));
        let (progress, result) = advance(Some(120), Some("test:knife"));
        assert_eq!(result, SlicerTick::Cut);
        assert!(progress.unwrap() > 120);
        assert_eq!(advance(progress, None).1, SlicerTick::Moving);
        assert_eq!(slots[0].as_ref().unwrap().count, 1);
        assert_eq!(
            slots[1],
            Some(Product {
                id: "createfood:slice".into(),
                count: 2
            })
        );
        assert!(SlicerData::for_native_depot(Some(301), None).is_err());
    }

    #[test]
    fn contact_rechecks_createfood_and_resumes_once_after_a_full_destination() {
        let base = recipes(false);
        let overlay = recipes(true);
        let mut block = SlicerBlock::default();
        let mut input = Product {
            id: "test:dough".into(),
            count: 3,
        };
        let mut uses = 1;
        let mut outputs = vec![None];
        let mut draws = 0;
        let mut step = |block: &mut SlicerBlock, recipes: &Recipes, rpm, limit| {
            block.tick(
                recipes,
                drive(rpm),
                SlicerInventory {
                    tool_id: "test:knife",
                    remaining_uses: &mut uses,
                    input: &mut input,
                    outputs: &mut outputs,
                },
                tags,
                |_| limit,
                || {
                    draws += 1;
                    0.25
                },
            )
        };
        for rpm in [0.0, f32::NAN, 512.0] {
            assert_eq!(step(&mut block, &base, rpm, 64), SlicerTick::Idle);
        }
        // At 256 RPM the head advances 30 units/tick. Contact is applied
        // on the next tick, with the recipe that is active then.
        for _ in 0..4 {
            assert_eq!(step(&mut block, &base, -256.0, 64), SlicerTick::Moving);
        }
        assert_eq!(block.progress(), Some(120));
        assert_eq!(step(&mut block, &overlay, 0.0, 64), SlicerTick::Idle);
        assert!(matches!(
            step(&mut block, &overlay, -256.0, 1),
            SlicerTick::Blocked(_)
        ));
        let mut block = SlicerBlock::restore(block.progress()).unwrap();
        assert_eq!(step(&mut block, &overlay, -256.0, 64), SlicerTick::Cut);
        let mut block = SlicerBlock::restore(block.progress()).unwrap();
        for _ in 0..4 {
            assert_eq!(step(&mut block, &overlay, -256.0, 64), SlicerTick::Moving);
        }
        assert_eq!(step(&mut block, &overlay, -256.0, 64), SlicerTick::Finished);
        assert_eq!((draws, uses, input.count), (2, 0, 2));
        assert_eq!(
            outputs,
            [Some(Product {
                id: "createfood:slice".into(),
                count: 2
            })]
        );
    }

    #[test]
    fn mounted_tool_and_server_switches_are_read_at_contact() {
        let recipes = recipes(false);
        let mut input = Product {
            id: "test:dough".into(),
            count: 2,
        };
        let mut uses = 1;
        let mut outputs = vec![None];
        let mut step = |tool: &str, speed_requirement_met| {
            let mut block = SlicerBlock::restore(Some(120)).unwrap();
            let drive = SlicerDrive {
                speed_requirement_met,
                ignore_rotation: true,
                consume_tool_durability: false,
                ..drive(64.0)
            };
            block.tick(
                &recipes,
                drive,
                SlicerInventory {
                    tool_id: tool,
                    remaining_uses: &mut uses,
                    input: &mut input,
                    outputs: &mut outputs,
                },
                tags,
                |_| 64,
                || 0.25,
            )
        };
        assert_eq!(step("test:axe", true), SlicerTick::Idle);
        assert_eq!(step("test:knife", false), SlicerTick::Idle);
        assert_eq!(step("test:knife", true), SlicerTick::Cut);
        assert_eq!((input.count, uses), (1, 1));
        assert_eq!(
            outputs,
            [Some(Product {
                id: "test:base".into(),
                count: 2
            })]
        );
        assert!(SlicerBlock::restore(Some(301)).is_err());
    }

    fn registry() -> SlicerRegistry<'static> {
        SlicerRegistry {
            max_damage: &|id| (id == "test:knife").then_some(10),
            item_tag: &tags,
            stack_limit: &|_| 64,
        }
    }

    #[test]
    fn swapping_at_contact_uses_the_new_tool_and_returns_each_stack_intact() {
        let axe = json!({"id":"minecraft:iron_axe", "count":1,
            "components":{"minecraft:damage":31,"test:custom":{"owner":"A"}}});
        let mut knife = json!({"id":"test:knife", "count":1,
            "components":{"minecraft:damage":3,"test:custom":{"owner":"B"}}});
        let mut block: SlicerData = serde_json::from_value(json!({
            "Running":true, "Mode":1, "Ticks":120, "Finished":false, "HeldItem":axe
        }))
        .unwrap();
        let registry = SlicerRegistry {
            max_damage: &|id| match id {
                "minecraft:iron_axe" => Some(250),
                "test:knife" => Some(10),
                _ => None,
            },
            item_tag: &|tag, id| {
                tags(tag, id)
                    || (tag == "sliceanddice:allowed_tools"
                        && matches!(id, "minecraft:iron_axe" | "test:knife"))
            },
            stack_limit: &|_| 64,
        };
        let mut hand = Some(serde_json::from_value(knife.clone()).unwrap());
        assert!(block.use_tool(&mut hand, &registry).unwrap());
        assert_eq!(serde_json::to_value(hand).unwrap(), axe);
        let mut input = Product {
            id: "test:dough".into(),
            count: 1,
        };
        let mut outputs = vec![None];
        assert_eq!(
            block
                .tick_belt(
                    &recipes(true),
                    drive(-256.0),
                    &mut input,
                    &mut outputs,
                    &registry,
                    || 0.25
                )
                .unwrap(),
            SlicerTick::Cut
        );
        assert_eq!(input.count, 0);
        assert_eq!(
            outputs,
            [Some(Product {
                id: "createfood:slice".into(),
                count: 2
            })]
        );
        let mut empty = None;
        assert!(block.use_tool(&mut empty, &registry).unwrap());
        knife["components"]["minecraft:damage"] = json!(4);
        assert_eq!(serde_json::to_value(empty).unwrap(), knife);
        let saved = serde_json::to_value(block).unwrap();
        assert!(saved.get("HeldItem").is_none());
        assert_eq!(saved["Ticks"], 150);
    }

    #[test]
    fn invalid_slicer_exchange_preserves_both_stacks() {
        let saved = json!({
            "Running":false, "Mode":1, "Ticks":0, "Finished":true,
            "HeldItem":{"id":"minecraft:iron_axe","count":1}
        });
        let mut block: SlicerData = serde_json::from_value(saved.clone()).unwrap();
        let registry = SlicerRegistry {
            item_tag: &|tag, id| tag == "sliceanddice:allowed_tools" && id != "test:other",
            max_damage: &|_| Some(10),
            stack_limit: &|_| 64,
        };
        for (id, count, damage, malformed) in [
            ("create:wrench", 1, 0, false),
            ("test:other", 1, 0, false),
            ("test:knife", 2, 0, true),
            ("test:knife", 1, 10, true),
        ] {
            let original = json!({"id":id, "count":count,"components":{"minecraft:damage":damage}});
            let mut hand = Some(serde_json::from_value(original.clone()).unwrap());
            let result = block.use_tool(&mut hand, &registry);
            if malformed {
                assert!(result.is_err());
            } else {
                assert_eq!(result, Ok(false));
            }
            assert_eq!(serde_json::to_value(hand).unwrap(), original);
            assert_eq!(serde_json::to_value(&block).unwrap(), saved);
        }
        let mut corrupt = saved;
        corrupt["HeldItem"]["count"] = json!(2);
        let mut block: SlicerData = serde_json::from_value(corrupt.clone()).unwrap();
        let mut empty = None;
        assert!(block.use_tool(&mut empty, &registry).is_err());
        assert!(empty.is_none());
        assert_eq!(serde_json::to_value(block).unwrap(), corrupt);
    }

    #[test]
    fn saved_belt_stroke_preserves_components_and_never_pays_twice() {
        let recipes = recipes(true);
        let mut saved = json!({
            "Running": true, "Mode": 1, "Finished": true, "Ticks": 120,
            "HeldItem": {"id": "test:knife", "count": 1, "components": {
                "minecraft:damage": 3, "test:private": {"recipe": [1,2,3]}
            }},
            "Speed": -256.0, "x": 18
        });
        let mut block: SlicerData = serde_json::from_value(saved.clone()).unwrap();
        let mut input = Product {
            id: "test:dough".into(),
            count: 2,
        };
        let mut outputs = vec![None];
        let mut draws = 0;
        let mut tick = |block: &mut SlicerData| {
            block
                .tick_belt(
                    &recipes,
                    drive(-256.0),
                    &mut input,
                    &mut outputs,
                    &registry(),
                    || {
                        draws += 1;
                        0.25
                    },
                )
                .unwrap()
        };
        assert_eq!(tick(&mut block), SlicerTick::Cut);
        saved["Ticks"] = json!(150);
        saved["HeldItem"]["components"]["minecraft:damage"] = json!(4);
        let actual = serde_json::to_value(block).unwrap();
        assert_eq!(actual, saved);
        let mut restored: SlicerData = serde_json::from_value(actual).unwrap();
        for _ in 0..4 {
            assert_eq!(tick(&mut restored), SlicerTick::Moving);
        }
        assert_eq!(tick(&mut restored), SlicerTick::Finished);
        let finished = serde_json::to_value(restored).unwrap();
        assert_eq!(finished["Running"], false);
        assert_eq!(finished["Ticks"], 270);
        assert_eq!(finished["HeldItem"], saved["HeldItem"]);
        let mut restarted = serde_json::from_value(finished).unwrap();
        assert_eq!(tick(&mut restarted), SlicerTick::Moving);
        assert_eq!(serde_json::to_value(restarted).unwrap()["Ticks"], 30);
        assert_eq!((input.count, draws), (1, 2));
        assert_eq!(
            outputs,
            [Some(Product {
                id: "createfood:slice".into(),
                count: 2
            })]
        );
    }

    #[test]
    fn last_tool_use_removes_the_mount_and_allows_return_after_reload() {
        let recipes = recipes(false);
        let mut block: SlicerData = serde_json::from_value(json!({
            "Running": true, "Mode": 1, "Finished": false, "Ticks": 120,
            "HeldItem": {"id": "test:knife", "components": {"minecraft:max_damage": 1}}
        }))
        .unwrap();
        let mut input = Product {
            id: "test:dough".into(),
            count: 1,
        };
        let mut outputs = vec![None];
        let mut tick = |block: &mut SlicerData| {
            block
                .tick_belt(
                    &recipes,
                    drive(-256.0),
                    &mut input,
                    &mut outputs,
                    &registry(),
                    || 0.25,
                )
                .unwrap()
        };
        assert_eq!(tick(&mut block), SlicerTick::Cut);
        let saved = serde_json::to_value(block).unwrap();
        assert!(saved.get("HeldItem").is_none());
        let mut restored = serde_json::from_value(saved).unwrap();
        assert_eq!(tick(&mut restored), SlicerTick::Moving);
        assert_eq!(input.count, 0);
    }

    fn depot_contact() -> SlicerData {
        serde_json::from_value(json!({
            "Running":true, "Mode":1, "Finished":false, "Ticks":120,
            "HeldItem":{"id":"test:knife", "count":1}
        }))
        .unwrap()
    }

    fn stack(id: &str, count: u32) -> Option<Product> {
        Some(Product {
            id: id.into(),
            count,
        })
    }

    fn located_pair() -> (serde_json::Value, serde_json::Value) {
        let slicer = json!({
            "id":"sliceanddice:slicer", "x":-4, "y":72, "z":8,
            "Running":false, "Mode":1, "Finished":false, "Ticks":0,
            "HeldItem":{"id":"test:knife", "count":1}, "Speed":-256
        });
        let depot = json!({
            "id":"create:depot", "x":-4, "y":70, "z":8,
            "HeldItem":{"Item":{"id":"test:dough","count":2},"Pos":0.5,"Angle":35},
            "OutputBuffer":{"Size":8,"Items":[{"Slot":7,"id":"createfood:slice","count":62}]},
            "Incoming":[{"Item":{"id":"test:later","count":1},"Pos":0.125}], "Owner":9
        });
        (slicer, depot)
    }

    #[test]
    fn depot_checks_clearance_on_entry_and_preserves_its_lock_across_reload() {
        let recipes = recipes(true);
        let (mut head, mut saved) = located_pair();
        let mut draws = 0;
        for tick in 0..13 {
            let mut slicer: SlicerData = serde_json::from_value(head).unwrap();
            // Exactly one sixteenth from centre is still arriving.
            saved["HeldItem"]["Pos"] = json!(if tick == 0 { 0.4375 } else { 0.5 });
            let mut depot: DepotData = serde_json::from_value(saved).unwrap();
            assert_eq!(depot.slicer_position(), Some([-4, 72, 8]));
            let gap = match tick {
                0 => DepotGap::EmptyCollision,
                2 => DepotGap::Funnel { exported: true },
                3 => DepotGap::Funnel { exported: false },
                _ => DepotGap::Obstructed,
            };
            let result = slicer
                .tick_above_depot(
                    &recipes,
                    drive(-256.0),
                    &mut depot,
                    gap,
                    &registry(),
                    || {
                        draws += 1;
                        0.25
                    },
                )
                .unwrap();
            assert_eq!(
                result,
                match tick {
                    0..=2 => SlicerTick::Idle,
                    7 => SlicerTick::Cut,
                    12 => SlicerTick::Finished,
                    _ => SlicerTick::Moving,
                }
            );
            head = serde_json::to_value(slicer).unwrap();
            saved = serde_json::to_value(depot).unwrap();
            assert_eq!(
                saved["HeldItem"]["Locked"].as_bool().unwrap_or(false),
                (3..12).contains(&tick)
            );
            assert_eq!(
                saved["HeldItem"]["Item"]["count"],
                if tick < 7 { 2 } else { 1 }
            );
        }
        assert_eq!(draws, 2);
        assert_eq!(head["HeldItem"]["components"]["minecraft:damage"], 1);
        assert_eq!(head["Running"], false);
        let (_, mut expected) = located_pair();
        expected["HeldItem"]["Item"]["count"] = json!(1);
        expected["OutputBuffer"]["Items"][0]["count"] = json!(64);
        assert_eq!(saved, expected);
    }

    #[test]
    fn mismatched_positions_and_ambiguous_depot_slots_fail_before_contact() {
        let recipes = recipes(true);
        let (mut head, saved) = located_pair();
        head["Running"] = json!(true);
        head["Ticks"] = json!(120);
        for (key, value) in [
            ("id", json!("create:weighted_ejector")),
            ("x", json!(-3)),
            ("y", json!(71)),
            ("y", json!(i32::MAX)),
            ("z", json!(7)),
            (
                "OutputBuffer",
                json!({"Size":8,"Items":[{"Slot":8,"id":"test:other","count":1}]}),
            ),
            (
                "OutputBuffer",
                json!({"Size":8,"Items":[{"Slot":0,"id":"test:other","count":1},{"Slot":0,"id":"test:dough","count":1}]}),
            ),
        ] {
            let mut invalid = saved.clone();
            invalid[key] = value;
            let mut depot: DepotData = serde_json::from_value(invalid.clone()).unwrap();
            let mut slicer: SlicerData = serde_json::from_value(head.clone()).unwrap();
            assert!(
                slicer
                    .tick_above_depot(
                        &recipes,
                        drive(-256.0),
                        &mut depot,
                        DepotGap::EmptyCollision,
                        &registry(),
                        || panic!("invalid depot drew a result")
                    )
                    .is_err()
            );
            assert_eq!(serde_json::to_value(depot).unwrap(), invalid);
            assert_eq!(serde_json::to_value(slicer).unwrap(), head);
        }
    }

    #[test]
    fn last_panicle_places_rice_in_the_centre_and_merges_straw_in_the_buffer() {
        let mut cuts = Recipes::default();
        let recipe = br#"{"type":"farmersdelight:cutting","ingredients":[{"tag":"c:rice_panicle"}],
            "tool":[{"type":"farmersdelight:item_ability","action":"knife_dig"},{"tag":"c:tools/knife"}],
            "result":[{"item":{"id":"farmersdelight:rice","count":1}},
                      {"item":{"id":"farmersdelight:straw","count":1}}]}"#;
        assert!(
            cuts.load(
                "data/createfood/recipe/tachyon/farmersdelight/cutting/rice_panicle.json",
                recipe,
                |_| true
            )
            .unwrap()
        );
        let registry = SlicerRegistry {
            item_tag: &|tag, id| {
                tags(tag, id) || (tag == "c:rice_panicle" && id == "farmersdelight:rice_panicle")
            },
            ..registry()
        };
        let mut block = depot_contact();
        let mut slots = std::array::from_fn(|_| stack("test:other", 64));
        slots[0] = stack("farmersdelight:rice_panicle", 1);
        slots[2] = stack("farmersdelight:rice", 10);
        slots[8] = stack("farmersdelight:straw", 63);
        let tick = |block: &mut SlicerData, slots: &mut [Option<Product>; 9]| {
            block
                .tick_depot(&cuts, drive(-256.0), slots, &registry, || {
                    panic!("guaranteed products")
                })
                .unwrap()
        };
        assert_eq!(tick(&mut block, &mut slots), SlicerTick::Cut);
        assert_eq!(slots[0], stack("farmersdelight:rice", 1));
        assert_eq!(slots[2], stack("farmersdelight:rice", 10));
        assert_eq!(slots[8], stack("farmersdelight:straw", 64));
        let saved = serde_json::to_value(block).unwrap();
        assert_eq!(saved["HeldItem"]["components"]["minecraft:damage"], 1);
        let mut restored = serde_json::from_value(saved).unwrap();
        slots.fill(None);
        for _ in 0..4 {
            assert_eq!(tick(&mut restored, &mut slots), SlicerTick::Moving);
        }
        assert_eq!(tick(&mut restored, &mut slots), SlicerTick::Finished);
        assert!(slots.iter().all(Option::is_none));
    }

    #[test]
    fn depot_reserves_all_rolls_before_consuming_one_from_a_stack() {
        let cuts = recipes(true);
        let mut block = depot_contact();
        let mut slots = std::array::from_fn(|_| stack("test:other", 64));
        slots[0] = stack("test:dough", 2);
        slots[7] = stack("createfood:slice", 63);
        let before = slots.clone();
        assert!(matches!(
            block
                .tick_depot(&cuts, drive(-256.0), &mut slots, &registry(), || panic!(
                    "blocked depot"
                ))
                .unwrap(),
            SlicerTick::Blocked(_)
        ));
        assert_eq!(slots, before);
        assert_eq!(
            serde_json::to_value(&block).unwrap(),
            serde_json::to_value(depot_contact()).unwrap()
        );
        slots[1] = None;
        let mut rolls = [0.25, 0.25].into_iter();
        assert_eq!(
            block
                .tick_depot(&cuts, drive(-256.0), &mut slots, &registry(), || rolls
                    .next()
                    .unwrap())
                .unwrap(),
            SlicerTick::Cut
        );
        assert_eq!(slots[0], stack("test:dough", 1));
        assert_eq!(slots[7], stack("createfood:slice", 64));
        assert_eq!(slots[1], stack("createfood:slice", 1));
        assert_eq!(
            serde_json::to_value(block).unwrap()["HeldItem"]["components"]["minecraft:damage"],
            1
        );
    }

    #[test]
    fn invalid_belt_data_cannot_consume_the_held_stack() {
        let recipes = recipes(false);
        let mut input = Product {
            id: "test:dough".into(),
            count: 2,
        };
        let mut outputs = vec![None];
        for (mode, ticks, damage) in [
            (2, 120, 0),
            (1, -120, 0),
            (1, 301, 0),
            (1, 120, 10),
            (1, 120, -1),
        ] {
            let saved = json!({
                "Running": true, "Mode": mode, "Finished": false, "Ticks": ticks,
                "HeldItem": {"id": "test:knife", "count": 1, "components": {"minecraft:damage": damage}}
            });
            let mut block: SlicerData = serde_json::from_value(saved.clone()).unwrap();
            assert!(
                block
                    .tick_belt(
                        &recipes,
                        drive(-256.0),
                        &mut input,
                        &mut outputs,
                        &registry(),
                        || panic!("unexpected roll")
                    )
                    .is_err()
            );
            assert_eq!(serde_json::to_value(block).unwrap(), saved);
            assert_eq!(input.count, 2);
            assert_eq!(outputs, [None]);
        }
    }
}
