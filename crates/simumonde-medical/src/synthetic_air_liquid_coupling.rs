//! An invented signed-volume-to-flow rule for an isolated synthetic example.
//!
//! The rule reads two prior committed volume excursions, adds them in L,
//! takes only the positive part, and scales that number by a configured
//! coefficient in (mL/s)/L. It reduces a separately prescribed flow by at
//! most the configured cap and the available flow. All values are fictional
//! boundary-command quantities, not data about people or a rule for devices
//! or clinical use.

use crate::arterial_reservoir::FlowMlPerS;
use crate::units::positive_part;

/// Invalid numeric input or an unrepresentable intermediate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyntheticCouplingError {
    InvalidGain,
    NonFiniteExcursion { index: usize },
    AggregateOverflow,
    ReductionOverflow,
}

/// Immutable coefficient and maximum synthetic reduction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntheticCouplingLaw {
    gain_ml_per_s_per_l: f64,
    max_reduction: FlowMlPerS,
}

/// Computed result, with the original prescribed flow kept separate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CouplingDecision {
    pub prior_total_excursion_l: f64,
    pub prescribed: FlowMlPerS,
    pub effective: FlowMlPerS,
    /// The bounded synthetic reduction before floating-point subtraction.
    pub reduction: FlowMlPerS,
}

impl SyntheticCouplingLaw {
    /// Validate a finite, nonnegative coefficient.
    pub fn new(
        gain_ml_per_s_per_l: f64,
        max_reduction: FlowMlPerS,
    ) -> Result<Self, SyntheticCouplingError> {
        if !gain_ml_per_s_per_l.is_finite() || gain_ml_per_s_per_l < 0.0 {
            return Err(SyntheticCouplingError::InvalidGain);
        }
        Ok(Self {
            gain_ml_per_s_per_l: positive_part(gain_ml_per_s_per_l),
            max_reduction,
        })
    }

    /// Apply the fictional rule to one prior committed pair.
    ///
    /// The signed sum is taken before the positive part. Overflow in that
    /// sum or in the unclipped reduction is an error, even if a zero gain
    /// or small reduction cap might otherwise hide it.
    pub fn apply(
        self,
        prior_excursions_l: [f64; 2],
        prescribed: FlowMlPerS,
    ) -> Result<CouplingDecision, SyntheticCouplingError> {
        for (index, value) in prior_excursions_l.into_iter().enumerate() {
            if !value.is_finite() {
                return Err(SyntheticCouplingError::NonFiniteExcursion { index });
            }
        }
        let total = prior_excursions_l[0] + prior_excursions_l[1];
        if !total.is_finite() {
            return Err(SyntheticCouplingError::AggregateOverflow);
        }
        let raw_reduction = self.gain_ml_per_s_per_l * positive_part(total);
        if !raw_reduction.is_finite() {
            return Err(SyntheticCouplingError::ReductionOverflow);
        }
        let reduction = raw_reduction
            .min(self.max_reduction.get())
            .min(prescribed.get());
        let effective = if reduction == 0.0 {
            prescribed
        } else {
            FlowMlPerS::new(prescribed.get() - reduction)
                .map_err(|_| SyntheticCouplingError::ReductionOverflow)?
        };
        Ok(CouplingDecision {
            prior_total_excursion_l: if total == 0.0 { 0.0 } else { total },
            prescribed,
            effective,
            reduction: FlowMlPerS::new(reduction)
                .map_err(|_| SyntheticCouplingError::ReductionOverflow)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow(value: f64) -> FlowMlPerS {
        FlowMlPerS::new(value).unwrap()
    }

    #[test]
    fn sums_signed_values_first_and_is_exactly_neutral_when_inactive() {
        let on = SyntheticCouplingLaw::new(1.0, flow(10.0)).unwrap();
        let off = SyntheticCouplingLaw::new(0.0, flow(10.0)).unwrap();
        let prescribed = flow(7.0);
        for (law, pair, expected_total) in [
            (on, [3.0, -3.0], 0.0),
            (on, [1.0, -2.0], -1.0),
            (off, [f64::MAX, 0.0], f64::MAX),
            (on, [-0.0, -0.0], 0.0),
        ] {
            let frame = law.apply(pair, prescribed).unwrap();
            assert_eq!(frame.prior_total_excursion_l, expected_total);
            if expected_total == 0.0 {
                assert_eq!(frame.prior_total_excursion_l.to_bits(), 0);
            }
            assert_eq!(frame.prescribed, prescribed);
            assert_eq!(frame.effective.get().to_bits(), prescribed.get().to_bits());
            assert_eq!(frame.reduction.get().to_bits(), 0);
        }
    }

    #[test]
    fn clips_against_each_bound_and_never_raises_the_flow() {
        let law = SyntheticCouplingLaw::new(2.0, flow(5.0)).unwrap();
        for (pair, prescribed, reduction, effective) in [
            ([1.5, -0.5], 7.0, 2.0, 5.0),
            ([2.5, 0.0], 7.0, 5.0, 2.0),
            ([3.0, 0.0], 7.0, 5.0, 2.0),
            ([3.0, 0.0], 4.0, 4.0, 0.0),
            ([3.0, 0.0], 0.0, 0.0, 0.0),
        ] {
            let decision = law.apply(pair, flow(prescribed)).unwrap();
            assert_eq!(decision.reduction, flow(reduction));
            assert_eq!(decision.effective, flow(effective));
            assert!(decision.effective.get() <= decision.prescribed.get());
            assert!(decision.reduction.get() <= decision.prescribed.get());
        }
    }

    #[test]
    fn rejects_nonfinite_values_and_unrepresentable_arithmetic_before_clipping() {
        for gain in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            assert_eq!(
                SyntheticCouplingLaw::new(gain, flow(0.0)),
                Err(SyntheticCouplingError::InvalidGain)
            );
        }
        let zero = SyntheticCouplingLaw::new(0.0, flow(0.0)).unwrap();
        assert_eq!(
            zero.apply([0.0, f64::NAN], flow(1.0)),
            Err(SyntheticCouplingError::NonFiniteExcursion { index: 1 })
        );
        for too_large in [[f64::MAX, f64::MAX], [-f64::MAX, -f64::MAX]] {
            assert_eq!(
                zero.apply(too_large, flow(1.0)),
                Err(SyntheticCouplingError::AggregateOverflow)
            );
        }
        let clipped = SyntheticCouplingLaw::new(2.0, flow(0.0)).unwrap();
        assert_eq!(
            clipped.apply([f64::MAX, 0.0], flow(0.0)),
            Err(SyntheticCouplingError::ReductionOverflow)
        );
    }
}
