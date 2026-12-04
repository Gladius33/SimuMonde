//! Periodic initialization of two independent passive artificial RC stores.
use crate::{
    parallel_respiration::{ParallelRespiration, ParallelRespirationError},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError, PassiveCompartment, PassiveRc},
    units::StepMs,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParallelRespirationPeriodicError {
    NumericRange {
        index: usize,
    },
    State {
        index: usize,
        source: MechanicsError,
    },
    Phase {
        index: usize,
        source: ParallelRespirationError,
    },
}

/// Start at the periodic frontier immediately before `first`, at time zero.
/// Each regional excursion may be signed relative to its artificial zero.
pub fn periodic_parallel_respiration(
    parameters: [PassiveRc; 2],
    first: (StepMs, HeldAirwayPressure),
    second: (StepMs, HeldAirwayPressure),
) -> Result<ParallelRespiration, ParallelRespirationPeriodicError> {
    use ParallelRespirationPeriodicError as E;
    let region = |index: usize| {
        let rc = parameters[index];
        let state = |v| PassiveCompartment::new(rc, v).map_err(|source| E::State { index, source });
        let compliance = state(0.0)?.checkpoint_configuration().1;
        let equilibrium = [compliance * first.1.get(), compliance * second.1.get()];
        let x1 = (first.0.as_millis() as f64 / 1000.0) / rc.time_constant_seconds();
        let x2 = (second.0.as_millis() as f64 / 1000.0) / rc.time_constant_seconds();
        let w = [(-x2).exp() * -(-x1).exp_m1(), -(-x2).exp_m1()];
        let sum = w[0] + w[1];
        if !equilibrium.into_iter().all(f64::is_finite) || !sum.is_finite() || sum <= 0.0 {
            return Err(E::NumericRange { index });
        }
        let [a, b] = equilibrium;
        let initial = if a == b {
            a
        } else if a.is_sign_negative() == b.is_sign_negative() {
            // Use the smaller influence directly rather than subtracting
            // from 1, which can hide a tiny contribution to a zero target.
            let (anchor, other, fraction) = if w[0] >= w[1] {
                (a, b, w[1] / sum)
            } else {
                (b, a, w[0] / sum)
            };
            (other - anchor)
                .mul_add(fraction, anchor)
                .clamp(a.min(b), a.max(b))
        } else {
            // A raw signed endpoint difference could overflow.
            a * (w[0] / sum) + b * (w[1] / sum)
        };
        state(initial)
    };
    let model = ParallelRespiration::new([region(0)?, region(1)?]);
    let mut staged = model;
    for (index, (duration, pressure)) in [first, second].into_iter().enumerate() {
        staged
            .advance(duration, pressure)
            .map_err(|source| E::Phase { index, source })?;
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::LN_2;

    fn ms(ms: u64) -> StepMs {
        StepMs::from_millis(ms).unwrap()
    }
    fn p(cmh2o: f64) -> HeldAirwayPressure {
        HeldAirwayPressure::from_cmh2o(cmh2o).unwrap()
    }

    #[test]
    fn exact_regional_weights_vary_with_time_constant_and_allow_signed_state() {
        let rc = [
            PassiveRc::new(1.0 / LN_2, 1.0).unwrap(),
            PassiveRc::new(0.5 / LN_2, 1.0).unwrap(),
        ];
        for sign in [1.0, -1.0] {
            let first = (ms(1000), p(8.0 * sign));
            let second = (ms(1000), p(0.0));
            let mut model = periodic_parallel_respiration(rc, first, second).unwrap();
            let start = model.volume_excursions_l();
            assert_eq!(model.elapsed_ms(), 0);
            for (observed, expected) in start.into_iter().zip([8.0 * sign / 3.0, 8.0 * sign / 5.0])
            {
                assert!((observed - expected).abs() <= 1e-14);
            }
            model.advance(first.0, first.1).unwrap();
            model.advance(second.0, second.1).unwrap();
            for (end, begin) in model.volume_excursions_l().into_iter().zip(start) {
                assert!((end - begin).abs() <= 1e-14);
            }
        }
    }

    #[test]
    fn tiny_phase_weights_and_unsupported_equilibria_are_distinct() {
        let rc = PassiveRc::new(1e24, 1.0).unwrap();
        let model =
            periodic_parallel_respiration([rc; 2], (ms(1), p(8.0)), (ms(2), p(0.0))).unwrap();
        assert!((model.volume_excursions_l()[0] - 8.0 / 3.0).abs() <= 1e-14);
        let rc = PassiveRc::new(1.0, 2.0).unwrap();
        assert!(matches!(
            periodic_parallel_respiration([rc; 2], (ms(1), p(f64::MAX)), (ms(2), p(0.0))),
            Err(ParallelRespirationPeriodicError::NumericRange { index: 0 })
        ));
    }
}
