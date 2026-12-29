use super::*;
use mod_api::testing::FakeHost;

#[test]
fn refused_transfer_restores_the_saved_player_anchor() {
    let mut fake = FakeHost::new();
    let server = &mut fake as &mut dyn ServerHost;
    let holder = Holder::Player(19);
    let old = Compound::from([("Home".into(), Tag::IntArray(vec![-45, 81, 19]))]);
    ANCHOR.set(server, holder, old).unwrap();
    let result = server.transaction(|host, _| {
        ANCHOR.set(host, holder, Compound::new()).unwrap();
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
    assert_eq!(home(&loaded), Some([-45, 81, 19]));
    assert_eq!(center(home(&loaded).unwrap()), [-44.5, 81., 19.5]);
}

#[test]
fn a_malformed_return_anchor_or_out_of_bounds_pad_is_not_used() {
    for pos in [
        vec![0, 0],
        vec![30_000_000, 64, 1],
        vec![-1, -2048, 0],
        vec![0, 0, 0, 0],
    ] {
        assert!(home(&Compound::from([("Home".into(), Tag::IntArray(pos))])).is_none());
    }
    assert!(within_border(LANDING, [-10., -10., 10., 10.]));
    assert!(!within_border(LANDING, [-8., -8., 8., 8.]));
    assert!(!within_border([0, 80, -9], [-8., -8., 8., 8.]));
}
