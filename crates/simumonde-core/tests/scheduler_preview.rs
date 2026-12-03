use simumonde_core::scheduler::{Config, Error, Scheduler};

#[test]
fn preview_predicts_debt_gap_drops_and_catch_up_without_profiling() {
    let mut scheduler = Scheduler::new(Config {
        max_debt_ms: 700.0,
        ..Config::default()
    })
    .unwrap();
    scheduler.advance(0.0, false, |_| {}).unwrap();
    assert_eq!(scheduler.advance(650.0, false, |_| {}).unwrap(), 4);
    let counters = scheduler.counters();
    let telemetry = scheduler.telemetry();
    assert_eq!(counters.debt_ms, 250.0);

    let forecast = scheduler.preview(2_650.0, false).unwrap();
    assert_eq!(forecast, scheduler.preview(2_650.0, false).unwrap());
    assert_eq!(scheduler.counters(), counters);
    assert_eq!(scheduler.telemetry(), telemetry);
    assert_eq!(forecast.batch, 4);
    assert_eq!(forecast.counters.debt_ms, 300.0);
    assert_eq!(forecast.counters.dropped_ms, 1_550.0);
    assert_eq!(forecast.counters.gap_events, 2);
    assert_eq!(forecast.counters.catch_up_events, 2);
    let mut actual_steps = Vec::new();
    assert_eq!(
        scheduler.advance(2_650.0, false, |seconds| actual_steps.push(seconds)),
        Ok(forecast.batch)
    );
    assert_eq!(scheduler.counters(), forecast.counters);
    assert_eq!(actual_steps, [0.1; 4]);
    assert_eq!(scheduler.telemetry().count, telemetry.count + 4);
}

#[test]
fn invalid_or_paused_preview_does_not_change_live_clock() {
    let mut scheduler = Scheduler::new(Config::default()).unwrap();
    assert_eq!(scheduler.preview(0.0, true).unwrap().batch, 0);
    // Preview must not establish the clock anchor.
    assert_eq!(
        scheduler.advance(100.0, false, |_| panic!("no initial tick")),
        Ok(0)
    );
    scheduler.advance(750.0, false, |_| {}).unwrap();
    let before = scheduler.counters();
    assert_eq!(before.debt_ms, 250.0);
    let profiling = scheduler.telemetry();
    assert_eq!(
        scheduler.preview(f64::NAN, false),
        Err(Error::InvalidTimestamp)
    );
    assert_eq!(
        scheduler.preview(f64::INFINITY, true),
        Err(Error::InvalidTimestamp)
    );
    assert_eq!(
        scheduler.advance(f64::NAN, false, |_| panic!("invalid")),
        Err(Error::InvalidTimestamp)
    );

    let paused = scheduler.preview(1_000.0, true).unwrap();
    assert_eq!(paused.batch, 0);
    assert_eq!(paused.counters.debt_ms, 0.0);
    assert_eq!(paused.counters.last_batch, 0);
    assert_eq!(scheduler.counters(), before);
    assert_eq!(scheduler.telemetry(), profiling);
    assert_eq!(
        scheduler.advance(1_000.0, true, |_| panic!("paused")),
        Ok(0)
    );
    assert_eq!(scheduler.counters(), paused.counters);
    assert_eq!(scheduler.telemetry(), profiling);
    assert_eq!(scheduler.advance(1_100.0, false, |_| {}), Ok(1));
}

#[test]
fn overflow_preview_and_advance_fail_before_callbacks() {
    let mut scheduler = Scheduler::new(Config::default()).unwrap();
    let mut counters = scheduler.counters();
    counters.ticks = u64::MAX;
    scheduler.restore_checkpoint(counters, 0.0).unwrap();
    assert_eq!(scheduler.preview(100.0, false), Err(Error::CounterOverflow));
    assert_eq!(
        scheduler.advance(100.0, false, |_| panic!("overflow")),
        Err(Error::CounterOverflow)
    );
    assert_eq!(scheduler.counters(), counters);
    assert_eq!(scheduler.telemetry().count, 0);
}
