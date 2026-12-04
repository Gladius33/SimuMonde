use simumonde_core::{
    scheduler::{AdvanceTransactionError, Config, Error, Scheduler},
    telemetry::BudgetObservation,
};

fn push(state: &mut Vec<f64>, seconds: f64) -> Result<(), &'static str> {
    state.push(seconds);
    Ok(())
}

#[test]
fn profiles_only_committed_transaction_steps_with_bounded_retention() {
    let mut scheduler = Scheduler::with_sample_window(Config::default(), 2).unwrap();
    let mut state = Vec::new();
    assert_eq!(
        scheduler.advance_transactional_profiled(0.0, false, &mut state, push),
        Ok(0)
    );
    assert_eq!(
        scheduler.telemetry_observation().budget_pct_p95,
        BudgetObservation::NoSamples
    );

    let result = scheduler.advance_transactional_profiled(100.0, false, &mut state, push);
    assert_eq!(result, Ok(1));
    let observed = scheduler.telemetry_observation();
    assert_eq!(observed.count, 1);
    let BudgetObservation::FinitePercent(percent) = observed.budget_pct_p95 else {
        panic!("one actual callback should give a finite budget at the ordinary tick size");
    };
    assert!(percent.is_finite() && percent >= 0.0);
    assert!(observed.p99_ms.is_finite() && observed.p99_ms >= 0.0);
    assert_eq!(state, [0.1]);

    assert_eq!(scheduler.preview(500.0, false).unwrap().batch, 4);
    assert_eq!(scheduler.telemetry_observation(), observed);
    assert_eq!(
        scheduler.advance_transactional(200.0, false, &mut state, push),
        Ok(1)
    );
    assert_eq!(scheduler.telemetry_observation(), observed);
    assert_eq!(
        scheduler.advance_transactional_profiled(250.0, false, &mut state, push),
        Ok(0)
    );
    assert_eq!(scheduler.telemetry_observation(), observed);
    assert_eq!(
        scheduler.advance_transactional_profiled(700.0, true, &mut state, push),
        Ok(0)
    );
    assert_eq!(scheduler.telemetry_observation(), observed);

    assert_eq!(
        scheduler.advance_transactional_profiled(1100.0, false, &mut state, push),
        Ok(4)
    );
    assert_eq!(scheduler.telemetry_observation().count, 2);
    assert_eq!(state, [0.1; 6]);
    assert_eq!(scheduler.counters().ticks, 6);
}

#[test]
fn failed_late_step_preserves_measured_window_state_counters_and_anchor() {
    let mut profiled = Scheduler::with_sample_window(Config::default(), 8).unwrap();
    let mut ordinary = Scheduler::new(Config::default()).unwrap();
    let (mut measured_state, mut plain_state) = (Vec::new(), Vec::new());
    for timestamp in [0.0, 150.0] {
        assert_eq!(
            profiled.advance_transactional_profiled(timestamp, false, &mut measured_state, push),
            ordinary.advance_transactional(timestamp, false, &mut plain_state, push),
        );
    }
    let before = profiled.telemetry_observation();
    let counters = profiled.checkpoint();
    assert_eq!(before.count, 1);
    assert_eq!(counters.debt_ms, 50.0);
    let attempted = profiled.advance_transactional_profiled(
        300.0,
        false,
        &mut measured_state,
        |candidate, seconds| {
            push(candidate, seconds)?;
            if candidate.len() == 3 {
                Err("second callback rejected")
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(
        attempted,
        Err(AdvanceTransactionError::Step("second callback rejected"))
    );
    assert_eq!(profiled.telemetry_observation(), before);
    assert_eq!(profiled.checkpoint(), counters);
    assert_eq!(measured_state, [0.1]);
    assert_eq!(
        profiled.advance_transactional_profiled(f64::NAN, false, &mut measured_state, push),
        Err(AdvanceTransactionError::Scheduler(Error::InvalidTimestamp))
    );
    assert_eq!(profiled.telemetry_observation(), before);
    assert_eq!(profiled.checkpoint(), counters);

    assert_eq!(
        profiled.advance_transactional_profiled(300.0, false, &mut measured_state, push),
        Ok(2)
    );
    assert_eq!(
        ordinary.advance_transactional(300.0, false, &mut plain_state, push),
        Ok(2)
    );
    assert_eq!(profiled.checkpoint(), ordinary.checkpoint());
    assert_eq!(measured_state, plain_state);
    assert_eq!(profiled.telemetry_observation().count, 3);
    assert_eq!(ordinary.telemetry_observation().count, 0);
}
