//! Typed continuation of the scheduled behavior/social household visit slice.

use super::{MobilityWorld, NavigationCheckpoint, NavigationCheckpointError, Weather};
use crate::decision::Activity;
use simumonde_core::rng::LegacyRng;

#[path = "visit_file.rs"]
pub(super) mod file;
pub use file::HouseholdVisitFileError;

pub const HOUSEHOLD_VISIT_CHECKPOINT_VERSION: u16 = 2;
pub const REST_ENERGY_VERSION: u16 = 3;
pub const HOUSEHOLD_PLAYBACK_VERSION: u16 = 4;

pub(super) fn valid_saved_playback(rate: f64) -> bool {
    (0.25..8.0).contains(&rate)
}
/// Bound of the standalone ordinary social profile; other owners choose
/// their own explicit receiving population. This is not a wire change.
pub const MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HouseholdVisitRow {
    pub id: u32,
    pub home: [f32; 2],
    pub social: u8,
    pub social_remainder: f32,
    pub next_decision: f64,
    pub activity: u8,
}

/// Abstract historical gameplay energy, separate from clinical physiology.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndependentRestMeter {
    pub energy: u8,
    pub remainder: f32,
}

impl IndependentRestMeter {
    pub(super) fn valid(self) -> bool {
        self.energy <= 100 && self.remainder.is_finite() && self.remainder.abs() < 1.0
    }

    #[cfg(not(feature = "physiology"))]
    pub(super) fn update(&mut self, elapsed: f64, resting: bool) {
        let factor = if resting { 1.0 / 180.0 } else { -1.0 / 1400.0 };
        self.remainder = (f64::from(self.remainder) + elapsed * factor) as f32;
        let delta = self.remainder.trunc() as i32;
        self.energy = (i32::from(self.energy) + delta).clamp(0, 100) as u8;
        self.remainder = (f64::from(self.remainder) - f64::from(delta)) as f32;
    }
}

#[derive(Debug, Clone)]
pub struct HouseholdVisitCheckpoint {
    pub version: u16,
    pub navigation: NavigationCheckpoint,
    pub captured_tick: u64,
    pub captured_time: f64,
    pub weather: Weather,
    pub decision_rng: u32,
    pub household_bonds: Vec<u8>,
    pub visits: Vec<HouseholdVisitRow>,
    pub rest_energy: Option<Vec<IndependentRestMeter>>,
    /// A saved non-default playback setting, not wall-clock catch-up.
    pub saved_playback_rate: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HouseholdVisitError {
    Version,
    Clock,
    Population,
    Bond,
    RandomStream,
    Visit { slot: usize },
    Navigation(NavigationCheckpointError),
}

impl MobilityWorld {
    /// Default rate of the standalone household owner after a native reopen.
    #[must_use]
    pub fn household_playback_rate(&self) -> f64 {
        self.mobility.household_playback_rate.unwrap_or(8.0)
    }
    /// Capture navigation plus household bonds, social progress, visit
    /// activity, homes, next decision deadlines and the decision random
    /// stream at the same clock boundary. Weather is descriptive only.
    /// External decision inputs, jobs
    /// and other needs, services or economic/physiology columns are omitted.
    pub fn household_visit_checkpoint(&self) -> HouseholdVisitCheckpoint {
        let p = self.mobility().population();
        let visits = (0..p.count())
            .map(|slot| HouseholdVisitRow {
                id: p.agent_ids()[slot],
                home: [p.home_x[slot], p.home_y[slot]],
                social: p.social[slot],
                social_remainder: p.social_acc[slot],
                next_decision: p.next_decision[slot],
                activity: p.activity[slot],
            })
            .collect();
        HouseholdVisitCheckpoint {
            version: if self.mobility.household_playback_rate.is_some() {
                HOUSEHOLD_PLAYBACK_VERSION
            } else if self.mobility.rest_energy.is_some() {
                REST_ENERGY_VERSION
            } else {
                HOUSEHOLD_VISIT_CHECKPOINT_VERSION
            },
            navigation: self.navigation_checkpoint(),
            captured_tick: self.tick(),
            captured_time: self.time(),
            weather: self.weather(),
            decision_rng: p.rng_state(),
            household_bonds: p.household_trust().to_vec(),
            visits,
            rest_energy: self.mobility.rest_energy.clone(),
            saved_playback_rate: self.mobility.household_playback_rate,
        }
    }

    /// Check all social and clock fields before attempting the existing atomic
    /// navigation restore. On success, copying the validated columns cannot
    /// fail; on any error, neither component is published.
    pub fn restore_household_visit_checkpoint(
        &mut self,
        checkpoint: &HouseholdVisitCheckpoint,
    ) -> Result<(), HouseholdVisitError> {
        use HouseholdVisitError::{
            Bond, Clock, Navigation, Population, RandomStream, Version, Visit,
        };
        let rest = checkpoint.rest_energy.as_ref();
        if rest.is_some_and(|meters| {
            cfg!(feature = "physiology")
                || meters.len() != self.mobility().population().count()
                || meters.iter().any(|meter| !meter.valid())
        }) {
            return Err(Version);
        }
        match (
            checkpoint.version,
            checkpoint.saved_playback_rate,
            rest.is_some(),
        ) {
            (HOUSEHOLD_VISIT_CHECKPOINT_VERSION, None, false)
            | (REST_ENERGY_VERSION, None, true) => (),
            (HOUSEHOLD_PLAYBACK_VERSION, Some(rate), _) if valid_saved_playback(rate) => (),
            _ => return Err(Version),
        }
        if !checkpoint.captured_time.is_finite()
            || checkpoint.captured_time != checkpoint.navigation.time
            || checkpoint.captured_tick != checkpoint.navigation.tick
        {
            return Err(Clock);
        }
        if checkpoint.decision_rng == 0 {
            return Err(RandomStream);
        }
        let p = self.mobility().population();
        if checkpoint.visits.len() != p.count() {
            return Err(Population);
        }
        if checkpoint.household_bonds.len() != p.household_trust.len()
            || checkpoint.household_bonds.iter().any(|&value| value > 100)
        {
            return Err(Bond);
        }
        for (slot, (row, &expected_id)) in checkpoint.visits.iter().zip(p.agent_ids()).enumerate() {
            if row.id != expected_id {
                return Err(Population);
            }
            if !(0.0..=2400.0).contains(&row.home[0])
                || !(0.0..=1600.0).contains(&row.home[1])
                || row.social > 100
                || !row.social_remainder.is_finite()
                || row.social_remainder.abs() >= 1.0
                || !row.next_decision.is_finite()
                || row.next_decision < 0.0
                || !valid_activity(row.activity)
            {
                return Err(Visit { slot });
            }
        }

        self.restore_navigation_checkpoint(&checkpoint.navigation)
            .map_err(Navigation)?;
        let p = &mut self.mobility.population;
        p.household_trust
            .copy_from_slice(&checkpoint.household_bonds);
        p.rng = LegacyRng::from_state(checkpoint.decision_rng);
        for (slot, row) in checkpoint.visits.iter().enumerate() {
            [p.home_x[slot], p.home_y[slot]] = row.home;
            p.social[slot] = row.social;
            p.social_acc[slot] = row.social_remainder;
            p.next_decision[slot] = row.next_decision;
            p.activity[slot] = row.activity;
        }
        self.mobility
            .rest_energy
            .clone_from(&checkpoint.rest_energy);
        self.mobility.household_playback_rate = checkpoint.saved_playback_rate;
        self.set_weather(checkpoint.weather);
        Ok(())
    }
}

fn valid_activity(value: u8) -> bool {
    value == 0
        || [
            Activity::Work,
            Activity::Rest,
            Activity::Food,
            Activity::Care,
            Activity::Social,
        ]
        .into_iter()
        .any(|activity| value == activity as u8)
}

#[cfg(all(test, feature = "legacy-full"))]
#[path = "visit_checkpoint_tests.rs"]
mod tests;
