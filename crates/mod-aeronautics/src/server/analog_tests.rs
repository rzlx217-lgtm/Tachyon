use super::*;

const POS: Pos = [10, 65, 10];

#[test]
fn analog_world_updates_even_between_two_nonzero_strengths_and_preserves_tags() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    w.blocks.insert(POS, state(139));
    let mut data = analog::initial();
    data.insert("Marker".into(), Tag::Int(7));
    w.signal = 5;
    w.refuse_block = Some(POS);
    assert_eq!(analog::tick_world(&mut w, POS, &mut data), None);
    assert_eq!(data[&"Signal".into()], Tag::Int(0));
    w.refuse_block = None;
    for (raw, stored, changed) in [
        (5, 5, true),
        (5, 5, false),
        (11, 11, true),
        (25, 15, true),
        (-1, 0, true),
    ] {
        w.signal = raw;
        assert_eq!(analog::tick_world(&mut w, POS, &mut data), Some(changed));
        assert_eq!(data[&"Signal".into()], Tag::Int(stored));
        assert_eq!(data[&"Oversaturated".into()], Tag::Byte(0));
        assert_eq!(data[&"Marker".into()], Tag::Int(7));
        assert_eq!(w.blocks[&POS], state(if stored > 0 { 140 } else { 139 }));
    }
    assert_eq!(w.synced, [POS; 4]);
    w.signal_unavailable = true;
    assert_eq!(analog::tick_world(&mut w, POS, &mut data), None);
    assert_eq!(data[&"Signal".into()], Tag::Int(0));
}

#[test]
fn transmission_uses_vessel_signal_then_lands_with_powered_state_and_cargo() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let north = [10, 65, 9];
    w.blocks.extend([(POS, state(139)), (north, state(72))]);
    w.contents
        .insert(POS, Compound::from([("Marker".into(), Tag::Long(17))]));
    load(&w);
    lock().glued_boxes.insert(DIM.into(), vec![[north, POS]]);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    let mut v = lock().vessels.remove(&id).unwrap();
    aeronautics_physics::rapier_world::prepare_onboard(&mut v.body, None);
    sublevel::Batch::capture(&v)
        .tick(&mut w, &mut v.body)
        .unwrap()
        .apply(&mut v);
    let index = v
        .body
        .blocks
        .iter()
        .position(|b| b.id == analog::BLOCK)
        .unwrap();
    assert!(v.body.blocks[index].powered);
    assert_eq!(v.cargo[index].state, STATES[140]);
    lock().vessels.insert(id, v);
    save(&w);
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(140));
    assert_eq!(w.contents[&POS][&"Marker".into()], Tag::Long(17));
    assert_eq!(w.contents[&POS][&"Signal".into()], Tag::Int(15));
    assert_eq!(w.contents[&POS][&"Oversaturated".into()], Tag::Byte(0));
    clear();
}
