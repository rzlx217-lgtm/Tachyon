use super::*;

const POS: Pos = [10, 65, 10];

#[test]
fn ground_magnet_uses_live_analog_power_and_drops_stale_or_unloaded_anchors() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World {
        signal: 6,
        ..Default::default()
    };
    load(&w);
    let level = w.level(DIM).unwrap();
    w.blocks.insert(POS, state(137));
    w.contents.insert(POS, Compound::new());
    let mut data = magnet::initial();
    w.refuse_block = Some(POS);
    assert!(!magnet::tick_world(&mut w, POS, &mut data));
    assert!(magnet::take_ground(&w, level).is_empty());
    assert_eq!(data, magnet::initial());
    w.refuse_block = None;
    assert!(magnet::tick_world(&mut w, POS, &mut data));
    assert_eq!(w.blocks[&POS], state(138));
    assert_eq!(data.get(&"IsPowered".into()), Some(&Tag::Byte(1)));
    assert_eq!(data.get(&"SignalStrength".into()), Some(&Tag::Int(6)));
    let sample = magnet::take_ground(&w, level);
    assert_eq!(sample.len(), 1);
    assert_eq!(sample[0].position, [10.5, 65.5, 10.5]);
    assert_eq!(sample[0].axis, [1., 0., 0.]);
    assert_eq!(sample[0].signal, 6);
    assert!(magnet::take_ground(&w, level).is_empty());
    assert!(!magnet::tick_world(&mut w, POS, &mut data));
    assert_eq!(magnet::take_ground(&w, level).len(), 1);
    w.signal = 12;
    assert!(magnet::tick_world(&mut w, POS, &mut data));
    assert_eq!(data.get(&"SignalStrength".into()), Some(&Tag::Int(12)));
    w.holder_generations.insert(POS, 2);
    assert!(magnet::take_ground(&w, level).is_empty());
    w.signal_unavailable = true;
    assert!(!magnet::tick_world(&mut w, POS, &mut data));
    assert!(magnet::take_ground(&w, level).is_empty());
    w.signal_unavailable = false;
    let unloaded = [512, 65, 10];
    w.blocks.insert(unloaded, state(138));
    w.contents.insert(unloaded, Compound::new());
    assert!(!magnet::tick_world(&mut w, unloaded, &mut data));
    assert!(magnet::take_ground(&w, level).is_empty());
    w.signal = 0;
    assert!(magnet::tick_world(&mut w, POS, &mut data));
    assert_eq!(data, magnet::initial());
    assert_eq!(w.blocks[&POS], state(137));
    assert_eq!(w.synced, [POS; 3]);
    assert!(magnet::take_ground(&w, level).is_empty());
    clear();
}

#[test]
fn lifted_magnet_replaces_ground_power_with_onboard_signal_and_lands_after_reload() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = World {
        signal: 9,
        ..Default::default()
    };
    load(&w);
    let level = w.level(DIM).unwrap();
    w.blocks.insert(POS, state(137));
    w.contents.insert(POS, Compound::new());
    let mut data = Compound::from([("Custom".into(), Tag::Long(42))]);
    assert!(magnet::tick_world(&mut w, POS, &mut data));
    w.contents.insert(POS, data);
    let (id, _) = assemble_at(&mut w, DIM, POS, None).unwrap();
    assert!(magnet::take_ground(&w, level).is_empty());
    {
        let mut s = lock();
        let vessel = s.vessels.get_mut(&id).unwrap();
        let local = vessel.body.blocks[0].local;
        let mut step = |signal| {
            vessel.body.onboard.signals.insert(local, signal);
            let batch = sublevel::Batch::capture(vessel);
            batch.tick(&mut w, &mut vessel.body).unwrap().apply(vessel);
            assert_eq!(vessel.body.blocks[0].powered, signal != 0);
            let data = vessel.cargo[0].data().unwrap().unwrap();
            assert_eq!(
                data.get(&"SignalStrength".into()),
                Some(&Tag::Int(i32::from(signal)))
            );
            assert_eq!(
                data.get(&"IsPowered".into()),
                Some(&Tag::Byte(i8::from(signal > 0)))
            );
        };
        step(0);
        step(7);
    }
    save(&w);
    clear();
    load(&w);
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(w.blocks[&POS], state(138));
    assert_eq!(w.contents[&POS].get(&"Custom".into()), Some(&Tag::Long(42)));
    assert_eq!(
        w.contents[&POS].get(&"SignalStrength".into()),
        Some(&Tag::Int(7))
    );
    clear();
}
