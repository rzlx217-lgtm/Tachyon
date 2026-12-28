use super::*;
const POS: Pos = [3, 65, 3];

fn port(
    w: &mut World,
    side: Option<api::Direction>,
) -> Box<dyn api::ResourceHandler<api::FluidResource>> {
    let level = w.level(DIM).unwrap();
    ballast::provide(
        w,
        api::BlockSide {
            level,
            pos: POS,
            side,
        },
    )
    .unwrap()
}
fn setup() -> World {
    let mut w = World::default();
    load(&w);
    w.level_set_block(
        w.level(DIM).unwrap(),
        POS,
        state(148),
        BlockUpdateFlags::CLIENTS,
    )
    .unwrap();
    w
}
fn fluid(w: &World, name: &str) -> api::FluidResource {
    api::FluidResource::of(&api::FluidStack::new(w.fluid_key(name).unwrap(), 1))
}

#[test]
fn ballast_accepts_only_water_on_all_faces_and_rolls_back_nested_moves() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let water = fluid(&w, "minecraft:water");
    let lava = fluid(&w, "minecraft:lava");
    use api::Direction::*;
    for face in [Down, Up, North, South, West, East] {
        let p = port(&mut w, Some(face));
        assert_eq!(p.capacity(&mut w, 0, &water), 8_000);
        assert_eq!(p.capacity(&mut w, 0, &lava), 0);
        let result = w.transaction(|h, tx| {
            assert_eq!(p.insert(h, tx, 0, &lava, 500), 0);
            assert_eq!(p.insert(h, tx, 1, &water, 500), 0);
            assert_eq!(p.insert(h, tx, 0, &water, u32::MAX), 8_000);
            assert_eq!(p.extract(h, tx, 0, &lava, 1), 0);
            h.transaction(|h, inner| {
                assert_eq!(p.extract(h, inner, 0, &water, 350), 350);
                Ok::<_, ()>(())
            })?;
            assert_eq!(p.amount(h, 0), 7650);
            Err::<(), _>(())
        });
        assert!(result.is_err());
        assert_eq!(p.resource(&mut w, 0), None);
        assert_eq!(p.amount(&mut w, 0), 0);
    }
    clear();
}

#[test]
fn imported_ballast_stays_in_sync_through_lift_reload_landing_and_drain() {
    let _guard = TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut w = setup();
    let water = fluid(&w, "minecraft:water");
    let saved = Compound::from([
        ("id".into(), Tag::String("minecraft:water".into())),
        ("amount".into(), Tag::Int(3500)),
    ]);
    let tank = Compound::from([
        ("Fluid".into(), Tag::Compound(saved)),
        ("Extra".into(), Tag::Int(43)),
    ]);
    w.contents
        .get_mut(&POS)
        .unwrap()
        .insert("Tank".into(), Tag::Compound(tank));
    let p = port(&mut w, None);
    assert_eq!(p.amount(&mut w, 0), 3500);
    w.transaction(|h, tx| {
        assert_eq!(p.insert(h, tx, 0, &water, 500), 500);
        Ok::<_, ()>(())
    })
    .unwrap();
    let (id, _) = assemble(&mut w, DIM, POS, None, None).unwrap();
    load(&w);
    assert_eq!(
        lock().vessels[&id].body.blocks[0]
            .machine
            .as_ref()
            .unwrap()
            .ballast_fill,
        0.5
    );
    disassemble_vessel(&mut w, id, None).unwrap();
    assert_eq!(p.size(&mut w), 0);
    let fresh = port(&mut w, None);
    assert_eq!(fresh.resource(&mut w, 0), Some(water.clone()));
    assert_eq!(fresh.amount(&mut w, 0), 4000);
    w.transaction(|h, tx| {
        assert_eq!(p.extract(h, tx, 0, &water, 500), 0);
        assert_eq!(fresh.extract(h, tx, 0, &water, u32::MAX), 4000);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(fresh.amount(&mut w, 0), 0);
    assert_eq!(
        w.contents[&POS][&"Tank".into()],
        Tag::Compound(Compound::from([("Extra".into(), Tag::Int(43))]))
    );
    let (id, _) = assemble(&mut w, DIM, POS, None, None).unwrap();
    assert_eq!(
        lock().vessels[&id].body.blocks[0]
            .machine
            .as_ref()
            .unwrap()
            .ballast_fill,
        0.
    );
    clear();
}
