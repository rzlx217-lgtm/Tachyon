use super::*;

const POS: Pos = [10, 65, 10];
const NORTH: Pos = [10, 65, 9];

#[test]
fn gearshift_samples_only_its_two_terminals_and_preserves_data() {
    use api::Direction::{North, South, West};
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let data = Compound::from([("Marker".into(), Tag::Int(17))]);
    w.blocks.insert(POS, state(107));
    w.contents.insert(POS, data.clone());
    w.signals.insert(([9, 65, 10], West), 15);
    w.signals.insert((NORTH, South), 15);
    for (left, right, id) in [
        (0, 0, 107),
        (1, 0, 108),
        (15, 1, 110),
        (0, 1, 109),
        (0, 0, 107),
    ] {
        w.signals.insert((NORTH, North), left);
        w.signals.insert(([10, 65, 11], South), right);
        gearshift::tick_world(&mut w, POS).unwrap();
        assert_eq!(w.blocks[&POS], state(id));
        assert_eq!(w.contents[&POS], data);
    }
}

#[test]
fn landing_restores_gearshift_terminals_and_preserves_its_block_entity() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let data = Compound::from([("Marker".into(), Tag::Int(17))]);
    w.blocks.extend([(POS, state(109)), (NORTH, state(72))]);
    w.contents.insert(POS, data.clone());
    load(&w);
    lock().glued_boxes.insert(DIM.into(), vec![[NORTH, POS]]);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    aeronautics_physics::rapier_world::prepare_onboard(&mut v.body, None);
    sublevel::Batch::capture(&v)
        .tick(&mut w, &mut v.body)
        .unwrap()
        .apply(&mut v);
    assert_eq!(
        v.cargo
            .iter()
            .find(|c| c.state.contains("directional_gearshift"))
            .unwrap()
            .state,
        STATES[108]
    );
    lock().vessels.insert(id, v);
    persist(&w, &lock()).unwrap();
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(108));
    assert_eq!(w.contents[&POS][&"Marker".into()], Tag::Int(17));
    clear();
}
