use super::*;

const POS: Pos = [10, 65, 10];
const REAR: Pos = [10, 65, 9];

fn step(w: &mut World, v: &mut ActiveVessel) {
    aeronautics_physics::rapier_world::prepare_onboard(&mut v.body, None);
    sublevel::Batch::capture(v)
        .tick(w, &mut v.body)
        .unwrap()
        .apply(v);
}

#[test]
fn a_vessel_inductor_resumes_its_interval_after_reload_and_lands_with_its_output() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.extend([(POS, state(90)), (REAR, state(72))]);
    let mut data = Compound::new();
    data.insert("ScrollValue".into(), Tag::Int(2));
    data.insert("OutputSignal".into(), Tag::Int(4));
    data.insert("Custom".into(), Tag::Int(42));
    w.contents.insert(POS, data);
    load(&w);
    lock().glued_boxes.insert(DIM.into(), vec![[REAR, POS]]);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    let i = v
        .body
        .blocks
        .iter()
        .position(|c| c.id == inductor::BLOCK)
        .unwrap();
    step(&mut w, &mut v);
    assert!(v.body.blocks[i].powered);
    assert_eq!(v.cargo[i].state, STATES[91]);
    step(&mut w, &mut v);
    assert_eq!(
        v.cargo[i].data().unwrap().unwrap()[&"DelayTicks".into()],
        Tag::Int(2)
    );
    lock().vessels.insert(id, v);
    persist(&w, &lock()).unwrap();
    clear();
    load(&w);
    let mut v = lock().vessels.remove(&id).unwrap();
    assert_eq!(v.body.blocks[i].machine.as_ref().unwrap().signal, 4);
    step(&mut w, &mut v);
    assert_eq!(v.body.blocks[i].machine.as_ref().unwrap().signal, 5);
    lock().vessels.insert(id, v);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(91));
    let landed = &w.contents[&POS];
    for (key, value) in [
        ("OutputSignal", 5),
        ("DelayTicks", 1),
        ("ScrollValue", 2),
        ("Custom", 42),
    ] {
        assert_eq!(landed[&key.into()], Tag::Int(value));
    }
    clear();
}

#[test]
fn a_carried_inductor_switches_inversion_without_losing_facing_or_power() {
    let mut state = STATES[91].to_owned();
    for (inverted, pitch) in [(true, 0.5), (false, 0.6)] {
        let (next, active, sound, tone) =
            toggle_onboard_block_state(inductor::BLOCK, &state).unwrap();
        let parsed = CreateState::parse(&next);
        assert_eq!(parsed.flag("inverted"), inverted);
        assert_eq!(parsed.get("facing"), Some("north"));
        assert!(parsed.flag("powered"));
        assert_eq!(
            (active, sound, tone),
            (inverted, "minecraft:block.lever.click", pitch)
        );
        state = next;
    }
}

#[test]
fn only_builders_can_switch_a_vessel_inductor_inversion() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.insert(POS, state(90));
    w.contents.insert(POS, Compound::new());
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    w.online.push(api::__private::game::player_ref(
        api::EntityRef::new(api::WorldEpoch::new(1), 42),
        42,
    ));
    w.feet = Some([10.5, 65.0625 - 1.62, 8.]);
    w.deny_build = true;
    assert!(!try_interact_vessel(&mut w, 42, None, ""));
    assert_eq!(lock().vessels[&id].cargo[0].state, STATES[90]);
    assert!(w.sent.is_empty() && w.sounds.is_empty());
    w.deny_build = false;
    assert!(try_interact_vessel(&mut w, 42, None, ""));
    {
        let vessels = lock();
        let vessel = &vessels.vessels[&id];
        assert_eq!(
            vessel.cargo[0].state,
            STATES[90].replace("inverted=false", "inverted=true")
        );
        assert_eq!(
            vessel.body.blocks[0]
                .machine
                .as_ref()
                .unwrap()
                .get("inverted"),
            Some("true")
        );
    }
    assert_eq!(w.sounds, ["minecraft:block.lever.click"]);
    clear();
}
