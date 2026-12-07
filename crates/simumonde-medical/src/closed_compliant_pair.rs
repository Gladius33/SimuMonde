//! Two fictional compliant liquid stores connected by one bidirectional link.
//!
//! Each prescribed external gauge is held constant during a step. Chamber
//! gauge `P_i = P_ext_i + V_i/C_i`; signed A-to-B flow
//! `Q = G (P_A - P_B)`. With one conserved total `T`, the single state
//! `V_A` relaxes to `(T/C_B - (P_ext_A - P_ext_B))/(1/C_A + 1/C_B)`
//! with rate `G (1/C_A+1/C_B)`. An equilibrium outside `[0,T]` is
//! rejected rather than modeling collapse. No pumps, valves, real-world
//! settings or clinical interpretation are provided.

use crate::units::positive_part;
use crate::{
    shared_gauge_pressure::GaugePressurePa,
    units::{ElapsedMs, StepMs},
};

/// Bounds of this synthetic arithmetic domain, not typical application values.
pub const MAX_PAIR_TOTAL_ML: f64 = 1e12;
pub const MAX_PAIR_GAUGE_ABS_PA: f64 = 1e12;
/// Largest imposed B-to-A return boundary in synthetic mL/s.
pub const MAX_PAIR_RETURN_ML_PER_S: f64 = 1e12;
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
    ReturnFlow,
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

/// Terminal paired state plus distinct imposed and net transfer accounting.
///
/// The transfer and terminal flow in `state` refer only to the passive link.
/// The return path is nonnegative B-to-A; net signed A-to-B equals passive
/// transfer minus that imposed return, up to float rounding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosedCompliantReturnStep {
    pub state: ClosedCompliantPairStep,
    pub returned_b_to_a_ml: f64,
    pub net_transferred_a_to_b_ml: f64,
}

/// Gross nonnegative passive volumes and the ordinary held return result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalPassiveStep {
    pub liquid: ClosedCompliantReturnStep,
    pub forward_a_to_b_ml: f64,
    pub reverse_b_to_a_ml: f64,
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
            total_ml: positive_part(total_ml),
            a_ml: positive_part(initial_a_ml),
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

    /// Authoritative snapshot order: total, A, both inverse compliances, conductance.
    pub(crate) const fn checkpoint_values(&self) -> [f64; 5] {
        [
            self.total_ml,
            self.a_ml,
            self.inverse_compliance_a,
            self.inverse_compliance_b,
            self.conductance,
        ]
    }

    pub(crate) fn from_checkpoint_values(
        elapsed: ElapsedMs,
        values: [f64; 5],
    ) -> Result<Self, ClosedCompliantPairError> {
        use ClosedCompliantPairError as Error;
        let [
            total_ml,
            a_ml,
            inverse_compliance_a,
            inverse_compliance_b,
            conductance,
        ] = values;
        if !(0.0..=MAX_PAIR_TOTAL_ML).contains(&total_ml) {
            return Err(Error::Total);
        }
        if !(0.0..=total_ml).contains(&a_ml) {
            return Err(Error::Volume);
        }
        let inverse_range = MAX_PAIR_COEFFICIENT.recip()..=MIN_PAIR_COEFFICIENT.recip();
        if !inverse_range.contains(&inverse_compliance_a)
            || !inverse_range.contains(&inverse_compliance_b)
        {
            return Err(Error::Compliance);
        }
        if !(MIN_PAIR_COEFFICIENT..=MAX_PAIR_COEFFICIENT).contains(&conductance) {
            return Err(Error::Conductance);
        }
        let inverse_compliance_sum = inverse_compliance_a + inverse_compliance_b;
        Ok(Self {
            total_ml,
            a_ml,
            inverse_compliance_a,
            inverse_compliance_b,
            inverse_compliance_sum,
            conductance,
            rate_per_s: conductance * inverse_compliance_sum,
            elapsed,
        })
    }

    fn checked_gauges(
        external_a: GaugePressurePa,
        external_b: GaugePressurePa,
    ) -> Result<[f64; 2], ClosedCompliantPairError> {
        let externals = [external_a.pascals(), external_b.pascals()];
        if externals
            .into_iter()
            .any(|value| value.abs() > MAX_PAIR_GAUGE_ABS_PA)
        {
            return Err(ClosedCompliantPairError::GaugeRange);
        }
        Ok(externals)
    }

    fn equilibrium_a(&self, externals: [f64; 2]) -> Result<f64, ClosedCompliantPairError> {
        self.equilibrium_for_offset(externals[0] - externals[1])
    }

    fn equilibrium_for_offset(&self, offset: f64) -> Result<f64, ClosedCompliantPairError> {
        // At A=0 and A=T, the pressure difference must enclose zero.
        // Check before dividing, so an out-of-range equilibrium cannot
        // accidentally round back into the allowed interval.
        let min_offset = -(self.total_ml * self.inverse_compliance_a);
        let max_offset = self.total_ml * self.inverse_compliance_b;
        if offset < min_offset || offset > max_offset {
            return Err(ClosedCompliantPairError::EquilibriumOutsideStorage);
        }
        Ok(((max_offset - offset) / self.inverse_compliance_sum).clamp(0.0, self.total_ml))
    }

    fn step_ratio(&self, step: StepMs) -> f64 {
        self.rate_per_s * (step.as_millis() as f64 / 1000.0)
    }

    /// Return the analytic periodic start of two repeating held phases.
    ///
    /// The receiver supplies only parameters and authoritative total; its
    /// current amount and elapsed time are not used. Both phases must
    /// support an equilibrium in the existing storage domain. This is the
    /// fixed point of the two analytic maps, not a series of warm-up steps.
    pub fn periodic_pair(
        &self,
        first: (StepMs, GaugePressurePa, GaugePressurePa),
        second: (StepMs, GaugePressurePa, GaugePressurePa),
    ) -> Result<Self, ClosedCompliantPairError> {
        use ClosedCompliantPairError as Error;

        let first_eq = self.equilibrium_a(Self::checked_gauges(first.1, first.2)?)?;
        let second_eq = self.equilibrium_a(Self::checked_gauges(second.1, second.2)?)?;
        let first_x = self.step_ratio(first.0);
        let second_x = self.step_ratio(second.0);
        let period_x = first_x + second_x;
        // Normalized coefficients of the periodic affine fixed point:
        // w1 = (1 - exp(-x1)) exp(-x2) / (1 - exp(-(x1+x2)))
        // w2 = (1 - exp(-x2)) / (1 - exp(-(x1+x2))).
        let period_release = -(-period_x).exp_m1();
        if !period_release.is_finite() || period_release <= 0.0 {
            return Err(Error::NumericRange);
        }
        let a_ml = if first_eq <= second_eq {
            let second_weight = -(-second_x).exp_m1() / period_release;
            (second_eq - first_eq).mul_add(second_weight, first_eq)
        } else {
            let first_weight = (-(-first_x).exp_m1() / period_release) * (-second_x).exp();
            (first_eq - second_eq).mul_add(first_weight, second_eq)
        };
        if !(0.0..=self.total_ml).contains(&a_ml) {
            return Err(Error::NumericRange);
        }
        Ok(Self {
            a_ml: positive_part(a_ml),
            elapsed: ElapsedMs::ZERO,
            ..*self
        })
    }

    /// Advance the held analytic state; neither time nor storage changes on failure.
    pub fn advance(
        &mut self,
        step: StepMs,
        external_a: GaugePressurePa,
        external_b: GaugePressurePa,
    ) -> Result<ClosedCompliantPairStep, ClosedCompliantPairError> {
        use ClosedCompliantPairError as Error;

        let externals = Self::checked_gauges(external_a, external_b)?;
        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(Error::ClockOverflow)?;
        let equilibrium = self.equilibrium_a(externals)?;
        self.advance_from_equilibrium(step, externals, elapsed, equilibrium)
    }

    /// Advance with a second, explicitly imposed held B-to-A return path.
    ///
    /// The return shifts the storage equilibrium for `dA/dt = return - Q`.
    /// Pressures are still reported using the original external gauges.
    /// Both paths are entirely fictional arithmetic, not models of pumps,
    /// equipment or a treatment. Rejected transitions leave the owner unchanged.
    pub fn advance_with_return(
        &mut self,
        step: StepMs,
        external_a: GaugePressurePa,
        external_b: GaugePressurePa,
        return_ml_per_s: f64,
    ) -> Result<ClosedCompliantReturnStep, ClosedCompliantPairError> {
        use ClosedCompliantPairError as Error;

        if !(0.0..=MAX_PAIR_RETURN_ML_PER_S).contains(&return_ml_per_s) {
            return Err(Error::ReturnFlow);
        }
        if return_ml_per_s == 0.0 {
            let state = self.advance(step, external_a, external_b)?;
            return Ok(ClosedCompliantReturnStep {
                returned_b_to_a_ml: 0.0,
                net_transferred_a_to_b_ml: state.transferred_a_to_b_ml,
                state,
            });
        }
        let externals = Self::checked_gauges(external_a, external_b)?;
        let elapsed = self
            .elapsed
            .checked_advance(step)
            .ok_or(Error::ClockOverflow)?;
        let effective_offset = (externals[0] - externals[1]) - return_ml_per_s / self.conductance;
        let equilibrium = self.equilibrium_for_offset(effective_offset)?;
        let mut candidate = *self;
        let mut state =
            candidate.advance_from_equilibrium(step, externals, elapsed, equilibrium)?;
        let returned_b_to_a_ml = return_ml_per_s * (step.as_millis() as f64 / 1000.0);
        let net = state.transferred_a_to_b_ml;
        let passive_transfer = net + returned_b_to_a_ml;
        // The helper reports only the net terminal flux at its effective
        // equilibrium. Add the imposed return to get the passive flux,
        // with original physical gauges unchanged.
        let terminal_displacement = (self.a_ml - equilibrium) * (-self.step_ratio(step)).exp();
        let passive_terminal = terminal_displacement.mul_add(self.rate_per_s, return_ml_per_s);
        if !returned_b_to_a_ml.is_finite()
            || !passive_transfer.is_finite()
            || !passive_terminal.is_finite()
        {
            return Err(Error::NumericRange);
        }
        state.transferred_a_to_b_ml = if passive_transfer == 0.0 {
            0.0
        } else {
            passive_transfer
        };
        state.terminal_flow_a_to_b_ml_per_s = if passive_terminal == 0.0 {
            0.0
        } else {
            passive_terminal
        };

        *self = candidate;
        Ok(ClosedCompliantReturnStep {
            state,
            returned_b_to_a_ml,
            net_transferred_a_to_b_ml: net,
        })
    }

    /// Advance the same held liquid owner and split its passive integral
    /// into gross forward and reverse volumes. Both are nonnegative.
    ///
    /// The passive flow is monotone on a held phase; when a nonnegative
    /// imposed return admits a crossing, it can only be from negative to
    /// positive. Neither the signed result nor pressure is changed by
    /// observing this split. No state is committed if accounting fails.
    pub fn advance_with_directional_passive(
        &mut self,
        step: StepMs,
        external_a: GaugePressurePa,
        external_b: GaugePressurePa,
        return_ml_per_s: f64,
    ) -> Result<DirectionalPassiveStep, ClosedCompliantPairError> {
        use ClosedCompliantPairError as Error;

        let mut candidate = *self;
        let liquid =
            candidate.advance_with_return(step, external_a, external_b, return_ml_per_s)?;
        let signed = liquid.state.transferred_a_to_b_ml;
        let externals = Self::checked_gauges(external_a, external_b)?;
        let offset = (externals[0] - externals[1]) - return_ml_per_s / self.conductance;
        let equilibrium = self.equilibrium_for_offset(offset)?;
        let h = -(self.a_ml - equilibrium) * self.rate_per_s;
        let (forward, reverse) = if return_ml_per_s > 0.0 && h > return_ml_per_s {
            let r = return_ml_per_s;
            let difference = h - r;
            let near = difference <= r * 1e-3;
            let log_ratio = if near {
                (difference / r).ln_1p()
            } else {
                let ratio = h / r;
                if ratio.is_finite() {
                    ratio.ln()
                } else {
                    h.ln() - r.ln()
                }
            };
            let x = self.step_ratio(step);
            if !log_ratio.is_finite() || log_ratio <= 0.0 {
                return Err(Error::NumericRange);
            }
            if log_ratio < x {
                let reverse = if near {
                    r * x_minus_log1p(difference / r) / self.rate_per_s
                } else {
                    (-r).mul_add(log_ratio, difference) / self.rate_per_s
                };
                let forward_by_balance = signed + reverse;
                // When a small forward tail is lost subtracting the
                // potentially much larger reverse path, use the same
                // integral evaluated from the analytic crossing. Check
                // consistency with the signed result in either form.
                let forward_tail = r * x_minus_relaxation(x - log_ratio) / self.rate_per_s;
                // The ordinary signed passive integral is itself a sum
                // of opposing terms: net displacement + imposed return.
                // Near reversal its tiny result and the gross paths do not
                // bound the rounding of that earlier arithmetic. Include
                // only the two actual validated operands, not an arbitrary
                // floor, storage magnitude, or relaxed state check.
                let scale = reverse
                    .max(signed.abs())
                    .max(forward_tail)
                    .max(liquid.net_transferred_a_to_b_ml.abs())
                    .max(liquid.returned_b_to_a_ml);
                let roundoff = scale * (32.0 * f64::EPSILON);
                if !reverse.is_finite()
                    || !forward_tail.is_finite()
                    || reverse <= 0.0
                    || forward_tail <= 0.0
                    || (forward_by_balance - forward_tail).abs() > roundoff
                {
                    return Err(Error::NumericRange);
                }
                // Keep the analytic positive tail even when balance
                // subtraction retains a nonzero but imprecise residual.
                (forward_tail, reverse)
            } else if signed <= 0.0 {
                (0.0, -signed)
            } else {
                return Err(Error::NumericRange);
            }
        } else if return_ml_per_s == 0.0 && signed < 0.0 {
            (0.0, -signed)
        } else if signed >= 0.0 {
            (signed, 0.0)
        } else {
            return Err(Error::NumericRange);
        };
        if !forward.is_finite() || !reverse.is_finite() || forward < 0.0 || reverse < 0.0 {
            return Err(Error::NumericRange);
        }
        *self = candidate;
        Ok(DirectionalPassiveStep {
            liquid,
            forward_a_to_b_ml: if forward == 0.0 { 0.0 } else { forward },
            reverse_b_to_a_ml: if reverse == 0.0 { 0.0 } else { reverse },
        })
    }

    fn advance_from_equilibrium(
        &mut self,
        step: StepMs,
        externals: [f64; 2],
        elapsed: ElapsedMs,
        equilibrium: f64,
    ) -> Result<ClosedCompliantPairStep, ClosedCompliantPairError> {
        use ClosedCompliantPairError as Error;
        let x = self.step_ratio(step);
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

        self.a_ml = positive_part(next_a);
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

// Positive x <= 1e-3. The alternating expansion avoids cancellation.
fn x_minus_log1p(x: f64) -> f64 {
    x * x * (0.5 + x * (-1.0 / 3.0 + x * (0.25 + x * (-0.2 + x / 6.0))))
}

fn x_minus_relaxation(x: f64) -> f64 {
    if x < 1e-3 {
        x * x * (0.5 + x * (-1.0 / 6.0 + x * (1.0 / 24.0 + x * (-1.0 / 120.0 + x / 720.0))))
    } else {
        x + (-x).exp_m1()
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

    #[test]
    fn periodic_start_matches_compound_half_lives_in_both_phase_orders() {
        let mut source = ClosedCompliantPair::new(1.0, 7.0, 1.0, 1.0, LN_2 / 2.0).unwrap();
        source.advance(duration(), gauge(0.0), gauge(0.0)).unwrap();
        let original = source;
        let first = (StepMs::from_millis(2000).unwrap(), gauge(0.0), gauge(4.0));
        let second = (duration(), gauge(4.0), gauge(0.0));
        // Equilibria 6 and 2, retentions 1/4 and 1/2. Their fixed-point
        // weights are (3/7,4/7) in this order, reversed maps use (1/7,6/7).
        for (one, two, expected_a) in [(first, second, 26.0 / 7.0), (second, first, 38.0 / 7.0)] {
            let mut periodic = source.periodic_pair(one, two).unwrap();
            assert_eq!(periodic.elapsed_ms(), 0);
            assert_eq!(periodic.total_ml().to_bits(), source.total_ml().to_bits());
            near(periodic.amounts_ml()[0], expected_a);
            periodic.advance(one.0, one.1, one.2).unwrap();
            let final_row = periodic.advance(two.0, two.1, two.2).unwrap();
            assert_eq!(final_row.elapsed_ms, 3000);
            near(final_row.a_ml, expected_a);
        }
        assert_eq!(source, original);
    }

    #[test]
    fn periodic_weights_retain_tiny_relaxation_and_long_phase_decay() {
        let slow = ClosedCompliantPair::new(1.0, 3.0, 1e12, 1e12, 1e-12).unwrap();
        let first = (StepMs::from_millis(1).unwrap(), gauge(0.0), gauge(4e-12));
        let second = (StepMs::from_millis(3).unwrap(), gauge(4e-12), gauge(0.0));
        let mut periodic = slow.periodic_pair(first, second).unwrap();
        // Tiny phase loss leaves the duration-weighted limit of 1 mL.
        near(periodic.amounts_ml()[0], 1.0);
        periodic.advance(first.0, first.1, first.2).unwrap();
        near(
            periodic.advance(second.0, second.1, second.2).unwrap().a_ml,
            1.0,
        );

        let fast = ClosedCompliantPair::new(1.0, 1.0, 1.0, 1.0, 0.5).unwrap();
        let first = (duration(), gauge(0.0), gauge(0.0));
        let second = (StepMs::from_millis(40_000).unwrap(), gauge(2.0), gauge(0.0));
        let mut tail = fast.periodic_pair(first, second).unwrap();
        let expected = -(-1.0_f64).exp_m1() * (-40.0_f64).exp();
        assert!((tail.amounts_ml()[0] / expected - 1.0).abs() <= 2e-14);
        tail.advance(first.0, first.1, first.2).unwrap();
        assert!(
            (tail.advance(second.0, second.1, second.2).unwrap().a_ml / expected - 1.0).abs()
                <= 2e-14
        );
    }

    #[test]
    fn periodic_initialization_rejects_an_unsupported_either_phase() {
        use ClosedCompliantPairError as Error;
        let model = ClosedCompliantPair::new(1.0, 1.0, 1.0, 1.0, 1.0).unwrap();
        let valid = (duration(), gauge(0.0), gauge(0.0));
        let bad = (duration(), gauge(3.0), gauge(0.0));
        assert_eq!(
            model.periodic_pair(valid, bad),
            Err(Error::EquilibriumOutsideStorage)
        );
        assert_eq!(
            model.periodic_pair(bad, valid),
            Err(Error::EquilibriumOutsideStorage)
        );
        assert_eq!(
            model.periodic_pair(valid, (duration(), gauge(f64::MAX), gauge(0.0))),
            Err(Error::GaugeRange)
        );
    }

    #[test]
    fn zero_imposed_return_is_bit_exact_ordinary_advance() {
        let start = ClosedCompliantPair::new(1.0, 7.0, 1.0, 1.0, LN_2 / 2.0).unwrap();
        let mut ordinary = start;
        let mut returned = start;
        for (a, b) in [(0.0, 0.0), (4.0, 0.0), (0.0, 4.0)] {
            let expected = ordinary.advance(duration(), gauge(a), gauge(b)).unwrap();
            let step = returned
                .advance_with_return(duration(), gauge(a), gauge(b), -0.0)
                .unwrap();
            assert_eq!(step.state, expected);
            assert_eq!(step.returned_b_to_a_ml.to_bits(), 0);
            assert_eq!(
                step.net_transferred_a_to_b_ml.to_bits(),
                expected.transferred_a_to_b_ml.to_bits()
            );
        }
        assert_eq!(returned, ordinary);
    }

    #[test]
    fn balanced_return_has_steady_volume_and_two_nonzero_path_throughputs() {
        let mut pair = ClosedCompliantPair::new(6.0, 2.0, 1.0, 1.0, 0.5).unwrap();
        let result = pair
            .advance_with_return(duration(), gauge(10.0), gauge(10.0), 2.0)
            .unwrap();
        assert_eq!(pair.amounts_ml(), [6.0, 2.0]);
        assert_eq!(result.state.elapsed_ms, 1000);
        assert_eq!(result.state.pressure_a, gauge(16.0));
        assert_eq!(result.state.pressure_b, gauge(12.0));
        assert_eq!(result.state.transferred_a_to_b_ml, 2.0);
        assert_eq!(result.state.terminal_flow_a_to_b_ml_per_s, 2.0);
        assert_eq!(result.returned_b_to_a_ml, 2.0);
        assert_eq!(result.net_transferred_a_to_b_ml.to_bits(), 0);
    }

    #[test]
    fn transient_has_opposed_path_and_net_signs_and_rolls_back_invalid_return() {
        type Error = ClosedCompliantPairError;
        let mut pair = ClosedCompliantPair::new(4.0, 4.0, 1.0, 1.0, LN_2 / 2.0).unwrap();
        let result = pair
            .advance_with_return(duration(), gauge(13.0), gauge(13.0), LN_2)
            .unwrap();
        near(result.state.a_ml, 4.5);
        near(result.state.b_ml, 3.5);
        near(result.state.pressure_a.pascals(), 17.5);
        near(result.state.pressure_b.pascals(), 16.5);
        near(result.state.terminal_flow_a_to_b_ml_per_s, LN_2 / 2.0);
        near(result.state.transferred_a_to_b_ml, LN_2 - 0.5);
        near(result.returned_b_to_a_ml, LN_2);
        near(result.net_transferred_a_to_b_ml, -0.5);
        near(
            result.state.transferred_a_to_b_ml - result.returned_b_to_a_ml,
            result.net_transferred_a_to_b_ml,
        );
        assert_eq!(pair.total_ml(), 8.0);

        let before = pair;
        for invalid in [f64::NAN, -1.0, MAX_PAIR_RETURN_ML_PER_S + 1.0] {
            assert_eq!(
                pair.advance_with_return(duration(), gauge(0.0), gauge(0.0), invalid),
                Err(Error::ReturnFlow)
            );
        }
        assert_eq!(
            pair.advance_with_return(duration(), gauge(0.0), gauge(0.0), 100.0),
            Err(Error::EquilibriumOutsideStorage)
        );
        assert_eq!(pair, before);
    }
    #[test]
    fn exact_inverse_coefficients_and_authoritative_total_restore_future_return() {
        let mut model = ClosedCompliantPair::new(21.3, 45.9, 3.7, 5.3, 0.2).unwrap();
        model
            .advance_with_return(duration(), gauge(0.0), gauge(0.0), 0.25)
            .unwrap();
        let data = model.checkpoint_values();
        let mut copy = ClosedCompliantPair::from_checkpoint_values(
            ElapsedMs::from_millis(model.elapsed_ms()),
            data,
        )
        .unwrap();
        assert_eq!(
            copy.checkpoint_values().map(f64::to_bits),
            data.map(f64::to_bits)
        );
        assert_eq!(
            copy.advance_with_return(duration(), gauge(1.0), gauge(2.0), 0.4),
            model.advance_with_return(duration(), gauge(1.0), gauge(2.0), 0.4)
        );
        for n in 0..5 {
            let mut bad = data;
            bad[n] = f64::NAN;
            assert!(ClosedCompliantPair::from_checkpoint_values(ElapsedMs::ZERO, bad).is_err());
        }
    }

    #[test]
    fn exact_passive_crossing_keeps_both_directions_and_signed_owner_bits() {
        let start = ClosedCompliantPair::new(99.0, 101.0, 1.0, 1.0, 0.5).unwrap();
        let mut ordinary = start;
        let mut split = start;
        let zero = gauge(0.0);
        let expected = ordinary
            .advance_with_return(duration(), zero, zero, 1.0)
            .unwrap();
        let report = split
            .advance_with_directional_passive(duration(), zero, zero, 1.0)
            .unwrap();
        assert_eq!(report.liquid, expected);
        assert_eq!(split, ordinary);
        near(report.reverse_b_to_a_ml, 1.0 - LN_2);
        near(report.forward_a_to_b_ml, 2.0 * (-1.0_f64).exp() - LN_2);
        near(
            report.forward_a_to_b_ml - report.reverse_b_to_a_ml,
            expected.state.transferred_a_to_b_ml,
        );
    }

    #[test]
    fn noncrossing_and_zero_return_match_the_original_signed_integral() {
        let zero = gauge(0.0);
        for (a, b, ms, imposed, reverse) in [
            (99.0, 101.0, 100, 1.0, true),
            (103.0, 97.0, 100, 1.0, false),
            (99.0, 101.0, 100, 0.0, true),
        ] {
            let mut pair = ClosedCompliantPair::new(a, b, 1.0, 1.0, 0.5).unwrap();
            let report = pair
                .advance_with_directional_passive(
                    StepMs::from_millis(ms).unwrap(),
                    zero,
                    zero,
                    imposed,
                )
                .unwrap();
            let signed = report.liquid.state.transferred_a_to_b_ml;
            if reverse {
                assert!(signed < 0.0);
                assert_eq!(report.reverse_b_to_a_ml, -signed);
                assert_eq!(report.forward_a_to_b_ml.to_bits(), 0);
            } else {
                assert!(signed > 0.0);
                assert_eq!(report.forward_a_to_b_ml, signed);
                assert_eq!(report.reverse_b_to_a_ml.to_bits(), 0);
            }
        }
    }

    #[test]
    fn near_equality_and_large_ratio_keep_nonzero_gross_tails() {
        let zero = gauge(0.0);
        let delta = 2.0_f64.powi(-20);
        let mut near_pair =
            ClosedCompliantPair::new(100.0 - delta, 100.0 + delta, 1.0, 1.0, 0.5).unwrap();
        let report = near_pair
            .advance_with_directional_passive(duration(), zero, zero, 1.0)
            .unwrap();
        let leading = delta * delta / 2.0;
        assert!((report.reverse_b_to_a_ml / leading - 1.0).abs() < 1e-6);
        assert!(report.forward_a_to_b_ml > 0.0);

        let mut extreme = ClosedCompliantPair::new(99.0, 101.0, 1.0, 1.0, 0.5).unwrap();
        let day = StepMs::from_millis(1_000_000).unwrap();
        let report = extreme
            .advance_with_directional_passive(day, zero, zero, 1e-310)
            .unwrap();
        assert_eq!(report.reverse_b_to_a_ml, 1.0);
        assert!(report.forward_a_to_b_ml > 0.0);
        let before = extreme;
        assert_eq!(
            extreme.advance_with_directional_passive(duration(), zero, zero, f64::NAN),
            Err(ClosedCompliantPairError::ReturnFlow)
        );
        assert_eq!(extreme, before);
    }

    #[test]
    fn short_crossing_keeps_authored_inert_subdivision_valid() {
        use crate::{
            authored_inert_subdivision::advance_inert_subdivided,
            authored_reciprocal_program::AuthoredReciprocalProgram,
            reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
        };
        let source = concat!(
            "p01-reciprocal-program-v1\n",
            "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
            "1001\t0\t0\t0\t1\n799\t1\t0\t0\t0\n",
        );
        let program = AuthoredReciprocalProgram::parse(source.as_bytes()).unwrap();
        let mut trial = new_reciprocal_inert_fixture_trial().unwrap();
        let first = advance_inert_subdivided(&mut trial, program.steps()[0], 32).unwrap();
        let second = advance_inert_subdivided(&mut trial, program.steps()[1], 32).unwrap();
        assert_eq!(
            (first.start_ms, first.end_ms, second.start_ms, second.end_ms),
            (0, 1001, 1001, 1800)
        );
        assert!(first.passive_a_to_b_ml > 0.0 && first.passive_b_to_a_ml > 0.0);
    }

    #[test]
    fn one_millisecond_crossing_retains_small_analytic_directional_tails() {
        let step = StepMs::from_millis(1).unwrap();
        let zero = gauge(0.0);
        // One crossing is immediately after the start, the other only
        // ~1e-8 s before the end. Neither may lose its smaller gross path
        // by cancellation against the much larger signed or return term.
        for crossing in [1e-8_f64, 0.001 - 1e-8] {
            let delta = crossing.exp_m1();
            let start =
                ClosedCompliantPair::new(100.0 - delta, 100.0 + delta, 1.0, 1.0, 0.5).unwrap();
            let mut directed = start;
            let mut signed = start;
            let report = directed
                .advance_with_directional_passive(step, zero, zero, 1.0)
                .unwrap();
            let baseline = signed.advance_with_return(step, zero, zero, 1.0).unwrap();
            assert_eq!(report.liquid, baseline);
            assert_eq!(directed, signed);
            assert!(report.forward_a_to_b_ml > 0.0 && report.reverse_b_to_a_ml > 0.0);
            let tiny = if crossing < 0.0005 {
                report.reverse_b_to_a_ml
            } else {
                report.forward_a_to_b_ml
            };
            let leading = (1e-8_f64).powi(2) / 2.0;
            assert!((tiny / leading - 1.0).abs() < 5e-5, "{crossing}: {tiny}");
            assert!(
                (report.forward_a_to_b_ml
                    - report.reverse_b_to_a_ml
                    - baseline.state.transferred_a_to_b_ml)
                    .abs()
                    < 1e-17
            );
        }
    }
}
