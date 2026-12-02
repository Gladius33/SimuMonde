use simumonde_core::scheduler::{Config, Error, Scheduler};

#[test]
fn rejects_millisecond_steps_that_become_zero_seconds() {
    let invalid = f64::from_bits(499);
    assert_eq!(invalid / 1000.0, 0.0);
    assert!(matches!(
        Scheduler::new(Config {
            tick_ms: invalid,
            ..Config::default()
        }),
        Err(Error::InvalidConfig)
    ));
}

#[test]
fn a_representable_subnormal_step_reaches_the_callback() {
    let tick_ms = f64::from_bits(501);
    let mut scheduler = Scheduler::new(Config {
        tick_ms,
        ..Config::default()
    })
    .unwrap();
    scheduler.reset(Some(0.0)).unwrap();
    let mut delivered = None;
    assert_eq!(
        scheduler.advance(tick_ms, false, |seconds| delivered = Some(seconds)),
        Ok(1)
    );
    assert_eq!(delivered, Some(f64::from_bits(1)));
    assert_eq!(scheduler.counters().debt_ms, 0.0);
}
