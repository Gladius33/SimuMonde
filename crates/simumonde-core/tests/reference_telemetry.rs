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
