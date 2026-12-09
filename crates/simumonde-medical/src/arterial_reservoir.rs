//! An isolated, fictional, two-element Windkessel reservoir.
//!
//! With excess storage `V` (mL), downstream reference `P_ref` (mmHg),
//! compliance `C` (mL/mmHg), resistance `R` (mmHg·s/mL), and held inflow
//! `Q_in` (mL/s), the model is `P = P_ref + V/C`,
//! `Q_out = V/(RC)`, and `dV/dt = Q_in - V/(RC)`.
//! The exact constant-input solution decays toward `Q_in RC` with time
//! constant `RC`. Analytic integrated outflow accounts for volume over a
//! whole step; instantaneous end outflow is a different observation.
//!
//! This demo has no pump waveform, blood properties, anatomy, or
//! interventions. It uses synthetic values only and is not clinically
//! validated. [Physiome's Windkessel model][reference] is a conceptual
//! reference only; no code, inputs or data are imported.
//!
//! [reference]: https://models.physiomeproject.org/exposure/403a32161a0d8759da4c74c6fc7e7abe

use crate::units::{ElapsedMs, StepMs, positive_part};

/// Invalid scalar or unrepresentable transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReservoirError {
    /// A physical-unit input was nonfinite or outside its allowed sign range.
    InvalidQuantity,
    /// Calculated state or integrated flow exceeded the representable range.
    NumericRange,
    /// Elapsed simulation milliseconds would overflow.
    ClockOverflow,
}

macro_rules! unit {
    ($name:ident, $description:literal, $strict:expr) => {
        #[doc = $description]
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name(f64);

        impl $name {
            /// Validate a finite value with the required sign.
            pub fn new(value: f64) -> Result<Self, ReservoirError> {
                if value.is_finite() && value >= 0.0 && (!$strict || value > 0.0) {
                    Ok(Self(positive_part(value)))
                } else {
                    Err(ReservoirError::InvalidQuantity)
                }
            }

            /// Return the exact stored scalar in the unit named by this type.
            #[must_use]
            pub const fn get(self) -> f64 {
                self.0
            }
        }
    };
}

unit!(PressureMmhg, "Nonnegative pressure in mmHg.", false);
unit!(VolumeMl, "Nonnegative volume in mL.", false);
unit!(FlowMlPerS, "Nonnegative flow in mL/s.", false);
unit!(ComplianceMlPerMmhg, "Positive compliance in mL/mmHg.", true);
unit!(
    ResistanceMmhgSPerMl,
    "Positive resistance in mmHg·s/mL.",
    true
);

/// Observed state of the isolated reservoir at an exact simulation time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReservoirState {
    /// Elapsed simulation time.
    pub elapsed: ElapsedMs,
    /// Stored volume above the downstream pressure reference.
    pub excess_volume: VolumeMl,
    /// Upstream pressure relative to the downstream reference.
    pub relative_pressure: PressureMmhg,
    /// Upstream pressure on the same scale as the downstream reference.
    pub upstream_pressure: PressureMmhg,
    /// Instantaneous downstream flow.
    pub outflow: FlowMlPerS,
}

/// Integrated balance and end state for a successful inlet step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReservoirStep {
    /// Integrated entering volume in this step.
    pub entered: VolumeMl,
    /// Integrated exiting volume in this step.
    pub exited: VolumeMl,
    /// End state, including instantaneous outflow.
    pub end: ReservoirState,
}

/// Fixed-reference, nonnegative reservoir with held input per time step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArterialReservoir {
    downstream: PressureMmhg,
    compliance: ComplianceMlPerMmhg,
    resistance: ResistanceMmhgSPerMl,
    time_constant_s: f64,
    state: ReservoirState,
}

impl ArterialReservoir {
    /// Start with the requested excess volume at simulation time zero.
    pub fn new(
        downstream: PressureMmhg,
        compliance: ComplianceMlPerMmhg,
        resistance: ResistanceMmhgSPerMl,
        initial: VolumeMl,
    ) -> Result<Self, ReservoirError> {
        let time_constant_s = compliance.get() * resistance.get();
        if !time_constant_s.is_finite() || time_constant_s <= 0.0 {
            return Err(ReservoirError::NumericRange);
        }
        let state = Self::observe(
            initial,
            ElapsedMs::ZERO,
            downstream,
            compliance,
            time_constant_s,
        )?;
        Ok(Self {
            downstream,
            compliance,
            resistance,
            time_constant_s,
            state,
        })
    }

    /// Return the validated state at the current simulation time.
    #[must_use]
    pub const fn state(&self) -> ReservoirState {
        self.state
    }

    pub(crate) const fn checkpoint_configuration(
        &self,
    ) -> (PressureMmhg, ComplianceMlPerMmhg, ResistanceMmhgSPerMl) {
        (self.downstream, self.compliance, self.resistance)
    }

    pub(crate) const fn with_checkpoint_elapsed(mut self, elapsed: ElapsedMs) -> Self {
        self.state.elapsed = elapsed;
        self
    }

    fn observe(
        volume: VolumeMl,
        elapsed: ElapsedMs,
        downstream: PressureMmhg,
        compliance: ComplianceMlPerMmhg,
        time_constant_s: f64,
    ) -> Result<ReservoirState, ReservoirError> {
        let relative = volume.get() / compliance.get();
        let upstream = downstream.get() + relative;
        let flow = volume.get() / time_constant_s;
        if !relative.is_finite() || !upstream.is_finite() || !flow.is_finite() {
            return Err(ReservoirError::NumericRange);
        }
        Ok(ReservoirState {
            elapsed,
            excess_volume: volume,
            relative_pressure: PressureMmhg(relative),
            upstream_pressure: PressureMmhg(upstream),
            outflow: FlowMlPerS(flow),
        })
    }

    /// Evolve a fictional linear inlet from `start` to `end` over one
    /// positive step; this is not a dosage, treatment, or human model.
    /// No state change is committed until all observations are finite.
    pub fn advance_linear_inlet(
        &mut self,
        step: StepMs,
        start: FlowMlPerS,
        end: FlowMlPerS,
    ) -> Result<ReservoirStep, ReservoirError> {
        if start == end {
            return self.advance(step, start);
        }
        let elapsed = self
            .state
            .elapsed
            .checked_advance(step)
            .ok_or(ReservoirError::ClockOverflow)?;
        let seconds = (step.as_millis() as f64) / 1000.0;
        let x = seconds / self.time_constant_s;
        let a = start.get() * seconds;
        let b = end.get() * seconds;
        if !x.is_finite() || !a.is_finite() || !b.is_finite() || x == 0.0 {
            return Err(ReservoirError::NumericRange);
        }
        let weights = crate::linear_reservoir_kernel::linear_weights(x);
        let old = self.state.excess_volume.get();
        let entered = a.mul_add(0.5, 0.5 * b);
        let volume = b.mul_add(
            weights.stored[1],
            a.mul_add(weights.stored[0], old * (-x).exp()),
        );
        let exited = b.mul_add(
            weights.drained[1],
            a.mul_add(weights.drained[0], old * -(-x).exp_m1()),
        );
        if !entered.is_finite() || !volume.is_finite() || !exited.is_finite() {
            return Err(ReservoirError::NumericRange);
        }
        let state = Self::observe(
            VolumeMl(volume),
            elapsed,
            self.downstream,
            self.compliance,
            self.time_constant_s,
        )?;
        self.state = state;
        Ok(ReservoirStep {
            entered: VolumeMl(entered),
            exited: VolumeMl(exited),
            end: state,
        })
    }

    /// Evolve over one positive duration with the supplied constant inflow.
    /// On any error, both storage and clock are unchanged.
    pub fn advance(
        &mut self,
        step: StepMs,
        inflow: FlowMlPerS,
    ) -> Result<ReservoirStep, ReservoirError> {
        let elapsed = self
            .state
            .elapsed
            .checked_advance(step)
            .ok_or(ReservoirError::ClockOverflow)?;
        let seconds = (step.as_millis() as f64) / 1000.0;
        let x = seconds / self.time_constant_s;
        let entered = inflow.get() * seconds;
        if !x.is_finite() || !entered.is_finite() {
            return Err(ReservoirError::NumericRange);
        }
        let old = self.state.excess_volume.get();
        let released = -(-x).exp_m1();
        // Of the constant-input volume, phi is still stored at the end.
        let phi = if x == 0.0 { 1.0 } else { released / x };
        // For small x, subtraction in 1 - phi hides small outflow. Use
        // x/2 - x²/6 + x³/24 - x⁴/120, whose omitted term is < 2e-23 here.
        let drain_share = if x < 1e-4 {
            x * (0.5 + x * (-1.0 / 6.0 + x * (1.0 / 24.0 - x / 120.0)))
        } else {
            1.0 - phi
        };
        let stored = entered.mul_add(phi, old * (-x).exp());
        let exited = entered.mul_add(drain_share, old * released);
        if !stored.is_finite() || !exited.is_finite() {
            return Err(ReservoirError::NumericRange);
        }
        let state = Self::observe(
            VolumeMl(stored),
            elapsed,
            self.downstream,
            self.compliance,
            self.time_constant_s,
        )?;
        self.state = state;
        Ok(ReservoirStep {
            entered: VolumeMl(entered),
            exited: VolumeMl(exited),
            end: state,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::LN_2;

    fn model(volume: f64, time_constant: f64) -> ArterialReservoir {
        ArterialReservoir::new(
            PressureMmhg::new(1.0).unwrap(),
            ComplianceMlPerMmhg::new(2.0).unwrap(),
            ResistanceMmhgSPerMl::new(time_constant / 2.0).unwrap(),
            VolumeMl::new(volume).unwrap(),
        )
        .unwrap()
    }

    fn advance(model: &mut ArterialReservoir, ms: u64, inflow: f64) -> ReservoirStep {
        model
            .advance(
                StepMs::from_millis(ms).unwrap(),
                FlowMlPerS::new(inflow).unwrap(),
            )
            .unwrap()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-12, "{a} vs {b}");
    }

    #[test]
    fn synthetic_linear_inlet_has_ordered_response_and_exact_split_limit() {
        let start = model(2.0, 1.0 / LN_2);
        let (mut up, mut down, mut split, mut flat, mut legacy) =
            (start, start, start, start, start);
        let f = |x| FlowMlPerS::new(x).unwrap();
        let duration = StepMs::from_millis(1000).unwrap();
        let half = StepMs::from_millis(500).unwrap();
        let whole = up.advance_linear_inlet(duration, f(0.0), f(4.0)).unwrap();
        let reverse = down.advance_linear_inlet(duration, f(4.0), f(0.0)).unwrap();
        let first = split.advance_linear_inlet(half, f(0.0), f(2.0)).unwrap();
        let last = split.advance_linear_inlet(half, f(2.0), f(4.0)).unwrap();
        near(
            whole.end.excess_volume.get(),
            1.0 + 4.0 * (1.0 - 0.5 / LN_2) / LN_2,
        );
        near(whole.entered.get(), reverse.entered.get());
        assert!(whole.end.excess_volume.get() > reverse.end.excess_volume.get());
        near(whole.end.excess_volume.get(), last.end.excess_volume.get());
        near(whole.exited.get(), first.exited.get() + last.exited.get());
        near(
            2.0 + whole.entered.get(),
            whole.end.excess_volume.get() + whole.exited.get(),
        );
        assert_eq!(whole.end.elapsed.as_millis(), 1000);
        assert_eq!(
            flat.advance_linear_inlet(duration, f(2.0), f(2.0)),
            legacy.advance(duration, f(2.0))
        );
        let retained = up;
        assert!(
            up.advance_linear_inlet(StepMs::from_millis(2000).unwrap(), f(0.0), f(f64::MAX))
                .is_err()
        );
        assert_eq!(up, retained);
    }

    #[test]
    fn exact_steady_balance_and_reference() {
        let mut reservoir = model(6.0, 3.0);
        let result = advance(&mut reservoir, 1500, 2.0);
        near(result.end.excess_volume.get(), 6.0);
        near(result.end.relative_pressure.get(), 3.0);
        near(result.end.upstream_pressure.get(), 4.0);
        near(result.end.outflow.get(), 2.0);
        near(result.entered.get(), 3.0);
        near(result.exited.get(), 3.0);
    }

    #[test]
    fn analytically_chosen_half_life_with_zero_inflow() {
        let mut reservoir = model(8.0, 1.0 / LN_2);
        let first = advance(&mut reservoir, 1000, 0.0);
        near(first.end.excess_volume.get(), 4.0);
        near(first.exited.get(), 4.0);
        near(first.end.outflow.get(), 4.0 * LN_2);
        let second = advance(&mut reservoir, 1000, 0.0);
        near(second.end.excess_volume.get(), 2.0);
        near(second.exited.get(), 2.0);
    }

    #[test]
    fn conservation_positivity_and_subdivision() {
        let mut whole = model(1.0, 2.0);
        let mut split = whole;
        let one = advance(&mut whole, 4100, 3.0);
        let left = advance(&mut split, 100, 3.0);
        let right = advance(&mut split, 4000, 3.0);
        near(one.end.excess_volume.get(), right.end.excess_volume.get());
        near(one.exited.get(), left.exited.get() + right.exited.get());
        near(
            1.0 + one.entered.get(),
            one.end.excess_volume.get() + one.exited.get(),
        );
        assert_eq!(one.end.elapsed, right.end.elapsed);
        let mut empty = model(0.0, 1e20);
        let tiny = advance(&mut empty, 1, 1.0);
        assert!(tiny.exited.get() > 0.0);
        assert!(tiny.end.excess_volume.get() > 0.0);
        near(
            tiny.entered.get(),
            tiny.exited.get() + tiny.end.excess_volume.get(),
        );
    }

    #[test]
    fn invalid_inputs_and_late_errors_are_atomic() {
        assert_eq!(FlowMlPerS::new(-1.0), Err(ReservoirError::InvalidQuantity));
        assert_eq!(
            VolumeMl::new(f64::NAN),
            Err(ReservoirError::InvalidQuantity)
        );
        assert_eq!(
            PressureMmhg::new(f64::INFINITY),
            Err(ReservoirError::InvalidQuantity)
        );
        assert_eq!(
            ResistanceMmhgSPerMl::new(0.0),
            Err(ReservoirError::InvalidQuantity)
        );
        assert_eq!(
            ComplianceMlPerMmhg::new(0.0),
            Err(ReservoirError::InvalidQuantity)
        );
        let mut reservoir = model(4.0, 2.0);
        let before = reservoir.state();
        assert_eq!(
            reservoir.advance(
                StepMs::from_millis(2000).unwrap(),
                FlowMlPerS::new(f64::MAX).unwrap()
            ),
            Err(ReservoirError::NumericRange)
        );
        assert_eq!(reservoir.state(), before);
        advance(&mut reservoir, u64::MAX, 0.0);
        let before = reservoir.state();
        assert_eq!(
            reservoir.advance(
                StepMs::from_millis(1).unwrap(),
                FlowMlPerS::new(0.0).unwrap()
            ),
            Err(ReservoirError::ClockOverflow)
        );
        assert_eq!(reservoir.state(), before);
    }
}
