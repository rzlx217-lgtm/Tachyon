use super::*;
use mod_api::testing::FakeHost;

#[test]
fn refused_transfer_restores_the_saved_player_anchor() {
    let mut fake = FakeHost::new();
    let server = &mut fake as &mut dyn ServerHost;
    let holder = Holder::Player(19);
    let old = Flight {
        home: Some([-45, 81, 19]),
        ..Default::default()
    };
    ANCHOR.set(server, holder, old).unwrap();
    let result = server.transaction(|host, _| {
        ANCHOR.set(host, holder, Flight::default()).unwrap();
        Err::<(), _>("destination unavailable")
    });
    assert!(result.is_err());
    let saved = fake.attachments.to_nbt();
    let mut reopened = FakeHost::new();
    reopened.attachments.read_saved_over(saved);
    let loaded = ANCHOR
        .get_existing(&mut reopened as &mut dyn ServerHost, holder)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.home, Some([-45, 81, 19]));
    assert_eq!(center(loaded.home.unwrap()), [-44.5, 81., 19.5]);
}

#[test]
fn a_malformed_return_anchor_or_out_of_bounds_pad_is_not_used() {
    for pos in [
        vec![0, 0],
        vec![30_000_000, 64, 1],
        vec![-1, -2048, 0],
        vec![0, 0, 0, 0],
    ] {
        let mut data = Compound::from([("Home".into(), Tag::IntArray(pos))]);
        data.insert("Prepaid".into(), Tag::Int(i32::MAX));
        assert_eq!(Flight::read(&data), Flight::default());
    }
    assert!(within_border(LANDING, [-10., -10., 10., 10.]));
    assert!(!within_border(LANDING, [-8., -8., 8., 8.]));
    assert!(!within_border([0, 80, -9], [-8., -8., 8., 8.]));
}

#[test]
fn a_vetoed_trip_keeps_its_fare_until_arrival_even_across_a_restart() {
    let origin = [-80, 68, 123];
    let mut f = Flight::default();
    assert_eq!(f.book(Route::Moon, origin, LANDING), 2000);
    let mut f = Flight::read(&f.write());
    assert_eq!(f.book(Route::Moon, origin, LANDING), 0);
    assert_eq!(f.book(Route::Belt, origin, LANDING), 2000);
    assert_eq!(f.pending, Some((BELT, LANDING)));
    f.confirm();
    assert_eq!(f.prepaid, 0);
    assert_eq!(f.home, Some(origin));
    f.pending = Some((HOME, origin));
    f.confirm();
    assert_eq!(f, Flight::default());
    assert_eq!(f.book(Route::Belt, origin, LANDING), 4000);
}

#[test]
fn a_blocked_pad_finds_an_existing_surface_inside_the_world_border() {
    let limits = [-10., -10., 10., 10.];
    let floor = |[x, y, z]: Pos| [x, y, z] == [6, 66, 9] || x >= 10;
    assert_eq!(nearby(LANDING, limits, floor), Some([6, 66, 9]));
    assert_eq!(nearby(LANDING, limits, |[x, _, _]| x >= 10), None);
    assert_eq!(nearby(LANDING, limits, |_| true), Some(LANDING));
}
