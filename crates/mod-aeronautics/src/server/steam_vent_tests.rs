use super::*;

const POS: Pos = [10, 65, 10];
const BASE: Pos = [10, 64, 10];

#[test]
fn vent_lamp_tracks_raw_power_but_only_a_tank_opens_the_valve() {
    let mut w = World {
        blocks: [(POS, state(160))].into(),
        signal: 7,
        refuse_block: Some(POS),
        ..Default::default()
    };
    let mut data = steam_vent::initial();
    data.insert("ScrollValue".into(), Tag::Int(85));
    assert_eq!(steam_vent::tick_world(&mut w, POS, &mut data), None);
    assert!(w.synced.is_empty() && w.sounds.is_empty());
    assert_eq!(sublevel::number(&data, "RawSignalStrength"), Some(0));
    w.refuse_block = None;
    assert_eq!(steam_vent::tick_world(&mut w, POS, &mut data), Some(true));
    assert_eq!(w.blocks[&POS], state(161));
    assert_eq!(sublevel::number(&data, "RawSignalStrength"), Some(7));
    assert_eq!(sublevel::number(&data, "SignalStrength"), Some(0));
    assert!(w.sounds.is_empty());
    w.blocks.insert(BASE, state(164));
    w.contents.insert(BASE, Compound::new());
    for (input, changed) in [(7, true), (7, false), (11, true), (17, true)] {
        w.signal = input;
        assert_eq!(
            steam_vent::tick_world(&mut w, POS, &mut data),
            Some(changed)
        );
        assert_eq!(
            sublevel::number(&data, "SignalStrength"),
            Some(input.min(15))
        );
    }
    w.blocks.remove(&BASE);
    assert_eq!(steam_vent::tick_world(&mut w, POS, &mut data), Some(true));
    assert_eq!(sublevel::number(&data, "SignalStrength"), Some(0));
    assert_eq!(sublevel::number(&data, "ScrollValue"), Some(85));
    assert_eq!(
        w.sounds,
        [
            "aeronautics:block.steam_vent.open",
            "aeronautics:block.steam_vent.close"
        ]
    );
    for ((at, source, volume, pitch), (gain, range)) in w
        .sound_params
        .iter()
        .zip([(0.25, 0.9..=1.1), (0.5, 0.5..=0.7)])
    {
        assert_eq!(
            (*at, *source, *volume),
            ([10.5, 65.5, 10.5], SoundSource::Blocks, gain)
        );
        assert!(range.contains(pitch));
    }
}

#[test]
fn connected_patches_share_the_strongest_input_without_crossing_tanks_or_diagonals() {
    let mut w = World::default();
    let east = [11, 65, 10];
    let diagonal = [11, 65, 11];
    let south = [10, 65, 11];
    for p in [POS, east, diagonal, south] {
        w.blocks.insert(p, state(160));
        let tank = [p[0], 64, p[2]];
        w.blocks.insert(tank, state(164));
        w.contents.insert(
            tank,
            Compound::from([("Controller".into(), Tag::IntArray(BASE.to_vec()))]),
        );
    }
    w.contents
        .insert(BASE, Compound::from([("Size".into(), Tag::Int(2))]));
    w.local_signals
        .extend([(diagonal, 13), (east, 3), (south, 5)]);
    let mut data = steam_vent::initial();
    for (expected, changed) in [(13, true), (13, false), (0, true)] {
        assert_eq!(
            steam_vent::tick_world(&mut w, POS, &mut data),
            Some(changed)
        );
        assert_eq!(sublevel::number(&data, "SignalStrength"), Some(expected));
        assert_eq!(sublevel::number(&data, "RawSignalStrength"), Some(0));
        assert_eq!(w.blocks[&POS], state(160));
        if changed {
            w.blocks.remove(&east);
        } else {
            w.contents.insert([10, 64, 11], Compound::new());
        }
    }
    assert_eq!(w.sounds.len(), 2);
}

#[test]
fn steam_valve_data_survives_assembly_reload_and_landing() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World::default();
    let saved = Compound::from([
        ("RawSignalStrength".into(), Tag::Int(4)),
        ("SignalStrength".into(), Tag::Int(11)),
        ("ScrollValue".into(), Tag::Int(77)),
    ]);
    w.blocks.insert(POS, state(162));
    w.contents.insert(POS, saved.clone());
    load(&w);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    save(&w);
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(162));
    assert_eq!(w.contents[&POS], saved);
    assert_eq!(steam_vent::signal(&w, w.level(DIM).unwrap(), POS), Some(11));
    clear();
}
