//! Fictional inert tracer in two held well-mixed liquid volumes.
//!
//! Equal opposing volume flows keep both held volumes fixed. With amounts
//! A and B in arbitrary units, `dA/dt = q(B/Vb - A/Va)`, so A relaxes
//! towards `T Va/(Va+Vb)` at rate `q(1/Va+1/Vb)`. Amounts share one
//! conserved total and the transfer has a signed A-to-B convention.
//! A separate one-path mode advects the donor's proportional tracer
//! when an already calculated net volume transfer is supplied.
//! No particular substance, organism, equipment, or clinical interpretation
//! is represented.

use crate::units::positive_part;
use crate::units::{ElapsedMs, StepMs};

/// Numerical bounds only, not real system parameters.
pub const MAX_INERT_AMOUNT: f64 = 1e12;
pub const MIN_INERT_STORE_ML: f64 = 1e-12;
pub const MAX_INERT_STORE_ML: f64 = 1e12;
pub const MAX_INERT_CIRCULATION_ML_PER_S: f64 = 1e12;

/// Invalid input or an unrepresentable transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SteadyInertCirculationError {
    Amount { index: usize },
    Total,
    Volume { index: usize },
    Circulation,
    Transfer,
    ExcessTransfer { donor: usize },
    TracerInEmptyStore { index: usize },
    ClockOverflow,
    NumericRange,
}

/// Held-step result in arbitrary tracer units at an exact frontier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteadyInertCirculationStep {
    pub elapsed_ms: u64,
    pub a_amount: f64,
    pub b_amount: f64,
    pub transfer_a_to_b: f64,
}

/// One explicit held-phase donor update, including both gross movements.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrossInertTransportStep {
    pub state: SteadyInertCirculationStep,
    pub moved_a_to_b_amount: f64,
    pub moved_b_to_a_amount: f64,
}

/// Owns the initial total exactly once; B is derived as total minus A.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteadyInertCirculation {
    total: f64,
    a: f64,
    elapsed: ElapsedMs,
}

impl SteadyInertCirculation {
    /// Start at simulation time zero from nonnegative finite amounts.
    pub fn new(a: f64, b: f64) -> Result<Self, SteadyInertCirculationError> {
        use SteadyInertCirculationError as Error;

        for (index, amount) in [a, b].into_iter().enumerate() {
            if !amount.is_finite() || amount < 0.0 {
                return Err(Error::Amount { index });
            }
        }
        let total = a + b;
        if !(0.0..=MAX_INERT_AMOUNT).contains(&total) {
            return Err(Error::Total);
        }
        Ok(Self {
            total: positive_part(total),
            a: positive_part(a),
            elapsed: ElapsedMs::ZERO,
        })
    }

    pub(crate) fn from_checkpoint_values(
        total: f64,
        a: f64,
        elapsed: ElapsedMs,
    ) -> Result<Self, SteadyInertCirculationError> {
        use SteadyInertCirculationError as Error;

        if !(0.0..=MAX_INERT_AMOUNT).contains(&total) {
            return Err(Error::Total);
        }
        if !(0.0..=total).contains(&a) {
            return Err(Error::Amount { index: 0 });
        }
        Ok(Self {
            total: positive_part(total),
            a: positive_part(a),
            elapsed,
        })
    }

    /// The one stored total, in arbitrary tracer units.
    #[must_use]
    pub const fn total_amount(&self) -> f64 {
        self.total
    }

    /// The current A and B display split, derived from one total.
    #[must_use]
    pub fn amounts(&self) -> [f64; 2] {
        [self.a, self.total - self.a]
    }

    /// Exact time frontier in simulation milliseconds.
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed.as_millis()
    }

    /// Advect from both pre-step donors; neither may fund its current
    /// movement from incoming volume. This is not exact continuous mixing.
    pub fn advance_directed_gross(
        &mut self,
        step: StepMs,
        volumes_before_ml: [f64; 2],
        moves_ml: [f64; 2],
    ) -> Result<GrossInertTransportStep, SteadyInertCirculationError> {
        use SteadyInertCirculationError as Error;
        let amounts = self.amounts();
        let mut donated = [0.0; 2];
        for (index, (volume, moved)) in volumes_before_ml.into_iter().zip(moves_ml).enumerate() {
            if !(0.0..=MAX_INERT_STORE_ML).contains(&volume) {
                return Err(Error::Volume { index });
            }
            if volume == 0.0 && amounts[index] != 0.0 {
                return Err(Error::TracerInEmptyStore { index });
            }
            if !moved.is_finite() || moved < 0.0 {
                return Err(Error::Transfer);
            }
            if moved > volume {
                return Err(Error::ExcessTransfer { donor: index });
            }
            if moved != 0.0 {
                donated[index] = if moved == volume {
                    amounts[index]
                } else {
                    amounts[index] * (moved / volume)
                };
            }
        }
        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(Error::ClockOverflow)?;
        let [a_to_b, b_to_a] = donated;
        let net = a_to_b - b_to_a;
        let a = (self.a - a_to_b) + b_to_a;
        if ![a, net, a_to_b, b_to_a].into_iter().all(f64::is_finite) {
            return Err(Error::NumericRange);
        }
        // Both independently checked donations are nonnegative and may
        // not exceed their original amount. Only roundoff can reach bounds.
        self.a = positive_part(a.clamp(0.0, self.total));
        self.elapsed = elapsed;
        Ok(GrossInertTransportStep {
            state: SteadyInertCirculationStep {
                elapsed_ms: elapsed.as_millis(),
                a_amount: self.a,
                b_amount: self.total - self.a,
                transfer_a_to_b: if net == 0.0 { 0.0 } else { net },
            },
            moved_a_to_b_amount: a_to_b,
            moved_b_to_a_amount: b_to_a,
        })
    }

    /// Advance the analytic held solution; no state or clock changes on error.
    pub fn advance(
        &mut self,
        step: StepMs,
        volumes_ml: [f64; 2],
        circulation_ml_per_s: f64,
    ) -> Result<SteadyInertCirculationStep, SteadyInertCirculationError> {
        use SteadyInertCirculationError as Error;

        for (index, volume) in volumes_ml.into_iter().enumerate() {
            if !(MIN_INERT_STORE_ML..=MAX_INERT_STORE_ML).contains(&volume) {
                return Err(Error::Volume { index });
            }
        }
        if !(0.0..=MAX_INERT_CIRCULATION_ML_PER_S).contains(&circulation_ml_per_s) {
            return Err(Error::Circulation);
        }
        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(Error::ClockOverflow)?;
        let mut a = self.a;
        let mut transfer = 0.0;
        if circulation_ml_per_s > 0.0 && self.total > 0.0 {
            let [va, vb] = volumes_ml;
            let ratio = va / (va + vb);
            let equilibrium = self.total * ratio;
            let seconds = (step.as_millis() as f64) / 1000.0;
            let rate = circulation_ml_per_s * (va.recip() + vb.recip());
            let x = rate * seconds;
            let fraction = -(-x).exp_m1();
            let displacement = self.a - equilibrium;
            a = if fraction <= 0.5 {
                (-displacement).mul_add(fraction, self.a)
            } else {
                // Preserve a small representable tail when the
                // complementary relaxation rounds to one.
                displacement.mul_add((-x).exp(), equilibrium)
            };
            transfer = displacement * fraction;
            if !transfer.is_finite() || !(0.0..=self.total).contains(&a) {
                return Err(Error::NumericRange);
            }
        }
        self.a = positive_part(a);
        self.elapsed = elapsed;
        Ok(SteadyInertCirculationStep {
            elapsed_ms: elapsed.as_millis(),
            a_amount: self.a,
            b_amount: self.total - self.a,
            transfer_a_to_b: if transfer == 0.0 { 0.0 } else { transfer },
        })
    }

    /// Advance with one signed volume transfer and no opposing path.
    ///
    /// The pre-step store volumes need not stay constant: they are used
    /// solely to choose and sample the donor. A zero-volume store may
    /// receive but must not already contain any tracer or be withdrawn
    /// from. No additional exchange is inferred from this net movement.
    pub fn advance_single_path(
        &mut self,
        step: StepMs,
        volumes_before_ml: [f64; 2],
        volume_a_to_b_ml: f64,
    ) -> Result<SteadyInertCirculationStep, SteadyInertCirculationError> {
        use SteadyInertCirculationError as Error;

        let amounts = self.amounts();
        for (index, volume) in volumes_before_ml.into_iter().enumerate() {
            if !(0.0..=MAX_INERT_STORE_ML).contains(&volume) {
                return Err(Error::Volume { index });
            }
            if volume == 0.0 && amounts[index] != 0.0 {
                return Err(Error::TracerInEmptyStore { index });
            }
        }
        if !volume_a_to_b_ml.is_finite() {
            return Err(Error::Transfer);
        }
        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(Error::ClockOverflow)?;
        let mut a = self.a;
        let mut transfer = 0.0;
        if volume_a_to_b_ml != 0.0 {
            let donor = usize::from(volume_a_to_b_ml < 0.0);
            let moved = volume_a_to_b_ml.abs();
            let available = volumes_before_ml[donor];
            if moved > available {
                return Err(Error::ExcessTransfer { donor });
            }
            let full_drain = moved == available;
            let donated = if full_drain {
                amounts[donor]
            } else {
                amounts[donor] * (moved / available)
            };
            transfer = if donor == 0 { donated } else { -donated };
            a = if full_drain {
                if donor == 0 { 0.0 } else { self.total }
            } else {
                // Both inputs are valid and the fraction is in [0,1];
                // constrain only the last floating-point rounding to the
                // physical one-total domain.
                (self.a - transfer).clamp(0.0, self.total)
            };
            if !transfer.is_finite() || !(0.0..=self.total).contains(&a) {
                return Err(Error::NumericRange);
            }
        }

        self.a = positive_part(a);
        self.elapsed = elapsed;
        Ok(SteadyInertCirculationStep {
            elapsed_ms: elapsed.as_millis(),
            a_amount: self.a,
            b_amount: self.total - self.a,
            transfer_a_to_b: if transfer == 0.0 { 0.0 } else { transfer },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::LN_2;

    fn ms(value: u64) -> StepMs {
        StepMs::from_millis(value).unwrap()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 2e-14, "{a} vs {b}");
    }

    #[test]
    fn known_half_life_and_volume_change_reverse_signed_transfer() {
        let mut model = SteadyInertCirculation::new(8.0, 0.0).unwrap();
        let first = model.advance(ms(1000), [2.0, 2.0], LN_2).unwrap();
        near(first.a_amount, 6.0);
        near(first.b_amount, 2.0);
        near(first.transfer_a_to_b, 2.0);
        // New equilibrium A=7, and q chosen again for a one-second half-life.
        let reverse = model
            .advance(ms(1000), [7.0, 1.0], 7.0 * LN_2 / 8.0)
            .unwrap();
        near(reverse.a_amount, 6.5);
        near(reverse.b_amount, 1.5);
        near(reverse.transfer_a_to_b, -0.5);
        assert_eq!(reverse.elapsed_ms, 2000);
        assert_eq!(model.total_amount(), 8.0);
    }

    #[test]
    fn fixed_inputs_split_and_zero_circulation_hold_the_conserved_total() {
        let start = SteadyInertCirculation::new(1.0, 7.0).unwrap();
        let mut whole = start;
        let mut split = start;
        let direct = whole.advance(ms(1000), [3.0, 1.0], 0.75 * LN_2).unwrap();
        let first = split.advance(ms(333), [3.0, 1.0], 0.75 * LN_2).unwrap();
        let last = split.advance(ms(667), [3.0, 1.0], 0.75 * LN_2).unwrap();
        near(direct.a_amount, 3.5);
        near(direct.a_amount, last.a_amount);
        near(
            direct.transfer_a_to_b,
            first.transfer_a_to_b + last.transfer_a_to_b,
        );
        near(last.a_amount + last.b_amount, start.total_amount());
        let unchanged = split.advance(ms(41), [1.0, 1.0], -0.0).unwrap();
        assert_eq!(unchanged.a_amount.to_bits(), last.a_amount.to_bits());
        assert_eq!(unchanged.b_amount.to_bits(), last.b_amount.to_bits());
        assert_eq!(unchanged.transfer_a_to_b.to_bits(), 0);
        assert_eq!(unchanged.elapsed_ms, 1041);
    }

    #[test]
    fn rejects_invalid_bounds_and_clock_wrap_without_mutation() {
        use SteadyInertCirculationError as Error;
        assert_eq!(
            SteadyInertCirculation::new(1.0, f64::NAN),
            Err(Error::Amount { index: 1 })
        );
        assert_eq!(
            SteadyInertCirculation::new(MAX_INERT_AMOUNT, 1.0),
            Err(Error::Total)
        );
        let mut state = SteadyInertCirculation::new(1.0, 1.0).unwrap();
        let before = state;
        for (volumes, flux, error) in [
            ([0.0, 1.0], 0.0, Error::Volume { index: 0 }),
            ([1.0, f64::INFINITY], 1.0, Error::Volume { index: 1 }),
            ([1.0, 1.0], -1.0, Error::Circulation),
            (
                [1.0, 1.0],
                MAX_INERT_CIRCULATION_ML_PER_S + 1.0,
                Error::Circulation,
            ),
        ] {
            assert_eq!(state.advance(ms(1), volumes, flux), Err(error));
            assert_eq!(state, before);
        }
        state.advance(ms(u64::MAX), [1.0, 1.0], 0.0).unwrap();
        let before = state;
        assert_eq!(
            state.advance(ms(1), [1.0, 1.0], 1.0),
            Err(Error::ClockOverflow)
        );
        assert_eq!(state, before);
    }

    #[test]
    fn one_path_changes_the_donor_concentration_with_the_sign() {
        let start = SteadyInertCirculation::new(8.0, 2.0).unwrap();
        let mut tracer = start;
        let forward = tracer.advance_single_path(ms(10), [4.0, 2.0], 1.0).unwrap();
        assert_eq!(
            (
                forward.elapsed_ms,
                forward.a_amount,
                forward.b_amount,
                forward.transfer_a_to_b
            ),
            (10, 6.0, 4.0, 2.0)
        );
        // At updated volumes B contains 4 tracer units in 3 mL.
        let reverse = tracer
            .advance_single_path(ms(20), [3.0, 3.0], -1.5)
            .unwrap();
        assert_eq!(
            (
                reverse.elapsed_ms,
                reverse.a_amount,
                reverse.b_amount,
                reverse.transfer_a_to_b
            ),
            (30, 8.0, 2.0, -2.0)
        );
        assert_eq!(tracer.amounts(), start.amounts());
        assert_eq!(
            tracer.total_amount().to_bits(),
            start.total_amount().to_bits()
        );
    }

    #[test]
    fn full_drain_is_exact_and_empty_recipient_can_receive() {
        let mut tracer = SteadyInertCirculation::new(8.0, 0.0).unwrap();
        let out = tracer.advance_single_path(ms(10), [4.0, 0.0], 4.0).unwrap();
        assert_eq!(out.a_amount.to_bits(), 0);
        assert_eq!(out.b_amount, 8.0);
        assert_eq!(out.transfer_a_to_b, 8.0);
        let back = tracer
            .advance_single_path(ms(10), [0.0, 4.0], -4.0)
            .unwrap();
        assert_eq!(back.a_amount, 8.0);
        assert_eq!(back.b_amount.to_bits(), 0);
        assert_eq!(back.transfer_a_to_b, -8.0);
        let idle = tracer
            .advance_single_path(ms(10), [4.0, 0.0], -0.0)
            .unwrap();
        assert_eq!(idle.transfer_a_to_b.to_bits(), 0);
        assert_eq!(idle.elapsed_ms, 30);
    }

    #[test]
    fn one_path_validates_finite_volume_donor_and_clock_before_publication() {
        use SteadyInertCirculationError as Error;
        let mut tracer = SteadyInertCirculation::new(8.0, 0.0).unwrap();
        let before = tracer;
        for (volumes, moved, error) in [
            ([0.0, 1.0], 0.0, Error::TracerInEmptyStore { index: 0 }),
            ([f64::INFINITY, 0.0], 0.0, Error::Volume { index: 0 }),
            ([1.0, 0.0], f64::NAN, Error::Transfer),
            ([1.0, 0.0], 1.125, Error::ExcessTransfer { donor: 0 }),
            ([1.0, 0.0], -0.125, Error::ExcessTransfer { donor: 1 }),
        ] {
            assert_eq!(
                tracer.advance_single_path(ms(1), volumes, moved),
                Err(error)
            );
            assert_eq!(tracer, before);
        }
        tracer
            .advance_single_path(ms(u64::MAX), [1.0, 0.0], 0.0)
            .unwrap();
        let before = tracer;
        assert_eq!(
            tracer.advance_single_path(ms(1), [1.0, 0.0], 1.0),
            Err(Error::ClockOverflow)
        );
        assert_eq!(tracer, before);
    }
    #[test]
    fn both_explicit_donors_use_their_initial_concentration_and_own_budget() {
        let mut model = SteadyInertCirculation::new(8.0, 2.0).unwrap();
        let dt = StepMs::from_millis(1000).unwrap();
        let first = model
            .advance_directed_gross(dt, [4.0, 2.0], [2.0, 1.0])
            .unwrap();
        assert_eq!(
            (first.moved_a_to_b_amount, first.moved_b_to_a_amount),
            (4.0, 1.0)
        );
        assert_eq!(
            (
                first.state.a_amount,
                first.state.b_amount,
                first.state.transfer_a_to_b
            ),
            (5.0, 5.0, 3.0)
        );
        let copy = model;
        assert_eq!(
            model.advance_directed_gross(dt, [3.0, 3.0], [2.0, 3.125]),
            Err(SteadyInertCirculationError::ExcessTransfer { donor: 1 })
        );
        assert_eq!(model, copy);
        let swap = model
            .advance_directed_gross(dt, [3.0, 3.0], [3.0, 3.0])
            .unwrap();
        assert_eq!(
            (swap.moved_a_to_b_amount, swap.moved_b_to_a_amount),
            (5.0, 5.0)
        );
    }
}
