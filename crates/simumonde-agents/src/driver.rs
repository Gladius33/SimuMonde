//! Fixed-step driver for the existing needs-only world.

use crate::world::{AgentFrame, NeedsWorld, StepError, StepStats};
use simumonde_core::scheduler::{Config, Counters, Error, Scheduler};

#[derive(Debug, PartialEq, Eq)]
pub enum DriverError {
    Scheduler(Error),
    World(StepError),
}

pub struct Driver {
    world: NeedsWorld,
    scheduler: Scheduler,
}

impl Driver {
    pub fn new(world: NeedsWorld, config: Config) -> Result<Self, DriverError> {
        // The world clamps longer steps; reject them rather than silently lose time.
        if config.tick_ms > 500.0 {
            return Err(DriverError::Scheduler(Error::InvalidConfig));
        }
        Ok(Self {
            world,
            scheduler: Scheduler::new(config).map_err(DriverError::Scheduler)?,
        })
    }

    pub fn world(&self) -> &NeedsWorld {
        &self.world
    }

    pub fn counters(&self) -> Counters {
        self.scheduler.counters()
    }

    /// The same immutable input frame is used for every catch-up tick.
    pub fn advance(
        &mut self,
        now_ms: f64,
        paused: bool,
        speed: f64,
        frames: &[AgentFrame],
    ) -> Result<Option<StepStats>, DriverError> {
        if frames.len() != self.world.population().count() {
            return Err(DriverError::World(StepError::InvalidFrameCount));
        }
        if !speed.is_finite() || !(0.25..=8.0).contains(&speed) {
            return Err(DriverError::World(StepError::InvalidSpeed));
        }
        // Reserve enough tick space for any possible u32-sized batch.
        if self.world.tick() > u64::MAX - u64::from(u32::MAX) {
            return Err(DriverError::World(StepError::TickOverflow));
        }
        let world = &mut self.world;
        let mut last = None;
        self.scheduler
            .advance(now_ms, paused, |seconds| {
                world.set_paused(false);
                last = Some(
                    world
                        .step(seconds, speed, frames)
                        .expect("validated driver inputs and bounded world clock"),
                );
            })
            .map_err(DriverError::Scheduler)?;
        Ok(last)
    }
}
