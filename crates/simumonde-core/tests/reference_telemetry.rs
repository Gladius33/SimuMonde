use simumonde_core::scheduler::{Config, Scheduler};
use simumonde_core::telemetry::{SampleSummary, TickSamples};

#[test]
fn legacy_window_trace() {
    let mut samples = TickSamples::new(4).unwrap();
    for line in include_str!("../../../fixtures/telemetry-v0.4.126.tsv").lines() {
        let v: Vec<f64> = line.split('\t').map(|s| s.parse().unwrap()).collect();
        assert!(samples.record(v[0]));
        let s = samples.summary(100.0);
        assert_eq!(s.count, v[1] as usize);
        assert_eq!(s.p50_ms, v[2]);
        assert_eq!(s.p95_ms, v[3]);
        assert_eq!(s.p99_ms, v[4]);
        assert_eq!(s.avg_ms, v[5]);
        assert_eq!(s.budget_pct_p95, v[6]);
    }
    samples.clear();
    assert_eq!(samples.summary(100.0), SampleSummary::default());
}

#[test]
fn reject_invalid_samples_and_bounds() {
    assert!(TickSamples::new(0).is_none());
    assert!(TickSamples::new(65_537).is_none());
    let mut samples = TickSamples::new(1).unwrap();
    assert!(!samples.record(f64::NAN));
    assert!(!samples.record(-1.0));
    assert!(samples.record(2.0));
    assert!(samples.record(3.0));
    assert_eq!(samples.summary(100.0).avg_ms, 3.0);
}

#[test]
fn scheduler_records_only_ticks_and_resets() {
    let mut clock = Scheduler::with_sample_window(Config::default(), 2).unwrap();
    clock.advance(0.0, false, |_| {}).unwrap();
    clock.advance(300.0, false, |_| {}).unwrap();
    assert_eq!(clock.telemetry().count, 2);
    clock.advance(500.0, true, |_| {}).unwrap();
    assert_eq!(clock.telemetry().count, 2);
    assert_eq!(clock.overdue_ms(), 0.0);
    clock.reset(Some(600.0)).unwrap();
    assert_eq!(clock.telemetry().count, 0);
}

#[test]
fn archived_case_251_measures_one_actual_tick() {
    use simumonde_core::telemetry::BudgetObservation::FinitePercent;

    let mut clock = Scheduler::new(Config::default()).unwrap();
    clock.advance(0.0, false, |_| {}).unwrap();
    assert_eq!(clock.advance(100.0, false, |_| {}).unwrap(), 1);
    let summary = clock.telemetry();
    assert_eq!(summary.count, 1);
    assert!(summary.p99_ms >= 0.0);
    assert!(summary.budget_pct_p95 >= 0.0);

    let observed = clock.telemetry_observation();
    assert_eq!(observed.count, 1);
    assert_eq!(observed.p99_ms, summary.p99_ms);
    assert!(observed.p99_ms.is_finite() && observed.p99_ms >= 0.0);
    let FinitePercent(percent) = observed.budget_pct_p95 else {
        panic!("one actual tick must produce a finite budget at the ordinary rate");
    };
    assert!(percent.is_finite() && percent >= 0.0);
}

#[test]
fn budget_distinguishes_empty_invalid_overflow_and_measured_zero() {
    use simumonde_core::telemetry::BudgetObservation::{
        FinitePercent, InvalidTickDuration, NoSamples, NumericOverflow,
    };
    let mut samples = TickSamples::new(1).unwrap();
    assert_eq!(samples.observation(100.0).budget_pct_p95, NoSamples);
    assert!(samples.record(0.0));
    let zero = samples.observation(100.0);
    assert_eq!(zero.count, 1);
    assert_eq!(zero.p99_ms, 0.0);
    assert_eq!(zero.budget_pct_p95, FinitePercent(0.0));
    for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            samples.observation(invalid).budget_pct_p95,
            InvalidTickDuration
        );
        assert_eq!(samples.summary(invalid).budget_pct_p95, 0.0);
    }
    assert!(samples.record(1.0));
    let tiny_tick_ms = 1e-310;
    assert!(
        Scheduler::new(Config {
            tick_ms: tiny_tick_ms,
            ..Config::default()
        })
        .is_ok()
    );
    let overflow = samples.observation(tiny_tick_ms);
    assert_eq!(overflow.budget_pct_p95, NumericOverflow);
    assert_eq!(
        [
            overflow.p50_ms,
            overflow.p95_ms,
            overflow.p99_ms,
            overflow.avg_ms
        ],
        [1.0; 4]
    );
    assert!(samples.summary(tiny_tick_ms).budget_pct_p95.is_infinite());
    assert_eq!(
        samples.observation(100.0).budget_pct_p95,
        FinitePercent(1.0)
    );
}

#[test]
fn observation_average_uses_the_retained_window_after_extreme_eviction() {
    let mut samples = TickSamples::new(2).unwrap();
    for ms in [f64::from(f32::MAX), 1.0, 0.0, 0.0] {
        assert!(samples.record(ms));
    }
    let observation = samples.observation(100.0);
    assert_eq!(observation.count, 2);
    assert_eq!(observation.p99_ms, 0.0);
    assert_eq!(observation.avg_ms, 0.0);
    assert!(samples.summary(100.0).avg_ms < 0.0);
}
