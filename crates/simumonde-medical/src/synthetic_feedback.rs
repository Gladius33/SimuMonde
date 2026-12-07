//! Memoryless zero-target feedback for a fictional passive benchmark.
//!
//! Given a signed prior excursion in L, form the correction by multiplying
//! it by the gain in cmH₂O/L. Clamp only the correction to the symmetric
//! configured limit in cmH₂O and subtract it from the supplied disturbance.
//! The magnitude bounds are software limits for this synthetic calculation,
//! not settings for people or equipment. This is not a clinical controller
//! or a treatment or equipment recommendation.

use crate::respiratory_mechanics::HeldAirwayPressure;
use crate::units::positive_part;

/// Largest accepted fictional gain in cmH₂O/L.
pub const MAX_FEEDBACK_GAIN_CMH2O_PER_L: f64 = 1e6;
/// Largest accepted fictional correction magnitude in cmH₂O.
pub const MAX_FEEDBACK_CORRECTION_CMH2O: f64 = 1e6;

/// Invalid synthetic parameters, observation, or unrepresentable transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeedbackError {
    Gain,
    MaxCorrection,
    Observation,
    NonFiniteTransition,
}

/// Validated, memoryless feedback configuration for the synthetic model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feedback {
    gain: f64,
    max_correction_cmh2o: f64,
}

impl Feedback {
    /// Require finite, nonnegative gain and finite, nonnegative correction cap.
    pub fn new(gain: f64, max_correction_cmh2o: f64) -> Result<Self, FeedbackError> {
        if !(0.0..=MAX_FEEDBACK_GAIN_CMH2O_PER_L).contains(&gain) {
            return Err(FeedbackError::Gain);
        }
        if !(0.0..=MAX_FEEDBACK_CORRECTION_CMH2O).contains(&max_correction_cmh2o) {
            return Err(FeedbackError::MaxCorrection);
        }
        Ok(Self {
            gain: positive_part(gain),
            max_correction_cmh2o: positive_part(max_correction_cmh2o),
        })
    }

    /// Form a held command from the previous observation and current disturbance.
    ///
    /// Nonfinite input or intermediate arithmetic is an error even if a
    /// configured limit could otherwise mask it. If there is no correction,
    /// return the original command exactly (including signed zero).
    pub fn command(
        self,
        disturbance: HeldAirwayPressure,
        observed_excursion_l: f64,
    ) -> Result<HeldAirwayPressure, FeedbackError> {
        if !observed_excursion_l.is_finite() {
            return Err(FeedbackError::Observation);
        }
        let raw_correction = self.gain * observed_excursion_l;
        if !raw_correction.is_finite() {
            return Err(FeedbackError::NonFiniteTransition);
        }
        let correction =
            raw_correction.clamp(-self.max_correction_cmh2o, self.max_correction_cmh2o);
        if correction == 0.0 {
            return Ok(disturbance);
        }
        HeldAirwayPressure::from_cmh2o(disturbance.get() - correction)
            .map_err(|_| FeedbackError::NonFiniteTransition)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressure(value: f64) -> HeldAirwayPressure {
        HeldAirwayPressure::from_cmh2o(value).unwrap()
    }

    #[test]
    fn signs_and_only_the_correction_is_clamped() {
        let feedback = Feedback::new(2.0, 3.0).unwrap();
        for (excursion, expected) in [(1.0, 8.0), (-1.0, 12.0), (5.0, 7.0), (-5.0, 13.0)] {
            assert_eq!(
                feedback.command(pressure(10.0), excursion).unwrap(),
                pressure(expected)
            );
        }
    }

    #[test]
    fn no_correction_is_bit_exact_for_both_zero_signs() {
        for original in [0.0_f64, -0.0, 10.0] {
            for (feedback, observed) in [
                (Feedback::new(0.0, 2.0).unwrap(), f64::MAX),
                (Feedback::new(1.0, 0.0).unwrap(), 10.0),
                (Feedback::new(1.0, 2.0).unwrap(), 0.0),
            ] {
                assert_eq!(
                    feedback
                        .command(pressure(original), observed)
                        .unwrap()
                        .get()
                        .to_bits(),
                    original.to_bits()
                );
            }
        }
    }

    #[test]
    fn rejects_bad_configuration_observation_and_arithmetic_overflow() {
        for invalid in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.1,
            1_000_001.0,
        ] {
            assert_eq!(Feedback::new(invalid, 1.0), Err(FeedbackError::Gain));
            assert_eq!(
                Feedback::new(1.0, invalid),
                Err(FeedbackError::MaxCorrection)
            );
        }
        let enabled = Feedback::new(2.0, 0.0).unwrap();
        let disabled = Feedback::new(0.0, 0.0).unwrap();
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                disabled.command(pressure(0.0), invalid),
                Err(FeedbackError::Observation)
            );
        }
        assert_eq!(
            enabled.command(pressure(0.0), f64::MAX),
            Err(FeedbackError::NonFiniteTransition)
        );
    }

    #[test]
    fn permits_exact_bounds_and_distinguishes_values_either_side_of_clamp() {
        let config =
            Feedback::new(MAX_FEEDBACK_GAIN_CMH2O_PER_L, MAX_FEEDBACK_CORRECTION_CMH2O).unwrap();
        let inside = config.command(pressure(0.0), 0.999_999).unwrap().get();
        let outside = config.command(pressure(0.0), 1.000_001).unwrap().get();
        assert_eq!(inside, -999_999.0);
        assert_eq!(outside, -1_000_000.0);
    }
}
