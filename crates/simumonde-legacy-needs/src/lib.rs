#![no_std]
#![forbid(unsafe_code)]

//! Isolated historical L0 gameplay hunger and energy meters. These 0–100
//! numbers model a game rule, not P01, physiology, or clinical judgment.

pub const MAX_ELAPSED_SECONDS: f64 = 86_400.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyNeedsError {
    Time,
    Meters,
}

/// Stored gameplay values and fractional rounding state, matching the old
/// unsigned-byte and Float32Array columns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GameplayMeters {
    pub hunger: u8,
    pub energy: u8,
    pub hunger_remainder: f32,
    pub energy_remainder: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeterDelta {
    /// Historical integral accumulator delta, before the value is clamped.
    pub hunger: i32,
    pub energy: i32,
}

impl GameplayMeters {
    fn valid(self) -> bool {
        self.hunger <= 100
            && self.energy <= 100
            && (0.0..1.0).contains(&self.hunger_remainder.abs())
            && (0.0..1.0).contains(&self.energy_remainder.abs())
    }

    /// Apply an already capped elapsed interval. Use when an outside runtime
    /// owns a common clock across several optional components.
    /// Invalid inputs leave both values and remainders unchanged.
    pub fn advance_elapsed(
        &mut self,
        elapsed: f64,
        resting_at_destination: bool,
    ) -> Result<MeterDelta, LegacyNeedsError> {
        if !(0.0..=MAX_ELAPSED_SECONDS).contains(&elapsed) {
            return Err(LegacyNeedsError::Time);
        }
        if !self.valid() {
            return Err(LegacyNeedsError::Meters);
        }
        let hunger = accumulate(
            &mut self.hunger,
            &mut self.hunger_remainder,
            elapsed / 750.0,
        );
        let energy = accumulate(
            &mut self.energy,
            &mut self.energy_remainder,
            elapsed
                * if resting_at_destination {
                    1.0 / 180.0
                } else {
                    -1.0 / 1400.0
                },
        );
        Ok(MeterDelta { hunger, energy })
    }
}

/// Both writes round as f32. Casting the bounded finite accumulator to i32
/// truncates toward zero, as Math.trunc did in the reference.
fn accumulate(value: &mut u8, remainder: &mut f32, increment: f64) -> i32 {
    *remainder = (f64::from(*remainder) + increment) as f32;
    let delta = *remainder as i32;
    if delta != 0 {
        *value = (i32::from(*value) + delta).clamp(0, 100) as u8;
        *remainder = (f64::from(*remainder) - f64::from(delta)) as f32;
    }
    delta
}

/// Typed state for a standalone consumer. No route, health, social state,
/// needs priority, or persistence container is assumed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegacyNeedsCheckpoint {
    pub last_update: f64,
    pub meters: GameplayMeters,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegacyNeedsStep {
    pub elapsed: f64,
    pub delta: MeterDelta,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegacyNeeds {
    state: LegacyNeedsCheckpoint,
}

impl LegacyNeeds {
    pub fn new(now: f64, hunger: u8, energy: u8) -> Result<Self, LegacyNeedsError> {
        Self::from_checkpoint(LegacyNeedsCheckpoint {
            last_update: now,
            meters: GameplayMeters {
                hunger,
                energy,
                hunger_remainder: 0.0,
                energy_remainder: 0.0,
            },
        })
    }

    pub fn from_checkpoint(state: LegacyNeedsCheckpoint) -> Result<Self, LegacyNeedsError> {
        if !state.last_update.is_finite() || state.last_update < 0.0 {
            return Err(LegacyNeedsError::Time);
        }
        if !state.meters.valid() {
            return Err(LegacyNeedsError::Meters);
        }
        Ok(Self { state })
    }

    pub fn checkpoint(&self) -> LegacyNeedsCheckpoint {
        self.state
    }

    /// Advance on the supplied simulation clock. A long jump applies at
    /// most one day's gameplay change but records the full observation time.
    pub fn step(
        &mut self,
        now: f64,
        resting_at_destination: bool,
    ) -> Result<LegacyNeedsStep, LegacyNeedsError> {
        if !now.is_finite() || now < self.state.last_update {
            return Err(LegacyNeedsError::Time);
        }
        let elapsed = (now - self.state.last_update).min(MAX_ELAPSED_SECONDS);
        let delta = self
            .state
            .meters
            .advance_elapsed(elapsed, resting_at_destination)?;
        self.state.last_update = now;
        Ok(LegacyNeedsStep { elapsed, delta })
    }
}
