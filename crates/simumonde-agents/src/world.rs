//! Headless orchestration of legacy needs and LOD; not the complete world.

use crate::needs::ActivityContext;
use crate::{InvalidPopulation, LegacyPopulation};
use simumonde_core::lod::Lod;

#[derive(Debug, Clone, Copy)]
pub struct AgentFrame {
    pub lod: Lod,
    pub activity: ActivityContext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepError {
    InvalidFrameCount,
    InvalidTime,
    InvalidSpeed,
    TickOverflow,
    InvalidObserver,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StepStats {
    pub tick: u64,
    pub time: f64,
    pub elapsed: f64,
    pub near: usize,
    pub medium: usize,
    pub distant: usize,
    pub simulated: usize,
}

pub struct NeedsWorld {
    population: LegacyPopulation,
    time: f64,
    tick: u64,
    paused: bool,
}

impl NeedsWorld {
    pub fn new(count: usize, seed: u32) -> Result<Self, InvalidPopulation> {
        Ok(Self {
            population: LegacyPopulation::new(count, seed)?,
            time: 28_800.0,
            tick: 0,
            paused: false,
        })
    }

    pub fn population(&self) -> &LegacyPopulation {
        &self.population
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Advance one logical tick using caller-supplied activity and LOD.
    /// No allocations in the tick loop. Context reflects the current arrival
    /// status; the legacy aggregate needs update does not integrate transitions
    /// that occurred within the elapsed interval.
    pub fn step(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frames: &[AgentFrame],
    ) -> Result<StepStats, StepError> {
        if frames.len() != self.population.count() {
            return Err(StepError::InvalidFrameCount);
        }
        self.step_inner(real_seconds, speed, |_, slot| frames[slot])
    }

    /// Classify distance from the observer without allocating a LOD array.
    /// Positions and arrival/activity inputs are fixed for this needs-only step.
    #[cfg(feature = "navigation")]
    pub fn step_observed(
        &mut self,
        real_seconds: f64,
        speed: f64,
        observer: [f64; 2],
        activities: &[ActivityContext],
    ) -> Result<StepStats, StepError> {
        if activities.len() != self.population.count() {
            return Err(StepError::InvalidFrameCount);
        }
        if !observer.iter().all(|v| v.is_finite()) {
            return Err(StepError::InvalidObserver);
        }
        let x = observer[0].clamp(0.0, 2400.0);
        let y = observer[1].clamp(0.0, 1600.0);
        self.step_inner(real_seconds, speed, |p, slot| {
            let dx = f64::from(p.x()[slot]) - x;
            let dy = f64::from(p.y()[slot]) - y;
            AgentFrame {
                lod: Lod::from_distance_squared(dx * dx + dy * dy)
                    .expect("initialized positions and observer are finite"),
                activity: activities[slot],
            }
        })
    }

    fn step_inner(
        &mut self,
        real_seconds: f64,
        speed: f64,
        frame: impl Fn(&LegacyPopulation, usize) -> AgentFrame,
    ) -> Result<StepStats, StepError> {
        if !real_seconds.is_finite() {
            return Err(StepError::InvalidTime);
        }
        if !speed.is_finite() || !(0.25..=8.0).contains(&speed) {
            return Err(StepError::InvalidSpeed);
        }
        if self.paused {
            return Ok(StepStats {
                tick: self.tick,
                time: self.time,
                ..StepStats::default()
            });
        }
        // Match the reference order, including zero-duration logical ticks.
        let elapsed = real_seconds.clamp(0.0, 0.5) * speed * 12.0;
        let time = self.time + elapsed;
        if !time.is_finite() {
            return Err(StepError::InvalidTime);
        }
        let tick = self.tick.checked_add(1).ok_or(StepError::TickOverflow)?;
        let mut stats = StepStats {
            tick,
            time,
            elapsed,
            ..StepStats::default()
        };
        for slot in 0..self.population.count() {
            let input = frame(&self.population, slot);
            match input.lod {
                Lod::Near => stats.near += 1,
                Lod::Medium => stats.medium += 1,
                Lod::Distant => stats.distant += 1,
            }
            if input.lod.is_due(tick, slot as u64) {
                // All slots and timestamps are owned by this world and validated
                // before mutation; no public mutable population access exists.
                self.population
                    .advance_needs(slot, time, input.activity)
                    .expect("world maintains valid slot and monotonic time");
                stats.simulated += 1;
            }
        }
        self.time = time;
        self.tick = tick;
        Ok(stats)
    }
}
