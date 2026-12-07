//! Fictional, isolated redistribution of an arbitrary quantity between A and B.
//!
//! The model is `dA/dt = -k_ab A + k_ba B` and `dB/dt = -dA/dt`, where
//! rates are reciprocal simulation milliseconds. For fixed rates, total
//! `T = A + B` is conserved, equilibrium A is `T k_ba / (k_ab + k_ba)`,
//! and displacement from equilibrium decays as `exp(-(k_ab + k_ba)t)`.
//! The implementation uses the closed form, not a discrete Euler update.
//! Quantities are dimensionless model units: no physiological interpretation,
//! clinical use, or guarantees of bit-identical floating-point on all targets.

use crate::units::positive_part;
use crate::units::{ElapsedMs, StepMs};

/// Invalid configuration or an unrepresentable transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedistributionError {
    /// Each rate and their sum must be finite and strictly positive.
    InvalidRate,
    /// Quantities must be finite and nonnegative, with a finite total.
    InvalidQuantity,
    /// The new clock position cannot be represented in milliseconds.
    TimeOverflow,
    /// The rate-duration product is outside the finite numeric range.
    NumericOverflow,
}

/// Immutable reciprocal-millisecond rates, validated on construction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExchangeRates {
    combined: f64,
    equilibrium_fraction_a: f64,
}

impl ExchangeRates {
    /// Build a pair of finite positive rates, A-to-B and B-to-A.
    pub fn from_per_millisecond(a_to_b: f64, b_to_a: f64) -> Result<Self, RedistributionError> {
        let combined = a_to_b + b_to_a;
        if !(a_to_b.is_finite()
            && b_to_a.is_finite()
            && a_to_b > 0.0
            && b_to_a > 0.0
            && combined.is_finite())
        {
            return Err(RedistributionError::InvalidRate);
        }
        Ok(Self {
            combined,
            equilibrium_fraction_a: b_to_a / combined,
        })
    }
}

/// State of the two-compartment toy model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RedistributionDemo {
    rates: ExchangeRates,
    total: f64,
    quantity_a: f64,
    elapsed: ElapsedMs,
}

impl RedistributionDemo {
    /// Start at zero time with nonnegative quantities in arbitrary units.
    pub fn new(
        rates: ExchangeRates,
        quantity_a: f64,
        quantity_b: f64,
    ) -> Result<Self, RedistributionError> {
        let total = quantity_a + quantity_b;
        if !(quantity_a.is_finite()
            && quantity_b.is_finite()
            && quantity_a >= 0.0
            && quantity_b >= 0.0
            && total.is_finite())
        {
            return Err(RedistributionError::InvalidQuantity);
        }
        Ok(Self {
            rates,
            total: positive_part(total),
            quantity_a: positive_part(quantity_a),
            elapsed: ElapsedMs::ZERO,
        })
    }

    /// Return the immutable total.
    #[must_use]
    pub const fn total(&self) -> f64 {
        self.total
    }

    /// Return the current amounts in A and B.
    #[must_use]
    pub fn quantities(&self) -> (f64, f64) {
        (self.quantity_a, self.total - self.quantity_a)
    }

    /// Return elapsed simulation time.
    #[must_use]
    pub const fn elapsed(&self) -> ElapsedMs {
        self.elapsed
    }

    /// Apply the analytic transition. On error, no quantity or time changes.
    pub fn advance(&mut self, step: StepMs) -> Result<(), RedistributionError> {
        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(RedistributionError::TimeOverflow)?;
        let scaled_duration = self.rates.combined * step.as_millis() as f64;
        if !scaled_duration.is_finite() {
            return Err(RedistributionError::NumericOverflow);
        }
        let equilibrium = self.total * self.rates.equilibrium_fraction_a;
        // exp_m1 retains small changes when exp(-x) would round to 1.
        let fraction = -(-scaled_duration).exp_m1();
        let next_a = (equilibrium - self.quantity_a).mul_add(fraction, self.quantity_a);
        if !next_a.is_finite() {
            return Err(RedistributionError::NumericOverflow);
        }
        // The exact transition is a convex interpolation; restrict float
        // rounding to that same closed interval.
        self.quantity_a = next_a.clamp(
            self.quantity_a.min(equilibrium),
            self.quantity_a.max(equilibrium),
        );
        self.elapsed = elapsed;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{ExchangeRates, RedistributionDemo, RedistributionError};
    use crate::units::{ElapsedMs, StepMs};

    fn toy(a: f64, b: f64) -> RedistributionDemo {
        RedistributionDemo::new(ExchangeRates::from_per_millisecond(0.2, 0.3).unwrap(), a, b)
            .unwrap()
    }

    fn step(millis: u64) -> StepMs {
        StepMs::from_millis(millis).unwrap()
    }

    #[test]
    fn conserves_total_and_remains_nonnegative_from_either_edge() {
        for (start_a, start_b) in [(0.0, 10.0), (10.0, 0.0), (0.0, 0.0)] {
            let mut model = toy(start_a, start_b);
            for _ in 0..30 {
                model.advance(step(1)).unwrap();
                let (a, b) = model.quantities();
                assert!(a >= 0.0 && b >= 0.0);
                assert!((a + b - (start_a + start_b)).abs() <= 1e-14);
                assert_eq!(model.total(), start_a + start_b);
            }
        }
    }

    #[test]
    fn exact_equilibrium_and_analytic_split_agreement() {
        let mut equilibrium = toy(6.0, 4.0);
        equilibrium.advance(step(7)).unwrap();
        assert_eq!(equilibrium.quantities(), (6.0, 4.0));
        let mut whole = toy(1.0, 9.0);
        let mut split = whole;
        whole.advance(step(7)).unwrap();
        split.advance(step(2)).unwrap();
        split.advance(step(5)).unwrap();
        let expected = 6.0 - 5.0 * (-3.5_f64).exp();
        assert!((whole.quantities().0 - expected).abs() < 1e-14);
        assert!((whole.quantities().0 - split.quantities().0).abs() < 1e-14);
        assert_eq!(whole.elapsed(), split.elapsed());
    }

    #[test]
    fn malformed_parameters_and_failed_transitions_are_rejected() {
        for invalid in [0.0, -0.5, f64::INFINITY, f64::NAN] {
            assert_eq!(
                ExchangeRates::from_per_millisecond(invalid, 1.0),
                Err(RedistributionError::InvalidRate)
            );
            assert_eq!(
                ExchangeRates::from_per_millisecond(1.0, invalid),
                Err(RedistributionError::InvalidRate)
            );
        }
        assert_eq!(
            ExchangeRates::from_per_millisecond(f64::MAX, f64::MAX),
            Err(RedistributionError::InvalidRate)
        );
        let rates = ExchangeRates::from_per_millisecond(1.0, 1.0).unwrap();
        for (a, b) in [
            (-1.0, 0.0),
            (0.0, f64::INFINITY),
            (f64::NAN, 1.0),
            (f64::MAX, f64::MAX),
        ] {
            assert_eq!(
                RedistributionDemo::new(rates, a, b),
                Err(RedistributionError::InvalidQuantity)
            );
        }
        let high = ExchangeRates::from_per_millisecond(f64::MAX / 2.0, f64::MAX / 2.0).unwrap();
        let mut model = RedistributionDemo::new(high, 1.0, 0.0).unwrap();
        let before = model;
        assert_eq!(
            model.advance(step(2)),
            Err(RedistributionError::NumericOverflow)
        );
        assert_eq!(model, before);
        let mut clock = toy(1.0, 0.0);
        clock.advance(step(u64::MAX)).unwrap();
        let before = clock;
        assert_eq!(clock.elapsed(), ElapsedMs::from_millis(u64::MAX));
        assert_eq!(
            clock.advance(step(1)),
            Err(RedistributionError::TimeOverflow)
        );
        assert_eq!(clock, before);
    }
}
