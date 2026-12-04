//! Two fictional compliant liquid stores connected by one bidirectional link.
//!
//! Each prescribed external gauge is held constant during a step. Chamber
//! gauge `P_i = P_ext_i + V_i/C_i`; signed A-to-B flow
//! `Q = G (P_A - P_B)`. With one conserved total `T`, the single state
//! `V_A` relaxes to `(T/C_B - (P_ext_A - P_ext_B))/(1/C_A + 1/C_B)`
//! with rate `G (1/C_A+1/C_B)`. An equilibrium outside `[0,T]` is
//! rejected rather than modeling collapse. No pumps, valves, real-world
//! settings or clinical interpretation are provided.

use crate::{
    shared_gauge_pressure::GaugePressurePa,
    units::{ElapsedMs, StepMs},
};

/// Bounds of this synthetic arithmetic domain, not typical application values.
pub const MAX_PAIR_TOTAL_ML: f64 = 1e12;
pub const MAX_PAIR_GAUGE_ABS_PA: f64 = 1e12;
pub const MIN_PAIR_COEFFICIENT: f64 = 1e-12;
pub const MAX_PAIR_COEFFICIENT: f64 = 1e12;

/// Invalid parameters, unsupported equilibrium, or a failed transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClosedCompliantPairError {
    Volume,
    Total,
    Compliance,
    Conductance,
    GaugeRange,
    EquilibriumOutsideStorage,
    ClockOverflow,
    NumericRange,
}

/// Signed transfer through the single link and terminal state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosedCompliantPairStep {
    pub elapsed_ms: u64,
    pub a_ml: f64,
    pub b_ml: f64,
    pub pressure_a: GaugePressurePa,
    pub pressure_b: GaugePressurePa,
    /// Integrated transfer over this phase, positive from A to B.
    pub transferred_a_to_b_ml: f64,
    /// Instantaneous flow at the end of the phase, positive from A to B.
    pub terminal_flow_a_to_b_ml_per_s: f64,
}

/// Owns the total exactly once; B is always derived from total minus A.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosedCompliantPair {
    total_ml: f64,
    a_ml: f64,
    inverse_compliance_a: f64,
    inverse_compliance_b: f64,
    inverse_compliance_sum: f64,
    conductance: f64,
    rate_per_s: f64,
    elapsed: ElapsedMs,
}

impl ClosedCompliantPair {
    /// Start at simulation time zero from two nonnegative volumes.
    pub fn new(
        initial_a_ml: f64,
        initial_b_ml: f64,
        compliance_a_ml_per_pa: f64,
        compliance_b_ml_per_pa: f64,
        link_ml_per_s_per_pa: f64,
    ) -> Result<Self, ClosedCompliantPairError> {
        use ClosedCompliantPairError as Error;

        if ![initial_a_ml, initial_b_ml]
            .into_iter()
            .all(|volume| volume.is_finite() && volume >= 0.0)
        {
            return Err(Error::Volume);
        }
        let total_ml = initial_a_ml + initial_b_ml;
        if !(0.0..=MAX_PAIR_TOTAL_ML).contains(&total_ml) {
            return Err(Error::Total);
        }
        let range = MIN_PAIR_COEFFICIENT..=MAX_PAIR_COEFFICIENT;
        if !range.contains(&compliance_a_ml_per_pa) || !range.contains(&compliance_b_ml_per_pa) {
            return Err(Error::Compliance);
        }
        if !range.contains(&link_ml_per_s_per_pa) {
            return Err(Error::Conductance);
        }
        let inverse_compliance_a = compliance_a_ml_per_pa.recip();
        let inverse_compliance_b = compliance_b_ml_per_pa.recip();
        let inverse_compliance_sum = inverse_compliance_a + inverse_compliance_b;
        Ok(Self {
            total_ml: total_ml.max(0.0),
            a_ml: initial_a_ml.max(0.0),
            inverse_compliance_a,
            inverse_compliance_b,
            inverse_compliance_sum,
            conductance: link_ml_per_s_per_pa,
            rate_per_s: link_ml_per_s_per_pa * inverse_compliance_sum,
            elapsed: ElapsedMs::ZERO,
        })
    }

    /// The one stored total, before the derived display split.
    #[must_use]
    pub const fn total_ml(&self) -> f64 {
        self.total_ml
    }

    /// Current [A, B] volumes; B is derived and can round at tiny proportions.
    #[must_use]
    pub fn amounts_ml(&self) -> [f64; 2] {
        [self.a_ml, self.total_ml - self.a_ml]
    }

    /// Exact time frontier in simulation milliseconds.
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed.as_millis()
    }

    /// Advance the held analytic state; neither time nor storage changes on failure.
    pub fn advance(
        &mut self,
        step: StepMs,
        external_a: GaugePressurePa,
        external_b: GaugePressurePa,
    ) -> Result<ClosedCompliantPairStep, ClosedCompliantPairError> {
        use ClosedCompliantPairError as Error;

        let externals = [external_a.pascals(), external_b.pascals()];
        if externals
            .into_iter()
            .any(|value| value.abs() > MAX_PAIR_GAUGE_ABS_PA)
        {
            return Err(Error::GaugeRange);
        }
        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(Error::ClockOverflow)?;
        let offset = externals[0] - externals[1];
        // At A=0 and A=T, the pressure difference must enclose zero.
        // Check before dividing, so an out-of-range equilibrium cannot
        // accidentally round back into the allowed interval.
        let min_offset = -(self.total_ml * self.inverse_compliance_a);
        let max_offset = self.total_ml * self.inverse_compliance_b;
        if offset < min_offset || offset > max_offset {
            return Err(Error::EquilibriumOutsideStorage);
        }
        let equilibrium =
            ((max_offset - offset) / self.inverse_compliance_sum).clamp(0.0, self.total_ml);
        let x = self.rate_per_s * (step.as_millis() as f64 / 1000.0);
        let relaxation = -(-x).exp_m1();
        let displacement = self.a_ml - equilibrium;
        let next_a = if relaxation <= 0.5 {
            (-displacement).mul_add(relaxation, self.a_ml)
        } else {
            // Recover a small positive tail if relaxation rounded to 1.
            displacement.mul_add((-x).exp(), equilibrium)
        };
        let next_b = self.total_ml - next_a;
        let relative_a = next_a * self.inverse_compliance_a;
        let relative_b = next_b * self.inverse_compliance_b;
        let pressure_a =
            GaugePressurePa::from_pa(externals[0] + relative_a).map_err(|_| Error::NumericRange)?;
        let pressure_b =
            GaugePressurePa::from_pa(externals[1] + relative_b).map_err(|_| Error::NumericRange)?;
        // The modeled endpoint pressure difference is proportional to the
        // remaining displacement. This also keeps a tiny nonzero tail at
        // an endpoint when subtracting absolute gauges would erase it.
        let terminal = (displacement * (-x).exp()) * self.rate_per_s;
        let transfer = displacement * relaxation;
        if !terminal.is_finite()
            || !transfer.is_finite()
            || !(0.0..=self.total_ml).contains(&next_a)
        {
            return Err(Error::NumericRange);
        }

        self.a_ml = next_a.max(0.0);
        self.elapsed = elapsed;
        Ok(ClosedCompliantPairStep {
            elapsed_ms: elapsed.as_millis(),
            a_ml: self.a_ml,
            b_ml: next_b,
            pressure_a,
            pressure_b,
            transferred_a_to_b_ml: if transfer == 0.0 { 0.0 } else { transfer },
            terminal_flow_a_to_b_ml_per_s: if terminal == 0.0 { 0.0 } else { terminal },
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

    fn duration() -> StepMs {
        StepMs::from_millis(1000).unwrap()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-13, "{a} vs {b}");
    }

    #[test]
    fn exact_half_life_changes_direction_and_conserves_total() {
        let mut pair = ClosedCompliantPair::new(1.0, 7.0, 1.0, 1.0, LN_2 / 2.0).unwrap();
        let first = pair.advance(duration(), gauge(0.0), gauge(0.0)).unwrap();
        near(first.a_ml, 2.5);
        near(first.transferred_a_to_b_ml, -1.5);
        near(first.terminal_flow_a_to_b_ml_per_s, -1.5 * LN_2);
        let second = pair.advance(duration(), gauge(4.0), gauge(0.0)).unwrap();
        near(second.a_ml, 2.25);
        near(second.transferred_a_to_b_ml, 0.25);
        near(second.terminal_flow_a_to_b_ml_per_s, 0.25 * LN_2);
        assert_eq!(second.elapsed_ms, 2000);
        assert_eq!(pair.total_ml(), 8.0);
        for row in [first, second] {
            near(row.a_ml + row.b_ml, 8.0);
            near(
                row.terminal_flow_a_to_b_ml_per_s,
                (row.pressure_a.pascals() - row.pressure_b.pascals()) * LN_2 / 2.0,
            );
        }
    }

    #[test]
    fn distinct_compliances_and_common_datum_shift_keep_the_same_transfer() {
        let mut pair = ClosedCompliantPair::new(2.0, 4.0, 1.0, 2.0, 2.0 * LN_2 / 3.0).unwrap();
        let mut shifted = pair;
        let a = pair.advance(duration(), gauge(1.5), gauge(2.0)).unwrap();
        let b = shifted
            .advance(duration(), gauge(1001.5), gauge(1002.0))
            .unwrap();
        assert_eq!(pair, shifted);
        // Unequal compliances: rate ln(2), equilibrium A=(6/2+0.5)/1.5.
        near(a.a_ml, (2.0 + 3.5 / 1.5) / 2.0);
        near(b.pressure_a.pascals() - a.pressure_a.pascals(), 1000.0);
        near(b.pressure_b.pascals() - a.pressure_b.pascals(), 1000.0);
        assert_eq!(a.transferred_a_to_b_ml, b.transferred_a_to_b_ml);
    }

    #[test]
    fn unsupported_equilibrium_and_gauge_fail_without_changing_frontier() {
        type Error = ClosedCompliantPairError;
        assert_eq!(
            ClosedCompliantPair::new(-1.0, 1.0, 1.0, 1.0, 1.0),
            Err(Error::Volume)
        );
        assert_eq!(
            ClosedCompliantPair::new(1.0, 1.0, 0.0, 1.0, 1.0),
            Err(Error::Compliance)
        );
        assert_eq!(
            ClosedCompliantPair::new(1.0, 1.0, 1.0, 1.0, f64::NAN),
            Err(Error::Conductance)
        );
        let mut model = ClosedCompliantPair::new(1.0, 1.0, 1.0, 1.0, 1.0).unwrap();
        let before = model;
        for result in [
            model.advance(duration(), gauge(3.0), gauge(0.0)),
            model.advance(duration(), gauge(0.0), gauge(3.0)),
        ] {
            assert_eq!(result, Err(Error::EquilibriumOutsideStorage));
            assert_eq!(model, before);
        }
        assert_eq!(
            model.advance(duration(), gauge(f64::MAX), gauge(0.0)),
            Err(Error::GaugeRange)
        );
        assert_eq!(model, before);
        // Equilibrium at a boundary is allowed, and the positive tail is
        // preserved even if expm1 rounded relaxation to exactly one.
        let mut fast = ClosedCompliantPair::new(1.0, 1.0, 1.0, 1.0, 20.0).unwrap();
        let tail = fast.advance(duration(), gauge(2.0), gauge(0.0)).unwrap();
        assert_eq!(tail.a_ml, (-40.0_f64).exp());
        assert!(tail.terminal_flow_a_to_b_ml_per_s > 0.0);
        let max = StepMs::from_millis(u64::MAX).unwrap();
        model.advance(max, gauge(0.0), gauge(0.0)).unwrap();
        let before = model;
        assert_eq!(
            model.advance(duration(), gauge(0.0), gauge(0.0)),
            Err(Error::ClockOverflow)
        );
        assert_eq!(model, before);
    }
}
