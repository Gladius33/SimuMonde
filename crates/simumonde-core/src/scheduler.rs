//! Fixed-step scheduler port, with explicit debt and bounded catch-up.

use crate::telemetry::{SampleSummary, TickSamples};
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
        self.counters.debt_ms = 0.0;
        self.counters.last_batch = 0;
        Ok(())
    }

    pub fn advance(
        &mut self,
        now: f64,
        paused: bool,
        mut step: impl FnMut(f64),
    ) -> Result<u32, Error> {
        if !now.is_finite() {
            return Err(Error::InvalidTimestamp);
        }
        let Some(last) = self.last_now else {
            self.last_now = Some(now);
            return Ok(0);
        };
        if paused {
            self.freeze(now)?;
            return Ok(0);
        }
        let observed = (now - last).max(0.0);
        if !observed.is_finite() {
            return Err(Error::InvalidTimestamp);
        }
        let mut next = self.counters;
        let elapsed = observed.min(self.config.max_gap_ms);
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
        next.debt_ms = debt.min(self.config.max_debt_ms);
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
        let count = (((next.debt_ms + 1e-8) / self.config.tick_ms)
            .floor()
            .min(f64::from(self.config.max_catch_up))) as u32;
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
            let started = Instant::now();
            step(self.config.tick_ms / 1000.0);
            self.samples
                .record(started.elapsed().as_secs_f64() * 1000.0);
            next.debt_ms -= self.config.tick_ms;
        }
        next.debt_ms = next.debt_ms.max(0.0);
        next.last_batch = count;
        self.last_now = Some(now);
        self.counters = next;
        Ok(count)
    }
}
