use simumonde_core::scheduler::{AdvanceTransactionError, Config, Error, Scheduler};

#[test]
fn second_step_error_rolls_back_state_debt_and_clock_anchor_then_retries() {
    let mut scheduler = Scheduler::new(Config::default()).unwrap();
    scheduler.advance(0.0, false, |_| {}).unwrap();
    scheduler.advance(650.0, false, |_| {}).unwrap();
    let counters = scheduler.counters();
    let profiling = scheduler.telemetry();
    let expected = scheduler.preview(700.0, false).unwrap();
    assert_eq!(counters.debt_ms, 250.0);
    assert_eq!(expected.batch, 3);

    let mut state = vec![0];
    assert_eq!(
        scheduler.advance_transactional(700.0, false, &mut state, |next, seconds| {
            assert_eq!(seconds, 0.1);
            next.push(next.len());
            if next.len() == 3 {
                Err("second step")
            } else {
                Ok(())
            }
        }),
        Err(AdvanceTransactionError::Step("second step"))
    );
    assert_eq!(state, [0]);
    assert_eq!(scheduler.counters(), counters);
    assert_eq!(scheduler.telemetry(), profiling);
    assert_eq!(scheduler.preview(700.0, false).unwrap(), expected);

    assert_eq!(
        scheduler.advance_transactional(700.0, false, &mut state, |next, _| {
            next.push(next.len());
            Ok::<_, ()>(())
        }),
        Ok(3)
    );
    assert_eq!(state, [0, 1, 2, 3]);
    assert_eq!(scheduler.counters(), expected.counters);
    assert_eq!(scheduler.telemetry(), profiling);
}

#[test]
fn invalid_time_and_zero_tick_pause_do_not_clone_or_call_step() {
    struct NotCloned;

    impl Clone for NotCloned {
        fn clone(&self) -> Self {
            panic!("this batch must not clone")
        }
    }

    fn no_step(_: &mut NotCloned, _: f64) -> Result<(), ()> {
        panic!("this batch must not step")
    }

    let mut scheduler = Scheduler::new(Config::default()).unwrap();
    scheduler.advance(0.0, false, |_| {}).unwrap();
    scheduler.advance(650.0, false, |_| {}).unwrap();
    let before = scheduler.counters();
    let mut state = NotCloned;
    assert_eq!(
        scheduler.advance_transactional(f64::NAN, false, &mut state, no_step),
        Err(AdvanceTransactionError::Scheduler(Error::InvalidTimestamp))
    );
    assert_eq!(scheduler.counters(), before);
    let expected = scheduler.preview(1_000.0, true).unwrap();
    assert_eq!(
        scheduler.advance_transactional(1_000.0, true, &mut state, no_step),
        Ok(0)
    );
    assert_eq!(scheduler.counters(), expected.counters);
    assert_eq!(scheduler.counters().debt_ms, 0.0);
}
