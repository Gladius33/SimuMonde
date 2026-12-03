//! Legacy abstract needs, not a physiological or clinical model.

use crate::LegacyPopulation;

#[cfg(feature = "physiology")]
pub use simumonde_legacy_needs as legacy_gameplay;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeedsError {
    InvalidSlot,
    InvalidTime,
}

/// External activity context. Decisions and navigation are separate components.
#[derive(Debug, Clone, Copy)]
pub struct ActivityContext {
    pub resting_at_destination: bool,
    pub socialising_at_destination: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NeedsDelta {
    pub elapsed: f64,
    #[cfg(feature = "physiology")]
    pub hunger: i32,
    #[cfg(feature = "physiology")]
    pub energy: i32,
    #[cfg(feature = "social")]
    pub social: i32,
}

// Round the accumulator to f32 on both writes, matching Float32Array.
#[cfg(feature = "social")]
fn accumulate(value: &mut u8, remainder: &mut f32, increment: f64) -> i32 {
    *remainder = (f64::from(*remainder) + increment) as f32;
    let delta = remainder.trunc() as i32;
    if delta != 0 {
        *value = (i32::from(*value) + delta).clamp(0, 100) as u8;
        *remainder = (f64::from(*remainder) - f64::from(delta)) as f32;
    }
    delta
}

impl LegacyPopulation {
    /// Advance selected needs once, after movement/decisions have determined context.
    /// The common timestamp is updated exactly once for all enabled needs.
    /// Reject backwards/non-finite time instead of rewinding the timestamp.
    pub fn advance_needs(
        &mut self,
        slot: usize,
        now: f64,
        context: ActivityContext,
    ) -> Result<NeedsDelta, NeedsError> {
        if slot >= self.count() {
            return Err(NeedsError::InvalidSlot);
        }
        if !now.is_finite() || now < self.last_update[slot] {
            return Err(NeedsError::InvalidTime);
        }
        let elapsed = (now - self.last_update[slot]).min(86_400.0);
        #[cfg(feature = "physiology")]
        let legacy = {
            let mut meters = legacy_gameplay::GameplayMeters {
                hunger: self.hunger[slot],
                energy: self.energy[slot],
                hunger_remainder: self.hunger_acc[slot],
                energy_remainder: self.energy_acc[slot],
            };
            let delta = meters
                .advance_elapsed(elapsed, context.resting_at_destination)
                .expect("validated owned legacy meters and capped elapsed time");
            self.hunger[slot] = meters.hunger;
            self.energy[slot] = meters.energy;
            self.hunger_acc[slot] = meters.hunger_remainder;
            self.energy_acc[slot] = meters.energy_remainder;
            delta
        };
        #[cfg(feature = "social")]
        let social = accumulate(
            &mut self.social[slot],
            &mut self.social_acc[slot],
            elapsed
                * if context.socialising_at_destination {
                    1.0 / 180.0
                } else {
                    -1.0 / 1500.0
                },
        );
        #[cfg(all(feature = "social", feature = "navigation"))]
        if context.socialising_at_destination {
            self.record_household_meeting(slot, social);
        }
        // A settled rest with a recovered abstract energy meter defers the
        // next choice by 400 simulated seconds. Do not extend an in-flight
        // return-home trip, or treat a meter exactly at 90 as recovered.
        #[cfg(all(feature = "physiology", feature = "behavior"))]
        if context.resting_at_destination && self.energy[slot] > 90 {
            self.next_decision[slot] = now + 400.0;
        }
        // A fulfilled social visit becomes eligible for reconsideration at
        // the next scheduled decision pass. Travelling alone cannot do this.
        #[cfg(all(feature = "social", feature = "behavior"))]
        if context.socialising_at_destination && self.social[slot] > 85 {
            self.next_decision[slot] = now;
        }
        self.last_update[slot] = now;
        Ok(NeedsDelta {
            elapsed,
            #[cfg(feature = "physiology")]
            hunger: legacy.hunger,
            #[cfg(feature = "physiology")]
            energy: legacy.energy,
            #[cfg(feature = "social")]
            social,
        })
    }
}
