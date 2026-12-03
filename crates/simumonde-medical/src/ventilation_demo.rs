//! Fictional scalar mixing in one normalized compartment.
//!
//! Holding a target `b` and relaxation rate `k` fixed over a step of `dt`
//! simulation seconds gives `dC/dt = k(b - C)`, hence
//! `C_next = C + (b - C)(1 - exp(-k * dt))`. The compartment has unit
//! capacity by definition: the signed exchange for a step is `C_next - C`,
//! and cumulative **net** exchange is `C_now - C_initial`. It is not gross
//! throughput and may decrease after switching targets. All scalar quantities
//! are arbitrary model units; rates are per simulation second. This arithmetic
//! example does not model a gas, body, device, dose, or treatment.

use crate::units::StepMs;

/// Deliberate numerical bounds for the toy model, not reference values.
pub const SCALAR_LIMIT: f64 = 1_000_000.0;
pub const RATE_LIMIT: f64 = 1_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixingInputError {
    InitialScalar,
    TargetScalar,
    RelaxationRate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixingInput {
    target: f64,
    rate: f64,
}

impl MixingInput {
    /// Build a constant forcing for one or more steps. Zero rate is allowed.
    pub fn new(target: f64, rate_per_second: f64) -> Result<Self, MixingInputError> {
        if !(-SCALAR_LIMIT..=SCALAR_LIMIT).contains(&target) {
            return Err(MixingInputError::TargetScalar);
        }
        if !(0.0..=RATE_LIMIT).contains(&rate_per_second) {
            return Err(MixingInputError::RelaxationRate);
        }
        Ok(Self {
            target,
            rate: rate_per_second,
        })
    }
}

/// Scalar state and baseline for the telescoping net exchange budget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixingState {
    initial: f64,
    current: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixingStep {
    pub state: MixingState,
    pub step_exchange: f64,
}

impl MixingState {
    pub fn new(initial: f64) -> Result<Self, MixingInputError> {
        if !(-SCALAR_LIMIT..=SCALAR_LIMIT).contains(&initial) {
            return Err(MixingInputError::InitialScalar);
        }
        Ok(Self {
            initial,
            current: initial,
        })
    }

    pub const fn scalar(self) -> f64 {
        self.current
    }

    /// The signed net exchange, retaining the original baseline across steps.
    pub fn net_exchange(self) -> f64 {
        self.current - self.initial
    }

    /// Evaluate the exact constant-input solution for this interval, with the
    /// usual floating-point rounding. Validated inputs keep outputs finite
    /// and between the prior scalar and target even at very large steps.
    #[must_use]
    pub fn step(self, elapsed: StepMs, input: MixingInput) -> MixingStep {
        let seconds = (elapsed.as_millis() as f64) / 1000.0;
        // exp_m1 retains useful precision when the change fraction is small.
        let fraction = -(-input.rate * seconds).exp_m1();
        let lower = self.current.min(input.target);
        let upper = self.current.max(input.target);
        let next = if fraction == 0.0 || self.current == input.target {
            self.current
        } else if fraction == 1.0 {
            input.target
        } else {
            (input.target - self.current)
                .mul_add(fraction, self.current)
                .clamp(lower, upper)
        };
        MixingStep {
            state: Self {
                current: next,
                ..self
            },
            step_exchange: next - self.current,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> StepMs {
        StepMs::from_millis(value).unwrap()
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() <= 1e-12, "{actual} != {expected}");
    }

    #[test]
    fn equilibrium_and_zero_rate_do_not_exchange() {
        let state = MixingState::new(4.0).unwrap();
        for input in [MixingInput::new(4.0, 3.0), MixingInput::new(-8.0, 0.0)] {
            let next = state.step(ms(1234), input.unwrap());
            assert_eq!(next.state, state);
            assert_eq!(next.step_exchange, 0.0);
            assert_eq!(next.state.net_exchange(), 0.0);
        }
    }

    #[test]
    fn half_life_oracle_and_signed_budget_with_changing_target() {
        let initial = MixingState::new(2.0).unwrap();
        let first = initial.step(
            ms(1000),
            MixingInput::new(10.0, core::f64::consts::LN_2).unwrap(),
        );
        close(first.state.scalar(), 6.0);
        close(first.step_exchange, 4.0);
        let second = first.state.step(
            ms(1000),
            MixingInput::new(-6.0, core::f64::consts::LN_2).unwrap(),
        );
        close(second.state.scalar(), 0.0);
        close(second.step_exchange, -6.0);
        close(second.state.net_exchange(), -2.0);
        close(
            first.step_exchange + second.step_exchange,
            second.state.net_exchange(),
        );
    }

    #[test]
    fn bounds_reject_bad_inputs_and_saturate_without_overshoot() {
        for scalar in [
            f64::NAN,
            f64::INFINITY,
            -SCALAR_LIMIT - 1.0,
            SCALAR_LIMIT + 1.0,
        ] {
            assert_eq!(
                MixingState::new(scalar),
                Err(MixingInputError::InitialScalar)
            );
            assert_eq!(
                MixingInput::new(scalar, 1.0),
                Err(MixingInputError::TargetScalar)
            );
        }
        for rate in [f64::NAN, f64::NEG_INFINITY, -0.01, RATE_LIMIT + 1.0] {
            assert_eq!(
                MixingInput::new(1.0, rate),
                Err(MixingInputError::RelaxationRate)
            );
        }
        let start = MixingState::new(-SCALAR_LIMIT).unwrap();
        let input = MixingInput::new(SCALAR_LIMIT, RATE_LIMIT).unwrap();
        let next = start.step(ms(u64::MAX), input);
        assert_eq!(next.state.scalar(), SCALAR_LIMIT);
        assert_eq!(next.state.net_exchange(), 2.0 * SCALAR_LIMIT);
    }

    #[test]
    fn split_steps_agree_with_one_step_to_float_rounding() {
        let start = MixingState::new(-3.0).unwrap();
        let input = MixingInput::new(9.0, 0.23).unwrap();
        let unsplit = start.step(ms(1234), input);
        let first = start.step(ms(234), input);
        let split = first.state.step(ms(1000), input);
        close(split.state.scalar(), unsplit.state.scalar());
        close(split.state.net_exchange(), unsplit.state.net_exchange());
        close(
            first.step_exchange + split.step_exchange,
            unsplit.step_exchange,
        );
    }
}
