//! Fixed-step scheduler port, with explicit debt and bounded catch-up.

use crate::telemetry::{SampleSummary, TelemetryObservation, TickSamples};
use std::time::Instant;

#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub tick_ms: f64,
    pub max_catch_up: u32,
    pub max_gap_ms: f64,
    pub max_debt_ms: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tick_ms: 100.0,
            max_catch_up: 4,
            max_gap_ms: 1000.0,
            max_debt_ms: 2000.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidConfig,
    InvalidTimestamp,
    CounterOverflow,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Counters {
    pub ticks: u64,
    pub last_batch: u32,
    pub debt_ms: f64,
    pub dropped_ms: f64,
    pub gap_events: u64,
    pub catch_up_events: u64,
}

/// Result of a prospective scheduler call, excluding profiling samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SchedulePreview {
    pub batch: u32,
    pub counters: Counters,
}

/// Separates scheduler validation from a failure in a staged simulation step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceTransactionError<E> {
    Scheduler(Error),
    Step(E),
}

pub struct Scheduler {
    config: Config,
    last_now: Option<f64>,
    counters: Counters,
    samples: TickSamples,
}

impl Scheduler {
    pub fn new(config: Config) -> Result<Self, Error> {
        Self::with_sample_window(config, 256)
    }

    pub fn with_sample_window(config: Config, window: usize) -> Result<Self, Error> {
        if ![config.tick_ms, config.max_gap_ms, config.max_debt_ms]
            .iter()
            .all(|x| x.is_finite() && *x > 0.0)
            // The step callback receives seconds; its duration must stay positive.
            || config.tick_ms / 1000.0 == 0.0
            || config.max_catch_up == 0
            || config.max_gap_ms < config.tick_ms
            || config.max_debt_ms < config.tick_ms
        {
            return Err(Error::InvalidConfig);
        }
        Ok(Self {
            config,
            last_now: None,
            counters: Counters::default(),
            samples: TickSamples::new(window).ok_or(Error::InvalidConfig)?,
        })
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    pub fn telemetry(&self) -> SampleSummary {
        self.samples.summary(self.config.tick_ms)
    }

    /// Observe measured callbacks, excluding telemetry-free preview and
    /// unprofiled transactions. This does not read or change the clock.
    pub fn telemetry_observation(&self) -> TelemetryObservation {
        self.samples.observation(self.config.tick_ms)
    }

    pub fn overdue_ms(&self) -> f64 {
        (self.counters.debt_ms - self.config.tick_ms).max(0.0)
    }

    pub fn reset(&mut self, now: Option<f64>) -> Result<(), Error> {
        if now.is_some_and(|x| !x.is_finite()) {
            return Err(Error::InvalidTimestamp);
        }
        self.last_now = now;
        self.counters = Counters::default();
        self.samples.clear();
        Ok(())
    }

    pub fn freeze(&mut self, now: f64) -> Result<(), Error> {
        if !now.is_finite() {
            return Err(Error::InvalidTimestamp);
        }
        self.last_now = Some(now);
        self.counters = paused_counters(self.counters);
        Ok(())
    }

    /// Compute the same batch and post-call counters as a subsequent
    /// `advance` would produce, without changing this scheduler, consulting
    /// wall-clock timing, profiling, or running world callbacks.
    pub fn preview(&self, now: f64, paused: bool) -> Result<SchedulePreview, Error> {
        run_schedule(
            self.config,
            self.last_now,
            self.counters,
            now,
            paused,
            || {},
        )
    }

    pub fn advance(
        &mut self,
        now: f64,
        paused: bool,
        mut step: impl FnMut(f64),
    ) -> Result<u32, Error> {
        let tick_seconds = self.config.tick_ms / 1000.0;
        let result = run_schedule(
            self.config,
            self.last_now,
            self.counters,
            now,
            paused,
            || {
                let started = Instant::now();
                step(tick_seconds);
                self.samples
                    .record(started.elapsed().as_secs_f64() * 1000.0);
            },
        )?;
        self.last_now = Some(now);
        self.counters = result.counters;
        Ok(result.batch)
    }

    /// Apply a complete batch to independently cloned simulation state.
    /// A step error preserves live state, counters, and the host clock
    /// anchor, so the same timestamp can be retried. A zero-tick batch
    /// updates the clock normally without cloning or calling the step.
    ///
    /// The caller must supply a clone whose mutations do not affect the
    /// original state; step code must not publish external side effects.
    /// This path intentionally does not collect profiling samples, even
    /// when a batch commits.
    pub fn advance_transactional<S: Clone, E>(
        &mut self,
        now: f64,
        paused: bool,
        state: &mut S,
        step: impl FnMut(&mut S, f64) -> Result<(), E>,
    ) -> Result<u32, AdvanceTransactionError<E>> {
        self.run_transaction(now, paused, state, step, false)
    }

    /// Apply a transactional batch and publish measured callback costs only
    /// after every step succeeds. Costs are process-local diagnostics, never
    /// given to the callback, included in the checkpoint, or used to select
    /// ticks. Zero-tick and failed batches leave the sample window untouched.
    ///
    /// The caller must meet the same independent-clone and no-external-side-
    /// effects requirements as for `advance_transactional`.
    pub fn advance_transactional_profiled<S: Clone, E>(
        &mut self,
        now: f64,
        paused: bool,
        state: &mut S,
        step: impl FnMut(&mut S, f64) -> Result<(), E>,
    ) -> Result<u32, AdvanceTransactionError<E>> {
        self.run_transaction(now, paused, state, step, true)
    }

    fn run_transaction<S: Clone, E>(
        &mut self,
        now: f64,
        paused: bool,
        state: &mut S,
        mut step: impl FnMut(&mut S, f64) -> Result<(), E>,
        profile: bool,
    ) -> Result<u32, AdvanceTransactionError<E>> {
        let result = self
            .preview(now, paused)
            .map_err(AdvanceTransactionError::Scheduler)?;
        if result.batch != 0 {
            let mut candidate = state.clone();
            let seconds = self.config.tick_ms / 1000.0;
            let mut staged_samples = profile.then(|| self.samples.clone());
            if let Some(samples) = &mut staged_samples {
                for _ in 0..result.batch {
                    let started = Instant::now();
                    step(&mut candidate, seconds).map_err(AdvanceTransactionError::Step)?;
                    samples.record(started.elapsed().as_secs_f64() * 1000.0);
                }
            } else {
                for _ in 0..result.batch {
                    step(&mut candidate, seconds).map_err(AdvanceTransactionError::Step)?;
                }
            }
            *state = candidate;
            if let Some(samples) = staged_samples {
                self.samples = samples;
            }
        }
        self.last_now = Some(now);
        self.counters = result.counters;
        Ok(result.batch)
    }
}

fn paused_counters(counters: Counters) -> Counters {
    Counters {
        debt_ms: 0.0,
        last_batch: 0,
        ..counters
    }
}

fn run_schedule(
    config: Config,
    last_now: Option<f64>,
    counters: Counters,
    now: f64,
    paused: bool,
    mut step: impl FnMut(),
) -> Result<SchedulePreview, Error> {
    if !now.is_finite() {
        return Err(Error::InvalidTimestamp);
    }
    let Some(last) = last_now else {
        return Ok(SchedulePreview { batch: 0, counters });
    };
    if paused {
        return Ok(SchedulePreview {
            batch: 0,
            counters: paused_counters(counters),
        });
    }
    let delta = now - last;
    if !delta.is_finite() {
        return Err(Error::InvalidTimestamp);
    }
    let observed = delta.max(0.0);
    let mut next = counters;
    let elapsed = observed.min(config.max_gap_ms);
    if observed > elapsed {
        next.dropped_ms += observed - elapsed;
        next.gap_events = next
            .gap_events
            .checked_add(1)
            .ok_or(Error::CounterOverflow)?;
    }
    let debt = next.debt_ms + elapsed;
    if !debt.is_finite() {
        return Err(Error::CounterOverflow);
    }
    next.debt_ms = debt.min(config.max_debt_ms);
    if debt > next.debt_ms {
        next.dropped_ms += debt - next.debt_ms;
        next.gap_events = next
            .gap_events
            .checked_add(1)
            .ok_or(Error::CounterOverflow)?;
    }
    if !next.dropped_ms.is_finite() {
        return Err(Error::CounterOverflow);
    }
    let tolerance = 1e-8_f64.min(config.tick_ms * 1e-8);
    let count = (((next.debt_ms + tolerance) / config.tick_ms)
        .floor()
        .min(f64::from(config.max_catch_up))) as u32;
    if count > 1 {
        next.catch_up_events = next
            .catch_up_events
            .checked_add(1)
            .ok_or(Error::CounterOverflow)?;
    }
    next.ticks = next
        .ticks
        .checked_add(u64::from(count))
        .ok_or(Error::CounterOverflow)?;
    for _ in 0..count {
        step();
        next.debt_ms -= config.tick_ms;
    }
    next.debt_ms = next.debt_ms.max(0.0);
    next.last_batch = count;
    Ok(SchedulePreview {
        batch: count,
        counters: next,
    })
}

/// Portable scheduler checkpoint. Host-clock timestamps and profiling samples
/// are deliberately not persisted: they are local to the running process.
impl Scheduler {
    pub fn checkpoint(&self) -> Counters {
        self.counters
    }

    /// Restore a checkpoint against a new host clock without simulating
    /// downtime. Invalid checkpoint data leaves the scheduler untouched.
    pub fn restore_checkpoint(&mut self, saved: Counters, now: f64) -> Result<(), Error> {
        if !now.is_finite() {
            return Err(Error::InvalidTimestamp);
        }
        if !saved.debt_ms.is_finite()
            || !(0.0..=self.config.max_debt_ms).contains(&saved.debt_ms)
            || !saved.dropped_ms.is_finite()
            || saved.dropped_ms < 0.0
            || saved.last_batch > self.config.max_catch_up
            || u64::from(saved.last_batch) > saved.ticks
            || saved.catch_up_events > saved.ticks / 2
        {
            return Err(Error::InvalidConfig);
        }
        self.counters = saved;
        self.last_now = Some(now);
        self.samples.clear();
        Ok(())
    }
}

#[cfg(test)]
mod checkpoint_tests {
    use super::*;

    #[test]
    fn restore_keeps_debt_but_does_not_count_downtime() {
        let mut original = Scheduler::new(Config::default()).unwrap();
        original.advance(0.0, false, |_| {}).unwrap();
        original.advance(650.0, false, |_| {}).unwrap();
        let saved = original.checkpoint();
        assert_eq!(saved.ticks, 4);
        assert_eq!(saved.debt_ms, 250.0);
        let mut restored = Scheduler::new(Config::default()).unwrap();
        restored.restore_checkpoint(saved, 50_000.0).unwrap();
        assert_eq!(restored.checkpoint(), saved);
        let invalid = Counters {
            debt_ms: f64::NAN,
            ..saved
        };
        assert_eq!(
            restored.restore_checkpoint(invalid, 60_000.0),
            Err(Error::InvalidConfig)
        );
        assert_eq!(restored.checkpoint(), saved);
        assert_eq!(restored.advance(50_050.0, false, |_| {}), Ok(3));
        assert_eq!(original.advance(700.0, false, |_| {}), Ok(3));
        assert_eq!(restored.checkpoint(), original.checkpoint());
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SchedulerSnapshot {
    pub config: Config,
    pub counters: Counters,
}

impl Scheduler {
    pub fn snapshot(&self) -> SchedulerSnapshot {
        SchedulerSnapshot {
            config: self.config,
            counters: self.counters,
        }
    }

    /// Reject snapshots from a different simulation time configuration.
    pub fn restore_snapshot(&mut self, snapshot: SchedulerSnapshot, now: f64) -> Result<(), Error> {
        let c = snapshot.config;
        if c.tick_ms != self.config.tick_ms
            || c.max_catch_up != self.config.max_catch_up
            || c.max_gap_ms != self.config.max_gap_ms
            || c.max_debt_ms != self.config.max_debt_ms
        {
            return Err(Error::InvalidConfig);
        }
        self.restore_checkpoint(snapshot.counters, now)
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;

    #[test]
    fn incompatible_tick_rate_is_rejected_without_mutation() {
        let mut a = Scheduler::new(Config::default()).unwrap();
        a.advance(0.0, false, |_| {}).unwrap();
        a.advance(150.0, false, |_| {}).unwrap();
        let mut b = Scheduler::new(Config {
            tick_ms: 50.0,
            ..Config::default()
        })
        .unwrap();
        let before = b.counters();
        assert_eq!(
            b.restore_snapshot(a.snapshot(), 1000.0),
            Err(Error::InvalidConfig)
        );
        assert_eq!(b.counters(), before);
        assert_eq!(a.restore_snapshot(a.snapshot(), 1000.0), Ok(()));
        assert_eq!(a.advance(1050.0, false, |_| {}), Ok(1));
    }
}

#[cfg(test)]
mod clock_overflow_tests {
    use super::*;

    #[test]
    fn backwards_overflow_is_rejected_without_rebasing() {
        let mut s = Scheduler::new(Config::default()).unwrap();
        s.reset(Some(f64::MAX)).unwrap();
        assert_eq!(
            s.advance(-f64::MAX, false, |_| panic!("unexpected step")),
            Err(Error::InvalidTimestamp)
        );
        assert_eq!(
            s.advance(f64::MAX, false, |_| panic!("unexpected step")),
            Ok(0)
        );
        assert_eq!(s.counters(), Counters::default());
    }
}

#[cfg(test)]
mod tiny_tick_tests {
    use super::*;

    #[test]
    fn zero_elapsed_never_creates_ticks_for_tiny_step() {
        let mut scheduler = Scheduler::new(Config {
            tick_ms: 1e-10,
            ..Config::default()
        })
        .unwrap();
        scheduler.advance(0.0, false, |_| {}).unwrap();
        assert_eq!(
            scheduler.advance(0.0, false, |_| panic!("unexpected tick")),
            Ok(0)
        );
    }
}
