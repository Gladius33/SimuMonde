//! Lease and cursor rules for a single local synthetic model owner.
//! A cursor is scoped to an owner instance; it is not an authentication token.
use std::time::{Duration, Instant};

use crate::{
    Pulse440, SimulationError, SyntheticProfile,
    reconstruction::{ReconstructionError, RecordedWarmSession, WarmPrefix},
    warm::{WarmObservation, WarmStep},
};

const IDLE_LIMIT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WarmCursor {
    pub generation: u64,
    pub elapsed_ms: u32,
}

#[derive(Clone, Debug)]
pub struct WarmStatus {
    pub cursor: WarmCursor,
    pub accepted_steps: usize,
    pub native_revision: String,
    pub native_clock_seconds: f64,
    pub last_observation: Option<WarmObservation>,
    pub initial_observation: Option<crate::warm_session::WarmInitialObservation>,
}

#[derive(Debug)]
pub enum OwnerError {
    Occupied,
    Empty,
    StaleCursor,
    Exhausted,
    InvalidStep,
    PrefixMismatch,
    Native(SimulationError),
}

struct Lease {
    cursor: WarmCursor,
    expires: Instant,
}

impl Lease {
    fn check(&self, cursor: WarmCursor) -> Result<(), OwnerError> {
        if cursor == self.cursor {
            Ok(())
        } else {
            Err(OwnerError::StaleCursor)
        }
    }
    fn renew(&mut self, elapsed_ms: u32, at: Instant) {
        self.cursor.elapsed_ms = elapsed_ms;
        self.expires = at + IDLE_LIMIT;
    }
    fn expired(&self, at: Instant) -> bool {
        at >= self.expires
    }
}

struct Active {
    lease: Lease,
    native: RecordedWarmSession,
    count: usize,
    clock: f64,
    last: Option<WarmObservation>,
}

impl Active {
    fn status(&self) -> WarmStatus {
        WarmStatus {
            cursor: self.lease.cursor,
            accepted_steps: self.count,
            native_revision: self.native.native_revision().into(),
            native_clock_seconds: self.clock,
            last_observation: self.last,
            initial_observation: self.native.initial_observation(),
        }
    }
}

#[derive(Default)]
pub struct WarmOwner {
    generation: u64,
    active: Option<Active>,
}

impl WarmOwner {
    /// Called by an idle synchronous host as well as by every operation.
    /// Dropping an expired owner releases the local native process.
    pub fn expire(&mut self) {
        if self
            .active
            .as_ref()
            .is_some_and(|s| s.lease.expired(Instant::now()))
        {
            self.active.take();
        }
    }

    pub fn status(&mut self) -> Option<WarmStatus> {
        self.expire();
        self.active.as_ref().map(Active::status)
    }

    pub fn open(
        &mut self,
        configured: &Pulse440,
        profile: SyntheticProfile,
    ) -> Result<WarmStatus, OwnerError> {
        self.open_with(configured, profile, None)
    }

    pub fn open_conditioned(
        &mut self,
        configured: &Pulse440,
        profile: SyntheticProfile,
        condition: crate::conditions::InitialCondition,
    ) -> Result<WarmStatus, OwnerError> {
        self.open_with(configured, profile, Some(condition))
    }

    fn open_with(
        &mut self,
        configured: &Pulse440,
        profile: SyntheticProfile,
        condition: Option<crate::conditions::InitialCondition>,
    ) -> Result<WarmStatus, OwnerError> {
        let generation = self.next_generation()?;
        let native = RecordedWarmSession::open(configured, profile, condition)
            .map_err(OwnerError::Native)?;
        Ok(self.install(generation, native))
    }

    fn next_generation(&mut self) -> Result<u64, OwnerError> {
        self.expire();
        if self.active.is_some() {
            return Err(OwnerError::Occupied);
        }
        self.generation.checked_add(1).ok_or(OwnerError::Exhausted)
    }

    fn install(&mut self, generation: u64, native: RecordedWarmSession) -> WarmStatus {
        let prefix = native.prefix();
        let count = prefix.observed_steps().len();
        let last = prefix.observed_steps().last().copied();
        let clock = last.map_or(native.starting_clock_seconds(), |r| {
            r.observation.simulation_seconds
        });
        let lease = Lease {
            cursor: WarmCursor {
                generation,
                elapsed_ms: last.map_or(0, |r| r.end_ms),
            },
            expires: Instant::now() + IDLE_LIMIT,
        };
        let active = Active {
            lease,
            native,
            count,
            clock,
            last,
        };
        let status = active.status();
        self.generation = generation;
        self.active = Some(active);
        status
    }

    /// Reconstruct an explicit local prefix into a new lease. No active
    /// model is replaced, and replay differences leave no active owner.
    pub fn rebuild(
        &mut self,
        configured: &Pulse440,
        record: &WarmPrefix,
    ) -> Result<WarmStatus, OwnerError> {
        let generation = self.next_generation()?;
        let fresh =
            RecordedWarmSession::reconstruct(configured, record).map_err(|error| match error {
                ReconstructionError::Native(error) => OwnerError::Native(error),
                ReconstructionError::BaselineDiffers
                | ReconstructionError::PrefixDiffers { .. } => OwnerError::PrefixMismatch,
            })?;
        Ok(self.install(generation, fresh))
    }

    /// Return the verified prefix for this exact cursor without changing the
    /// model or renewing the idle deadline.
    pub fn replay_record(&mut self, cursor: WarmCursor) -> Result<WarmPrefix, OwnerError> {
        self.expire();
        let state = self.active.as_ref().ok_or(OwnerError::Empty)?;
        state.lease.check(cursor)?;
        Ok(state.native.prefix())
    }

    pub fn advance(
        &mut self,
        cursor: WarmCursor,
        step: WarmStep,
    ) -> Result<(WarmStatus, WarmObservation), OwnerError> {
        self.expire();
        let active = self.active.as_mut().ok_or(OwnerError::Empty)?;
        active.lease.check(cursor)?;
        match active.native.advance(step) {
            Ok(row) => {
                active.lease.renew(row.end_ms, Instant::now());
                active.count += 1;
                active.clock = row.observation.simulation_seconds;
                active.last = Some(row);
                Ok((active.status(), row))
            }
            Err(SimulationError::InvalidWarmPlan) => Err(OwnerError::InvalidStep),
            Err(error) => {
                self.active.take();
                Err(OwnerError::Native(error))
            }
        }
    }

    pub fn close(&mut self, cursor: WarmCursor) -> Result<WarmStatus, OwnerError> {
        self.expire();
        self.active
            .as_ref()
            .ok_or(OwnerError::Empty)?
            .lease
            .check(cursor)?;
        let active = self.active.take().ok_or(OwnerError::Empty)?;
        let status = active.status();
        if active.count == 0 {
            active.native.abort();
        } else {
            active.native.finish().map_err(OwnerError::Native)?;
        }
        Ok(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_is_scoped_to_generation_and_the_last_committed_boundary() {
        let start = Instant::now();
        let mut lease = Lease {
            cursor: WarmCursor {
                generation: 1,
                elapsed_ms: 0,
            },
            expires: start + IDLE_LIMIT,
        };
        let old = lease.cursor;
        assert!(lease.check(old).is_ok());
        lease.renew(1000, start + Duration::from_secs(1));
        assert!(matches!(lease.check(old), Err(OwnerError::StaleCursor)));
        assert!(matches!(
            lease.check(WarmCursor {
                generation: 2,
                elapsed_ms: 1000
            }),
            Err(OwnerError::StaleCursor)
        ));
        assert!(!lease.expired(start + IDLE_LIMIT));
        assert!(lease.expired(start + IDLE_LIMIT + Duration::from_secs(1)));
    }
}
