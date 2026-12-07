//! A fictional compliant liquid store between two prescribed gauge boundaries.
//!
//! With excess storage `V` (mL), compliance `C` (mL/Pa) and held external
//! pressure `P_ext`, chamber pressure is `P_ch = P_ext + V/C`. Signed
//! fluxes are `Q_in = G_in (P_source - P_ch)` and
//! `Q_out = G_out (P_ch - P_sink)`. Volume solves
//! `dV/dt = Q_in - Q_out` with the boundaries held constant.
//!
//! This implements a scalar mechanical principle only. It has no valves,
//! collapse, anatomical interpretation or clinical calibration. Integrals
//! are for the held step; they are not instantaneous terminal fluxes.

use crate::units::positive_part;
use crate::{
    shared_gauge_pressure::GaugePressurePa,
    units::{ElapsedMs, StepMs},
};

/// Held gauge pressures referred to one common datum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquidGaugeBoundaries {
    pub external: GaugePressurePa,
    pub source: GaugePressurePa,
    pub sink: GaugePressurePa,
}

/// Terminal state and signed flux observations over one accepted step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquidGaugeStep {
    pub elapsed_ms: u64,
    pub volume_ml: f64,
    pub chamber: GaugePressurePa,
    /// Terminal source-to-chamber flow, signed.
    pub inlet_ml_per_s: f64,
    /// Terminal chamber-to-sink flow, signed.
    pub outlet_ml_per_s: f64,
    /// Time integral of the signed source-to-chamber flow.
    pub entered_ml: f64,
    /// Time integral of the signed chamber-to-sink flow.
    pub exited_ml: f64,
}

/// Invalid model or an unrepresentable transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PressureDrivenLiquidError {
    Compliance,
    Conductance,
    Volume,
    NegativeEquilibrium,
    ClockOverflow,
    NumericRange,
}

/// Nonnegative compliant storage with two signed pressure-driven boundaries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressureDrivenLiquid {
    compliance: f64,
    inlet: f64,
    outlet: f64,
    rate: f64,
    inlet_weight: f64,
    volume_ml: f64,
    elapsed: ElapsedMs,
}

impl PressureDrivenLiquid {
    /// Start at time zero with finite positive parameters and finite storage.
    pub fn new(
        compliance_ml_per_pa: f64,
        inlet_conductance_ml_per_s_per_pa: f64,
        outlet_conductance_ml_per_s_per_pa: f64,
        volume_ml: f64,
    ) -> Result<Self, PressureDrivenLiquidError> {
        use PressureDrivenLiquidError as Error;

        let compliance = compliance_ml_per_pa;
        let inlet = inlet_conductance_ml_per_s_per_pa;
        let outlet = outlet_conductance_ml_per_s_per_pa;
        if !compliance.is_finite() || compliance <= 0.0 {
            return Err(Error::Compliance);
        }
        if !inlet.is_finite() || inlet <= 0.0 || !outlet.is_finite() || outlet <= 0.0 {
            return Err(Error::Conductance);
        }
        let conductance_sum = inlet + outlet;
        let rate = conductance_sum / compliance;
        if !conductance_sum.is_finite() || !rate.is_finite() || rate <= 0.0 {
            return Err(Error::NumericRange);
        }
        if !volume_ml.is_finite() || volume_ml < 0.0 {
            return Err(Error::Volume);
        }
        if !(volume_ml / compliance).is_finite() {
            return Err(Error::NumericRange);
        }
        Ok(Self {
            compliance,
            inlet,
            outlet,
            rate,
            inlet_weight: inlet / conductance_sum,
            volume_ml: positive_part(volume_ml),
            elapsed: ElapsedMs::ZERO,
        })
    }

    /// The current nonnegative excess storage in mL.
    #[must_use]
    pub const fn volume_ml(&self) -> f64 {
        self.volume_ml
    }

    /// Exact time frontier in simulation milliseconds.
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed.as_millis()
    }

    /// Apply the analytic held solution; both time and volume roll back on error.
    pub fn advance(
        &mut self,
        step: StepMs,
        boundaries: LiquidGaugeBoundaries,
    ) -> Result<LiquidGaugeStep, PressureDrivenLiquidError> {
        use PressureDrivenLiquidError as Error;

        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(Error::ClockOverflow)?;
        let source = boundaries
            .source
            .inside_minus_outside(boundaries.external)
            .map_err(|_| Error::NumericRange)?
            .pascals();
        let sink = boundaries
            .sink
            .inside_minus_outside(boundaries.external)
            .map_err(|_| Error::NumericRange)?
            .pascals();
        let other_weight = self.outlet / (self.inlet + self.outlet);
        let difference = source - sink;
        let equilibrium_pa = if difference.is_finite() {
            // Anchor to the larger conductance's pressure and weight the
            // smaller contribution explicitly if its complement rounds to 1.
            if self.inlet <= self.outlet {
                difference.mul_add(self.inlet_weight, sink)
            } else {
                (-difference).mul_add(other_weight, source)
            }
        } else {
            // Opposite signs can make the raw difference overflow although
            // the convex weighted sum remains finite.
            source.mul_add(self.inlet_weight, sink * other_weight)
        };
        if !equilibrium_pa.is_finite() {
            return Err(Error::NumericRange);
        }
        if equilibrium_pa < 0.0 {
            return Err(Error::NegativeEquilibrium);
        }
        let equilibrium_ml = equilibrium_pa * self.compliance;
        let seconds = (step.as_millis() as f64) / 1000.0;
        let x = self.rate * seconds;
        if !x.is_finite() || x <= 0.0 || !equilibrium_ml.is_finite() {
            return Err(Error::NumericRange);
        }

        let relax = -(-x).exp_m1();
        let initial_weight_average = relax / x;
        let difference_ml = equilibrium_ml - self.volume_ml;
        let volume_ml = if relax <= 0.5 {
            difference_ml.mul_add(relax, self.volume_ml)
        } else {
            // Recover a small positive tail at a zero equilibrium even
            // when the complementary relaxation has rounded to 1.
            (-difference_ml).mul_add((-x).exp(), equilibrium_ml)
        };
        let average_ml = if initial_weight_average > 0.5 {
            let equilibrium_weight_average = if x < 1e-4 {
                // Series for 1 - (1 - exp(-x))/x avoids losing the small
                // equilibrium contribution to the integrated boundary fluxes.
                x * (0.5 + x * (-1.0 / 6.0 + x * (1.0 / 24.0 - x / 120.0)))
            } else {
                1.0 - initial_weight_average
            };
            difference_ml.mul_add(equilibrium_weight_average, self.volume_ml)
        } else {
            (-difference_ml).mul_add(initial_weight_average, equilibrium_ml)
        };
        let end_pa = volume_ml / self.compliance;
        let average_pa = average_ml / self.compliance;
        let chamber = GaugePressurePa::from_pa(boundaries.external.pascals() + end_pa)
            .map_err(|_| Error::NumericRange)?;
        let inlet = (source - end_pa) * self.inlet;
        let outlet = (end_pa - sink) * self.outlet;
        let entered = ((source - average_pa) * self.inlet) * seconds;
        let exited = ((average_pa - sink) * self.outlet) * seconds;
        if ![volume_ml, average_ml, inlet, outlet, entered, exited]
            .into_iter()
            .all(f64::is_finite)
        {
            return Err(Error::NumericRange);
        }
        self.elapsed = elapsed;
        self.volume_ml = positive_part(volume_ml);
        Ok(LiquidGaugeStep {
            elapsed_ms: elapsed.as_millis(),
            volume_ml: self.volume_ml,
            chamber,
            inlet_ml_per_s: inlet,
            outlet_ml_per_s: outlet,
            entered_ml: entered,
            exited_ml: exited,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::LN_2;

    fn gauge(pa: f64) -> GaugePressurePa {
        GaugePressurePa::from_pa(pa).unwrap()
    }

    fn inputs(external: f64, source: f64, sink: f64) -> LiquidGaugeBoundaries {
        LiquidGaugeBoundaries {
            external: gauge(external),
            source: gauge(source),
            sink: gauge(sink),
        }
    }

    fn duration() -> StepMs {
        StepMs::from_millis(1000).unwrap()
    }

    fn model(volume: f64) -> PressureDrivenLiquid {
        PressureDrivenLiquid::new(1.0, LN_2 / 2.0, LN_2 / 2.0, volume).unwrap()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-13, "{a} vs {b}");
    }

    #[test]
    fn exact_half_life_signed_reverse_flux_and_integral_closure() {
        let mut chamber = model(0.0);
        // Relative source 0, relative sink 8: equilibrium volume 4 mL.
        // Both directed terminal flows are negative (sink feeds chamber,
        // which also discharges into the source).
        let row = chamber.advance(duration(), inputs(1.0, 1.0, 9.0)).unwrap();
        assert_eq!(row.elapsed_ms, 1000);
        near(row.volume_ml, 2.0);
        near(row.chamber.pascals(), 3.0);
        near(row.inlet_ml_per_s, -LN_2);
        near(row.outlet_ml_per_s, -3.0 * LN_2);
        near(row.entered_ml, 1.0 - 2.0 * LN_2);
        near(row.exited_ml, -1.0 - 2.0 * LN_2);
        near(row.entered_ml - row.exited_ml, row.volume_ml);
    }

    #[test]
    fn shifting_all_three_gauges_changes_only_absolute_chamber_pressure() {
        let mut original = model(2.0);
        let mut shifted = original;
        let a = original
            .advance(duration(), inputs(-1.0, 8.0, 0.0))
            .unwrap();
        let b = shifted
            .advance(duration(), inputs(999.0, 1008.0, 1000.0))
            .unwrap();
        assert_eq!(original, shifted);
        assert_eq!(
            (
                a.inlet_ml_per_s,
                a.outlet_ml_per_s,
                a.entered_ml,
                a.exited_ml
            ),
            (
                b.inlet_ml_per_s,
                b.outlet_ml_per_s,
                b.entered_ml,
                b.exited_ml
            )
        );
        near(b.chamber.pascals() - a.chamber.pascals(), 1000.0);
        near(2.0 + a.entered_ml - a.exited_ml, a.volume_ml);
    }

    #[test]
    fn negative_equilibrium_and_late_pressure_overflow_leave_state_unchanged() {
        type Error = PressureDrivenLiquidError;
        assert_eq!(
            PressureDrivenLiquid::new(0.0, 1.0, 1.0, 0.0),
            Err(Error::Compliance)
        );
        assert_eq!(
            PressureDrivenLiquid::new(1.0, f64::NAN, 1.0, 0.0),
            Err(Error::Conductance)
        );
        assert_eq!(
            PressureDrivenLiquid::new(1.0, 1.0, 1.0, -1.0),
            Err(Error::Volume)
        );
        let mut chamber = model(f64::MAX);
        let before = chamber;
        assert_eq!(
            chamber.advance(duration(), inputs(1.0, 0.0, 0.0)),
            Err(Error::NegativeEquilibrium)
        );
        assert_eq!(chamber, before);
        assert_eq!(
            chamber.advance(duration(), inputs(f64::MAX, f64::MAX, f64::MAX)),
            Err(Error::NumericRange)
        );
        assert_eq!(chamber, before);
    }
    #[test]
    fn fast_decay_preserves_representable_positive_tail() {
        let mut chamber = PressureDrivenLiquid::new(1.0, 20.0, 20.0, 1.0).unwrap();
        let row = chamber.advance(duration(), inputs(0.0, 0.0, 0.0)).unwrap();
        assert_eq!(row.volume_ml, (-40.0_f64).exp());
        assert!(row.volume_ml > 0.0);
    }
}
