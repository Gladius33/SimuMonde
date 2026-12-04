//! A mathematical line of three equal fictional stores of inert tracer.
//!
//! The stores are well mixed and have unit volumes. Only adjacent stores
//! exchange; both edges have the same normalized conductance `k` in 1/s.
//! Amounts use arbitrary units. The generator is
//! `k * [[-1,1,0],[1,-2,1],[0,1,-1]]`. Its constant mode `[1,1,1]`
//! is preserved; `[1,0,-1]` and `[1,-2,1]` decay by `exp(-k*t)` and
//! `exp(-3*k*t)`, respectively. The implementation uses equivalent
//! nonnegative weights. Conservation and subdivision hold analytically;
//! floating-point results are subject to rounding, not exact equality.
//! This is an inert arithmetic example, not transport in any specific
//! substance, organism, device, or environment.

use crate::units::StepMs;

/// Deliberate numeric bounds for this inert demonstration, not reference values.
pub const MAX_AMOUNT: f64 = 1e6;
pub const MAX_CONDUCTANCE_PER_S: f64 = 1e6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ThreeStoreError {
    InvalidAmount { index: usize },
    InvalidConductance,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreeStore {
    amounts: [f64; 3],
}

impl ThreeStore {
    pub fn new(amounts: [f64; 3]) -> Result<Self, ThreeStoreError> {
        for (index, &amount) in amounts.iter().enumerate() {
            if !(0.0..=MAX_AMOUNT).contains(&amount) {
                return Err(ThreeStoreError::InvalidAmount { index });
            }
        }
        Ok(Self { amounts })
    }

    pub const fn amounts(self) -> [f64; 3] {
        self.amounts
    }

    /// Return the closed-form state after one positive held-rate step.
    pub fn advance(self, conductance_per_s: f64, step: StepMs) -> Result<Self, ThreeStoreError> {
        if !(0.0..=MAX_CONDUCTANCE_PER_S).contains(&conductance_per_s) {
            return Err(ThreeStoreError::InvalidConductance);
        }
        let [a, b, c] = self.amounts;
        if conductance_per_s == 0.0 || (a == b && b == c) {
            return Ok(self);
        }

        let seconds = (step.as_millis() as f64) / 1000.0;
        let x = conductance_per_s * seconds;
        let one_minus_e = -(-x).exp_m1();
        let adjacent = -(-3.0 * x).exp_m1() / 3.0;
        // The end-to-end entry (2 - 3e + e³)/6 equals (1 - e)²(e + 2)/6.
        // This form retains its small positive second-order contribution.
        let opposite = one_minus_e * one_minus_e * (2.0 + (-x).exp()) / 6.0;
        let outer_stays = 1.0 - (adjacent + opposite);
        let middle_stays = 1.0 - 2.0 * adjacent;
        let next = [
            outer_stays.mul_add(a, adjacent.mul_add(b, opposite * c)),
            middle_stays.mul_add(b, adjacent.mul_add(a, adjacent * c)),
            outer_stays.mul_add(c, adjacent.mul_add(b, opposite * a)),
        ];
        // A nonnegative weighted average never leaves the input range.
        // Clamp away possible endpoint rounding without altering the solver.
        let minimum = a.min(b).min(c);
        let maximum = a.max(b).max(c);
        Ok(Self {
            amounts: next.map(|amount| amount.clamp(minimum, maximum)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> StepMs {
        StepMs::from_millis(value).unwrap()
    }

    fn close(actual: f64, expected: f64) {
        let scale = 1.0_f64.max(actual.abs()).max(expected.abs());
        assert!(
            (actual - expected).abs() <= 16.0 * f64::EPSILON * scale,
            "{actual} != {expected}"
        );
    }

    #[test]
    fn hand_checked_modes_conserve_amount_and_stay_nonnegative() {
        let original = ThreeStore::new([48.0, 0.0, 0.0]).unwrap();
        let rate = core::f64::consts::LN_2;
        let next = original.advance(rate, ms(1000)).unwrap().amounts();
        for (amount, expected) in next.into_iter().zip([29.0, 14.0, 5.0]) {
            close(amount, expected);
        }
        close(next.into_iter().sum::<f64>(), 48.0);

        let saturated = original
            .advance(MAX_CONDUCTANCE_PER_S, ms(u64::MAX))
            .unwrap()
            .amounts();
        for amount in saturated {
            close(amount, 16.0);
        }
        close(saturated.into_iter().sum::<f64>(), 48.0);
        assert!(next.into_iter().all(|amount| amount >= 0.0));
    }

    #[test]
    fn equilibrium_zero_rate_and_small_second_order_transfer() {
        let equilibrium = ThreeStore::new([7.0; 3]).unwrap();
        assert_eq!(equilibrium.advance(4.0, ms(5000)).unwrap(), equilibrium);
        let source = ThreeStore::new([1.0, 0.0, 0.0]).unwrap();
        assert_eq!(source.advance(0.0, ms(400)).unwrap(), source);
        let next = source.advance(1e-10, ms(1)).unwrap().amounts();
        assert!((next[1] / 1e-13 - 1.0).abs() < 1e-12);
        assert!((next[2] / 5e-27 - 1.0).abs() < 1e-12);
        close(next.into_iter().sum::<f64>(), 1.0);
    }

    #[test]
    fn exact_solution_agrees_under_partition_and_line_reversal() {
        let state = ThreeStore::new([0.0, 3.0, 8.0]).unwrap();
        let rate = 0.7;
        let single = state.advance(rate, ms(1793)).unwrap().amounts();
        let split = state
            .advance(rate, ms(431))
            .unwrap()
            .advance(rate, ms(1362))
            .unwrap()
            .amounts();
        let mut reflected = ThreeStore::new([8.0, 3.0, 0.0])
            .unwrap()
            .advance(rate, ms(1793))
            .unwrap()
            .amounts();
        reflected.reverse();
        for ((whole, part), reflection) in single.into_iter().zip(split).zip(reflected) {
            close(whole, part);
            close(whole, reflection);
            assert!((0.0..=8.0).contains(&whole));
        }
    }

    #[test]
    fn invalid_amounts_and_rates_fail_and_exact_upper_bounds_are_admitted() {
        for bad in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.5,
            MAX_AMOUNT + 1.0,
        ] {
            assert_eq!(
                ThreeStore::new([1.0, bad, 0.0]),
                Err(ThreeStoreError::InvalidAmount { index: 1 })
            );
        }
        let source = ThreeStore::new([MAX_AMOUNT, 0.0, MAX_AMOUNT]).unwrap();
        for bad in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.5,
            MAX_CONDUCTANCE_PER_S + 1.0,
        ] {
            assert_eq!(
                source.advance(bad, ms(1)),
                Err(ThreeStoreError::InvalidConductance)
            );
        }
        let next = source
            .advance(MAX_CONDUCTANCE_PER_S, ms(1))
            .unwrap()
            .amounts();
        assert!(
            next.into_iter()
                .all(|amount| (0.0..=MAX_AMOUNT).contains(&amount))
        );
        close(next.into_iter().sum::<f64>(), 2.0 * MAX_AMOUNT);
    }
}
