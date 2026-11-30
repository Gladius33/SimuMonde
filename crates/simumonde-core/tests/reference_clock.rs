use simumonde_core::scheduler::{Config, Error, Scheduler};

#[test]
fn reference_trace() {
    let mut scheduler = Scheduler::new(Config {
        max_catch_up: 3,
        max_debt_ms: 1200.0,
        ..Config::default()
    })
    .unwrap();
    let mut callbacks = 0_u64;
    for line in include_str!("../../../fixtures/scheduler-v0.4.126.tsv").lines() {
        let v: Vec<u64> = line.split('\t').map(|s| s.parse().unwrap()).collect();
        let count = scheduler
            .advance(v[0] as f64, v[1] == 1, |dt| {
                assert_eq!(dt, 0.1);
                callbacks += 1;
            })
            .unwrap();
        let c = scheduler.counters();
        assert_eq!(u64::from(count), v[2]);
        assert_eq!(c.ticks, v[3]);
        assert_eq!(callbacks, v[3]);
        assert_eq!(c.debt_ms, v[4] as f64);
        assert_eq!(c.dropped_ms, v[5] as f64);
        assert_eq!(c.gap_events, v[6]);
        assert_eq!(c.catch_up_events, v[7]);
    }
}

#[test]
fn reject_invalid_and_reset_without_retroactive_ticks() {
    assert!(matches!(
        Scheduler::new(Config {
            max_catch_up: 0,
            ..Config::default()
        }),
        Err(Error::InvalidConfig)
    ));
    let mut s = Scheduler::new(Config::default()).unwrap();
    assert_eq!(
        s.advance(f64::NAN, false, |_| panic!("unexpected tick")),
        Err(Error::InvalidTimestamp)
    );
    s.reset(Some(20000.0)).unwrap();
    assert_eq!(s.advance(20100.0, false, |_| {}).unwrap(), 1);
    s.freeze(30000.0).unwrap();
    assert_eq!(s.advance(30050.0, false, |_| {}).unwrap(), 0);
    assert_eq!(s.advance(30100.0, false, |_| {}).unwrap(), 1);
}

#[test]
fn equivalent_wakeups() {
    let mut a = Scheduler::new(Config::default()).unwrap();
    let mut b = Scheduler::new(Config::default()).unwrap();
    let mut ticks_a = 0;
    let mut ticks_b = 0;
    for i in 0..=100 {
        a.advance(f64::from(i) * 100.0, false, |_| ticks_a += 1)
            .unwrap();
    }
    for i in 0..=200 {
        b.advance(f64::from(i) * 50.0, false, |_| ticks_b += 1)
            .unwrap();
    }
    assert_eq!(ticks_a, 100);
    assert_eq!(ticks_a, ticks_b);
    assert_eq!(a.counters(), b.counters());
}
