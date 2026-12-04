//! A closed mathematical loop between two fictional well-mixed stores.
//!
//! Amounts A and B are in arbitrary units. The drive is `d * B` from B to A,
//! and the return is `r * A` from A to B, in amount per simulated second.
//! The fixed nonnegative rates `d` and `r` therefore have units 1/s.
//! For `s = d + r > 0`, A tends to `(A+B)*d/s` and B to `(A+B)*r/s`,
//! each following `new = prior * exp(-s*t) + equilibrium * (1-exp(-s*t))`.
//! The total is fixed, all amounts remain nonnegative, and roundoff is
//! possible at the representation boundary. Limits are software bounds,
//! not data about any organism or equipment. This is not a physiological,
//! clinical, control, or intervention model.

use crate::units::StepMs;

pub const MAX_TOTAL_AMOUNT: f64 = 1e6;
pub const MAX_RATE_PER_S: f64 = 1e6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClosedLoopError {
    InvalidAmount { index: usize },
    InvalidTotal,
    InvalidDrive,
    InvalidReturn,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosedLoop {
    amounts: [f64; 2],
    total: f64,
}

impl ClosedLoop {
    pub fn new(amounts: [f64; 2]) -> Result<Self, ClosedLoopError> {
        Self::validate_amounts(amounts)?;
        let total = amounts[0] + amounts[1];
        if total > MAX_TOTAL_AMOUNT {
            return Err(ClosedLoopError::InvalidTotal);
        }
        Ok(Self { amounts, total })
    }

    pub(crate) const fn checkpoint_parts(self) -> ([f64; 2], f64) {
        (self.amounts, self.total)
    }

    pub(crate) fn from_checkpoint_parts(
        amounts: [f64; 2],
        total: f64,
    ) -> Result<Self, ClosedLoopError> {
        Self::validate_amounts(amounts)?;
        if !(0.0..=MAX_TOTAL_AMOUNT).contains(&total)
            || amounts.into_iter().any(|amount| amount > total)
        {
            return Err(ClosedLoopError::InvalidTotal);
        }

        // Positive IEEE-754 encodings order by magnitude. Treat the two
        // signs of zero alike only for this check, not for stored bits.
        let magnitude = |value: f64| if value == 0.0 { 0 } else { value.to_bits() };
        let sum = amounts[0] + amounts[1];
        if magnitude(sum).abs_diff(magnitude(total)) > 1 {
            return Err(ClosedLoopError::InvalidTotal);
        }
        Ok(Self { amounts, total })
    }

    fn validate_amounts(amounts: [f64; 2]) -> Result<(), ClosedLoopError> {
        for (index, &amount) in amounts.iter().enumerate() {
            if !(0.0..=MAX_TOTAL_AMOUNT).contains(&amount) {
                return Err(ClosedLoopError::InvalidAmount { index });
            }
        }
        Ok(())
    }

    /// Amounts A and B, in arbitrary units.
    pub const fn amounts(self) -> [f64; 2] {
        self.amounts
    }

    /// Advance the exact constant-rate solution over this positive step.
    pub fn advance(
        self,
        drive_per_s: f64,
        return_per_s: f64,
        step: StepMs,
    ) -> Result<Self, ClosedLoopError> {
        if !(0.0..=MAX_RATE_PER_S).contains(&drive_per_s) {
            return Err(ClosedLoopError::InvalidDrive);
        }
        if !(0.0..=MAX_RATE_PER_S).contains(&return_per_s) {
            return Err(ClosedLoopError::InvalidReturn);
        }
        let rate = drive_per_s + return_per_s;
        if rate == 0.0 || self.total == 0.0 {
            return Ok(self);
        }
        let equilibrium = [
            self.total * (drive_per_s / rate),
            self.total * (return_per_s / rate),
        ];
        if self.amounts == equilibrium {
            return Ok(self);
        }

        let seconds = (step.as_millis() as f64) / 1000.0;
        let exponent = -rate * seconds;
        // Separate weights retain both short-time gains and long-time tails
        // (computing either term as one minus the other loses those values).
        let retained = exponent.exp();
        let relaxed = -exponent.exp_m1();
        let [a, b] =
            [0, 1].map(|index| self.amounts[index].mul_add(retained, equilibrium[index] * relaxed));

        // Preserve the smaller amount directly so subtractive cancellation
        // cannot erase a genuine small gain or tail. Use the same stored
        // total for the complement on every step, rather than accumulating
        // independent roundoff into the total.
        let amounts = if a <= b {
            let a = a.clamp(0.0, self.total);
            [a, self.total - a]
        } else {
            let b = b.clamp(0.0, self.total);
            [self.total - b, b]
        };
        Ok(Self { amounts, ..self })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::LN_2;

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
    fn equal_rates_have_a_half_life_to_the_midpoint() {
        let state = ClosedLoop::new([2.0, 10.0]).unwrap();
        let next = state.advance(LN_2 / 2.0, LN_2 / 2.0, ms(1000)).unwrap();
        let [a, b] = next.amounts();
        close(a, 4.0);
        close(b, 8.0);
        close(a + b, 12.0);
    }

    #[test]
    fn both_one_way_directions_keep_gain_and_tail() {
        let start = ClosedLoop::new([0.0, 8.0]).unwrap();
        let into_a = start.advance(LN_2, 0.0, ms(1000)).unwrap();
        let [a, b] = into_a.amounts();
        close(a, 4.0);
        close(b, 4.0);
        let into_b = into_a.advance(0.0, LN_2, ms(1000)).unwrap();
        let [a, b] = into_b.amounts();
        close(a, 2.0);
        close(b, 6.0);

        let tiny = start.advance(1e-8, 0.0, ms(1)).unwrap().amounts()[0];
        assert!((tiny / 8e-11 - 1.0).abs() < 1e-10);
        let tail = start.advance(1.0, 0.0, ms(40_000)).unwrap().amounts()[1];
        assert!((tail / (8.0 * (-40.0_f64).exp()) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn equilibrium_no_rates_and_split_conservation() {
        let equilibrium = ClosedLoop::new([6.0, 4.0]).unwrap();
        assert_eq!(
            equilibrium.advance(3.0, 2.0, ms(1234)).unwrap(),
            equilibrium
        );
        assert_eq!(
            equilibrium.advance(0.0, 0.0, ms(1234)).unwrap(),
            equilibrium
        );
        let start = ClosedLoop::new([1.0, MAX_TOTAL_AMOUNT - 1.0]).unwrap();
        let whole = start.advance(0.3, 0.25, ms(9000)).unwrap();
        let split = start
            .advance(0.3, 0.25, ms(8317))
            .unwrap()
            .advance(0.3, 0.25, ms(683))
            .unwrap();
        for (a, b) in whole.amounts().into_iter().zip(split.amounts()) {
            close(a, b);
            assert!((0.0..=MAX_TOTAL_AMOUNT).contains(&a));
        }
        close(whole.amounts().into_iter().sum::<f64>(), MAX_TOTAL_AMOUNT);
        let saturated = start.advance(MAX_RATE_PER_S, 0.0, ms(u64::MAX)).unwrap();
        assert_eq!(saturated.amounts(), [MAX_TOTAL_AMOUNT, 0.0]);
    }

    #[test]
    fn rejects_nonfinite_values_and_exceeded_bounds() {
        for bad in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.5,
            MAX_TOTAL_AMOUNT + 1.0,
        ] {
            assert_eq!(
                ClosedLoop::new([0.0, bad]),
                Err(ClosedLoopError::InvalidAmount { index: 1 })
            );
        }
        assert_eq!(
            ClosedLoop::new([MAX_TOTAL_AMOUNT, 1.0]),
            Err(ClosedLoopError::InvalidTotal)
        );
        let state = ClosedLoop::new([1.0, 1.0]).unwrap();
        for bad in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.5,
            MAX_RATE_PER_S + 1.0,
        ] {
            assert_eq!(
                state.advance(bad, 0.0, ms(1)),
                Err(ClosedLoopError::InvalidDrive)
            );
            assert_eq!(
                state.advance(0.0, bad, ms(1)),
                Err(ClosedLoopError::InvalidReturn)
            );
        }
    }
}
