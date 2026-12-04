//! Exact comparison witnesses for reconstructing a bounded fictional Pulse run.
//! Observational equality is not serialized engine state or clinical validation.
mod codec;
mod file;
pub use codec::{InvalidPrefixRecord, MAX_PREFIX_RECORD_BYTES};
pub use file::PrefixFileError;

use crate::{
    warm::WarmObservation,
    warm_session::{WarmInitialObservation, WarmSession},
};

#[derive(Clone, Debug)]
pub struct WarmBaseline {
    native_revision: String,
    clock_seconds: f64,
    initial: Option<WarmInitialObservation>,
}

impl WarmBaseline {
    pub fn from_session(session: &WarmSession) -> Self {
        Self {
            native_revision: session.native_revision().into(),
            clock_seconds: session.starting_clock_seconds(),
            initial: session.initial_observation(),
        }
    }

    pub fn agrees_exactly(&self, rhs: &Self) -> bool {
        self.native_revision == rhs.native_revision
            && self.clock_seconds.to_bits() == rhs.clock_seconds.to_bits()
            && same_initial(self.initial, rhs.initial)
    }
}

fn same_initial(a: Option<WarmInitialObservation>, b: Option<WarmInitialObservation>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.condition.kind == b.condition.kind
                && a.condition.model_parameter.to_bits() == b.condition.model_parameter.to_bits()
                && a.modeled_hemoglobin_mass_g.to_bits() == b.modeled_hemoglobin_mass_g.to_bits()
                && a.modeled_hematocrit_fraction.to_bits()
                    == b.modeled_hematocrit_fraction.to_bits()
        }
        _ => false,
    }
}

/// Compares the actual model receipt, ignoring execution time spent by the host.
pub fn same_observed_warm_step(left: WarmObservation, right: WarmObservation) -> bool {
    left.end_ms == right.end_ms
        && left.normalized_level.to_bits() == right.normalized_level.to_bits()
        && left.observation.simulation_seconds.to_bits()
            == right.observation.simulation_seconds.to_bits()
        && left.observation.heart_rate_per_min.to_bits()
            == right.observation.heart_rate_per_min.to_bits()
        && left.observation.breaths_per_min.to_bits() == right.observation.breaths_per_min.to_bits()
}

/// A bounded transcript held by the caller. The buffers contain only the
/// declared synthetic profile/condition and verified steps, not native state.
#[derive(Clone, Debug)]
pub struct WarmPrefix {
    profile: crate::SyntheticProfile,
    condition: Option<crate::conditions::InitialCondition>,
    baseline: WarmBaseline,
    observed: Vec<crate::warm::WarmObservation>,
}

impl WarmPrefix {
    pub fn observed_steps(&self) -> &[WarmObservation] {
        &self.observed
    }
}

#[derive(Debug)]
pub enum ReconstructionError {
    Native(crate::SimulationError),
    BaselineDiffers,
    PrefixDiffers { step: usize },
}

impl From<crate::SimulationError> for ReconstructionError {
    fn from(error: crate::SimulationError) -> Self {
        Self::Native(error)
    }
}

/// A live owner with a record of only its acknowledged steps. Saving a copy
/// of the prefix does not store or expose a native checkpoint.
pub struct RecordedWarmSession {
    session: WarmSession,
    prefix: WarmPrefix,
}

fn open_from_request(
    provider: &crate::Pulse440,
    profile: crate::SyntheticProfile,
    condition: Option<crate::conditions::InitialCondition>,
) -> Result<WarmSession, crate::SimulationError> {
    match condition {
        Some(condition) => provider.open_conditioned_warm_session(profile, condition),
        None => provider.open_warm_session(profile),
    }
}

impl RecordedWarmSession {
    pub fn open(
        provider: &crate::Pulse440,
        profile: crate::SyntheticProfile,
        condition: Option<crate::conditions::InitialCondition>,
    ) -> Result<Self, crate::SimulationError> {
        let session = open_from_request(provider, profile, condition)?;
        let prefix = WarmPrefix {
            profile,
            condition,
            baseline: WarmBaseline::from_session(&session),
            observed: Vec::new(),
        };
        Ok(Self { session, prefix })
    }

    pub(crate) fn starting_clock_seconds(&self) -> f64 {
        self.session.starting_clock_seconds()
    }

    pub(crate) fn native_revision(&self) -> &str {
        self.session.native_revision()
    }

    pub(crate) fn initial_observation(&self) -> Option<WarmInitialObservation> {
        self.session.initial_observation()
    }

    pub fn advance(
        &mut self,
        step: crate::warm::WarmStep,
    ) -> Result<WarmObservation, crate::SimulationError> {
        let proof = self.session.advance(step)?;
        self.prefix.observed.push(proof);
        Ok(proof)
    }

    pub fn prefix(&self) -> WarmPrefix {
        self.prefix.clone()
    }

    /// Initialize a fresh native runtime, verify model identity and markers,
    /// then replay the known accepted prefix. On the first difference return
    /// no usable handle; the native worker is dropped and reaped.
    pub fn reconstruct(
        provider: &crate::Pulse440,
        prefix: &WarmPrefix,
    ) -> Result<Self, ReconstructionError> {
        let mut recorded = Self::open(provider, prefix.profile, prefix.condition)?;
        if !recorded.prefix.baseline.agrees_exactly(&prefix.baseline) {
            return Err(ReconstructionError::BaselineDiffers);
        }
        for (index, expected) in prefix.observed.iter().enumerate() {
            let got = recorded.advance(crate::warm::WarmStep {
                end_ms: expected.end_ms,
                normalized_level: expected.normalized_level,
            })?;
            if !same_observed_warm_step(*expected, got) {
                return Err(ReconstructionError::PrefixDiffers { step: index + 1 });
            }
        }
        Ok(recorded)
    }

    pub fn finish(self) -> Result<(), crate::SimulationError> {
        self.session.finish()
    }

    pub fn abort(self) {
        self.session.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Observation,
        conditions::{ConditionKind, InitialCondition},
    };

    #[test]
    fn actual_initial_model_marker_and_identity_are_checked() {
        let marker = WarmInitialObservation {
            condition: InitialCondition {
                kind: ConditionKind::ChronicAnemia,
                model_parameter: 0.15,
            },
            modeled_hemoglobin_mass_g: 710.0,
            modeled_hematocrit_fraction: 0.44,
        };
        let baseline = WarmBaseline {
            native_revision: "5e29e5b".into(),
            clock_seconds: 12.0,
            initial: Some(marker),
        };
        let mut other = baseline.clone();
        assert!(baseline.agrees_exactly(&other));
        other.initial.as_mut().unwrap().modeled_hematocrit_fraction = 0.44_f64.next_up();
        assert!(!baseline.agrees_exactly(&other));
        other = baseline.clone();
        other.initial = None;
        assert!(!baseline.agrees_exactly(&other));
        other = baseline.clone();
        other.native_revision = "6c0843d".into();
        assert!(!baseline.agrees_exactly(&other));
    }

    #[test]
    fn observations_allow_different_host_time_but_not_one_bit_model_drift() {
        let a = WarmObservation {
            end_ms: 1000,
            normalized_level: 0.15,
            observation: Observation {
                simulation_seconds: 13.0,
                heart_rate_per_min: 61.0,
                breaths_per_min: 15.0,
            },
            apply_and_advance_us: 30,
        };
        let mut other = a;
        other.apply_and_advance_us = 100;
        assert!(same_observed_warm_step(a, other));
        other.observation.breaths_per_min = 15_f64.next_up();
        assert!(!same_observed_warm_step(a, other));
    }
}
