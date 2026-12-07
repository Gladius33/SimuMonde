//! A mathematical two-threshold switch for an isolated fictional bench.
//!
//! The input is the previous committed signed total air excursion. The
//! state selects which threshold applies, then the newly selected state
//! determines a fixed subtraction on the next held command. This is not
//! a physiological, equipment, or therapeutic rule, or a stability proof.

use crate::units::positive_part;
use crate::{
    chest_wall_mechanics::{MAX_CHEST_WALL_DRIVE_CMH2O, MAX_CHEST_WALL_EXCURSION_L},
    respiratory_mechanics::HeldAirwayPressure,
    synthetic_feedback::MAX_FEEDBACK_CORRECTION_CMH2O,
};

/// Bound from the two synthetic air-store excursion limits, in L.
pub const MAX_GATE_TOTAL_AIR_L: f64 = 2.0 * MAX_CHEST_WALL_EXCURSION_L;

/// The state carried explicitly from the previous held interval.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GateState {
    Idle,
    Engaged,
}

/// Invalid gate configuration, observation, or synthetic command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReciprocalVolumeGateError {
    Thresholds,
    Correction,
    Observation,
    AuthoredCommand,
    CommandRange,
}

/// A reusable immutable hysteresis policy for the fictional exercise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReciprocalVolumeGate {
    lower_l: f64,
    upper_l: f64,
    correction_cmh2o: f64,
}

impl ReciprocalVolumeGate {
    /// Define finite ordered thresholds and a nonnegative bounded subtraction.
    pub fn new(
        lower_l: f64,
        upper_l: f64,
        correction_cmh2o: f64,
    ) -> Result<Self, ReciprocalVolumeGateError> {
        use ReciprocalVolumeGateError as Error;

        let limits = -MAX_GATE_TOTAL_AIR_L..=MAX_GATE_TOTAL_AIR_L;
        if !limits.contains(&lower_l) || !limits.contains(&upper_l) || lower_l >= upper_l {
            return Err(Error::Thresholds);
        }
        if !(0.0..=MAX_FEEDBACK_CORRECTION_CMH2O).contains(&correction_cmh2o) {
            return Err(Error::Correction);
        }
        Ok(Self {
            lower_l,
            upper_l,
            correction_cmh2o: positive_part(correction_cmh2o),
        })
    }

    /// Return the exact lower, upper, and correction parameters in that order.
    #[must_use]
    pub const fn parameters(self) -> [f64; 3] {
        [self.lower_l, self.upper_l, self.correction_cmh2o]
    }

    /// Compute the next state and held command from an already committed reading.
    ///
    /// An idle gate engages at or above the upper threshold. An engaged
    /// gate releases at or below the lower threshold. Within the open
    /// band it remembers the supplied state. No candidate is returned on
    /// an invalid observation or command.
    pub fn command(
        self,
        state: GateState,
        observed_total_air_l: f64,
        authored: HeldAirwayPressure,
    ) -> Result<(GateState, HeldAirwayPressure), ReciprocalVolumeGateError> {
        use ReciprocalVolumeGateError as Error;

        if !(-MAX_GATE_TOTAL_AIR_L..=MAX_GATE_TOTAL_AIR_L).contains(&observed_total_air_l) {
            return Err(Error::Observation);
        }
        let limits = -MAX_CHEST_WALL_DRIVE_CMH2O..=MAX_CHEST_WALL_DRIVE_CMH2O;
        if !limits.contains(&authored.get()) {
            return Err(Error::AuthoredCommand);
        }
        let next = match state {
            GateState::Idle if observed_total_air_l >= self.upper_l => GateState::Engaged,
            GateState::Engaged if observed_total_air_l <= self.lower_l => GateState::Idle,
            _ => state,
        };
        if next == GateState::Idle || self.correction_cmh2o == 0.0 {
            return Ok((next, authored));
        }
        let corrected = authored.get() - self.correction_cmh2o;
        if !limits.contains(&corrected) {
            return Err(Error::CommandRange);
        }
        let command = HeldAirwayPressure::from_cmh2o(corrected).map_err(|_| Error::CommandRange)?;
        Ok((next, command))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use GateState::{Engaged, Idle};
    use ReciprocalVolumeGateError as Error;

    fn pressure(value: f64) -> HeldAirwayPressure {
        HeldAirwayPressure::from_cmh2o(value).unwrap()
    }

    #[test]
    fn exact_edges_and_direction_keep_the_hysteresis_band() {
        let gate = ReciprocalVolumeGate::new(-1.0, 2.0, 0.25).unwrap();
        for (prior, observed, next, expected) in [
            (Idle, -1.0, Idle, 1.0),
            (Idle, 1.999, Idle, 1.0),
            (Idle, 2.0, Engaged, 0.75),
            (Engaged, 2.0, Engaged, 0.75),
            (Engaged, 0.0, Engaged, 0.75),
            (Engaged, -0.999, Engaged, 0.75),
            (Engaged, -1.0, Idle, 1.0),
        ] {
            assert_eq!(
                gate.command(prior, observed, pressure(1.0)),
                Ok((next, pressure(expected)))
            );
        }
    }

    #[test]
    fn state_still_switches_with_exact_zero_subtraction() {
        let gate = ReciprocalVolumeGate::new(-1.0, 1.0, -0.0).unwrap();
        for (prior, observed, expected) in [(Idle, 1.0, Engaged), (Engaged, -1.0, Idle)] {
            let (next, applied) = gate.command(prior, observed, pressure(-0.0)).unwrap();
            assert_eq!(next, expected);
            assert_eq!(applied.get().to_bits(), (-0.0_f64).to_bits());
        }
    }

    #[test]
    fn rejects_invalid_bounds_and_distinguishes_corrected_range() {
        for (lower, upper) in [(1.0, 1.0), (2.0, 1.0), (f64::NAN, 1.0), (-f64::MAX, 1.0)] {
            assert_eq!(
                ReciprocalVolumeGate::new(lower, upper, 0.0),
                Err(Error::Thresholds)
            );
        }
        for correction in [-1.0, f64::INFINITY, MAX_FEEDBACK_CORRECTION_CMH2O + 1.0] {
            assert_eq!(
                ReciprocalVolumeGate::new(-1.0, 1.0, correction),
                Err(Error::Correction)
            );
        }
        let gate =
            ReciprocalVolumeGate::new(-MAX_GATE_TOTAL_AIR_L, MAX_GATE_TOTAL_AIR_L, 1.0).unwrap();
        assert_eq!(
            gate.command(Idle, f64::NAN, pressure(0.0)),
            Err(Error::Observation)
        );
        assert_eq!(
            gate.command(Idle, f64::MAX, pressure(0.0)),
            Err(Error::Observation)
        );
        assert_eq!(
            gate.command(Idle, 0.0, pressure(f64::MAX)),
            Err(Error::AuthoredCommand)
        );
        assert_eq!(
            gate.command(
                Idle,
                MAX_GATE_TOTAL_AIR_L,
                pressure(-MAX_CHEST_WALL_DRIVE_CMH2O)
            ),
            Err(Error::CommandRange)
        );
    }
}
