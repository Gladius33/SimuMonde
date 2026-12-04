//! Analytic two-phase periodic initialization for a fictional RC store.
//!
//! The storage time constant is `tau = C R`. For phase i with held
//! inflow `Q_i` and dimensionless duration `x_i = t_i / tau`, one
//! update mixes the previous volume with `Q_i tau` using retention
//! `exp(-x_i)`. Solving the fixed point of the two updates gives a
//! weighted mean inflow times `tau`. A separate inlet resistance, if
//! used by an RCR wrapper, does not alter this storage equation.
//!
//! This is an isolated synthetic arithmetic exercise, not a way to
//! choose human, equipment, or treatment parameters.

use crate::{
    arterial_reservoir::{ComplianceMlPerMmhg, FlowMlPerS, ResistanceMmhgSPerMl, VolumeMl},
    units::StepMs,
};

/// One positive duration and held nonnegative inflow at the storage boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldFlowPhase {
    pub duration: StepMs,
    pub inflow: FlowMlPerS,
}

/// An unrepresentable or singular periodic map.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PeriodicError {
    /// The product of compliance and resistance is not finite and positive.
    TimeConstant,
    /// The finite map has no representable relaxation over the period.
    DegenerateCycle,
    /// A necessary intermediate or the resulting state is out of range.
    NumericRange,
}

fn phase_ratio(phase: HeldFlowPhase, tau: f64) -> Result<f64, PeriodicError> {
    let seconds = phase.duration.as_millis() as f64 / 1000.0;
    let ratio = seconds / tau;
    if !ratio.is_finite() || !(phase.inflow.get() * seconds).is_finite() {
        return Err(PeriodicError::NumericRange);
    }
    if ratio <= 0.0 {
        return Err(PeriodicError::DegenerateCycle);
    }
    Ok(ratio)
}

/// Solve for the volume immediately before the first held phase.
///
/// The second phase is last in the cycle, so it discounts the first
/// phase's contribution. `exp_m1` preserves the relaxation at very short
/// steps even when direct subtraction from 1 would yield zero.
/// This returns a finite valid volume or an error; it does not execute
/// the phases or approximate the state by repeated iteration.
pub fn periodic_initial_volume(
    compliance: ComplianceMlPerMmhg,
    resistance: ResistanceMmhgSPerMl,
    phases: [HeldFlowPhase; 2],
) -> Result<VolumeMl, PeriodicError> {
    let tau = compliance.get() * resistance.get();
    if !tau.is_finite() || tau <= 0.0 {
        return Err(PeriodicError::TimeConstant);
    }
    let [first, second] = phases;
    let x_1 = phase_ratio(first, tau)?;
    let x_2 = phase_ratio(second, tau)?;
    let total = x_1 + x_2;
    if !total.is_finite() {
        return Err(PeriodicError::NumericRange);
    }

    let release_1 = -(-x_1).exp_m1();
    let release_2 = -(-x_2).exp_m1();
    let release_total = -(-total).exp_m1();
    if release_total <= 0.0 {
        return Err(PeriodicError::DegenerateCycle);
    }
    let q_1 = first.inflow.get();
    let q_2 = second.inflow.get();
    let effective_inflow = if q_1 == q_2 {
        // Constant forcing has the exact mathematical equilibrium.
        q_1
    } else {
        let share_1 = (release_1 / release_total) * (-x_2).exp();
        let share_2 = release_2 / release_total;
        let (lower, higher, share_higher) = if q_1 > q_2 {
            (q_2, q_1, share_1)
        } else {
            (q_1, q_2, share_2)
        };
        // Do not silently drop a distinct positive contribution if this
        // weighting cannot represent it, or form an overflowing unweighted
        // equilibrium that the normalized result does not require.
        if !(0.0 < share_higher && share_higher <= 1.0) {
            return Err(PeriodicError::NumericRange);
        }
        let mean = (higher - lower).mul_add(share_higher, lower);
        if !mean.is_finite() || (mean == 0.0 && higher > 0.0) {
            return Err(PeriodicError::NumericRange);
        }
        mean
    };
    let volume = effective_inflow * tau;
    if !volume.is_finite()
        || (volume == 0.0 && effective_inflow > 0.0)
        || !(volume / compliance.get()).is_finite()
        || !(volume / tau).is_finite()
    {
        return Err(PeriodicError::NumericRange);
    }
    VolumeMl::new(volume).map_err(|_| PeriodicError::NumericRange)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arterial_reservoir::{ArterialReservoir, PressureMmhg};
    use core::f64::consts::LN_2;

    fn phase(ms: u64, inflow: f64) -> HeldFlowPhase {
        HeldFlowPhase {
            duration: StepMs::from_millis(ms).unwrap(),
            inflow: FlowMlPerS::new(inflow).unwrap(),
        }
    }

    fn assert_periodic(c: f64, r: f64, phases: [HeldFlowPhase; 2], expected: f64) {
        let c = ComplianceMlPerMmhg::new(c).unwrap();
        let r = ResistanceMmhgSPerMl::new(r).unwrap();
        let initial = periodic_initial_volume(c, r, phases).unwrap();
        let tolerance = 2e-14 * expected.abs().max(1.0);
        assert!((initial.get() - expected).abs() <= tolerance);
        let mut reservoir =
            ArterialReservoir::new(PressureMmhg::new(0.0).unwrap(), c, r, initial).unwrap();
        for tide in phases {
            reservoir.advance(tide.duration, tide.inflow).unwrap();
        }
        assert!((reservoir.state().excess_volume.get() - initial.get()).abs() <= tolerance);
    }

    #[test]
    fn held_half_lives_and_compound_cycle_match_independent_weights() {
        let tau = 1.0 / LN_2;
        // Two half-lives: the preceding phase weighs 1/3, the last 2/3.
        assert_periodic(1.0, tau, [phase(1000, 3.0), phase(1000, 0.0)], tau);
        // First phase decays to 1/4, the second to 1/2: weights 3/7 and 4/7.
        assert_periodic(1.0, tau, [phase(2000, 7.0), phase(1000, 14.0)], 11.0 * tau);
        // Phase order changes the volume at the period boundary.
        assert_periodic(1.0, tau, [phase(1000, 0.0), phase(1000, 3.0)], 2.0 * tau);
    }

    #[test]
    fn uniform_and_tiny_relaxations_retain_a_steady_initial_volume() {
        assert_periodic(1.0, 2.0, [phase(500, 4.0), phase(2000, 4.0)], 8.0);
        assert_periodic(1e12, 1.0, [phase(1, 2e-6), phase(3, 2e-6)], 2e6);
        // As both phases approach zero relaxation, weights tend to 1/4 and
        // 3/4. The difference from those limits is < 1e-14 here.
        assert_periodic(1e12, 1.0, [phase(1, 2e-6), phase(3, 6e-6)], 5e6);
        assert_periodic(1.0, 2.0, [phase(1, 0.0), phase(3, 0.0)], 0.0);
    }

    #[test]
    fn rejects_singular_tau_and_out_of_range_intermediate_or_volume() {
        let run = |c, r, phases| {
            periodic_initial_volume(
                ComplianceMlPerMmhg::new(c).unwrap(),
                ResistanceMmhgSPerMl::new(r).unwrap(),
                phases,
            )
        };
        let ordinary = [phase(1000, 1.0); 2];
        assert_eq!(
            run(1e-300, 1e-300, ordinary),
            Err(PeriodicError::TimeConstant)
        );
        assert_eq!(
            run(f64::MAX, 2.0, ordinary),
            Err(PeriodicError::TimeConstant)
        );
        assert_eq!(
            run(f64::MIN_POSITIVE, 0.01, ordinary),
            Err(PeriodicError::NumericRange)
        );
        let high = [phase(500, f64::MAX); 2];
        assert_eq!(run(1.0, 2.0, high), Err(PeriodicError::NumericRange));
        let tiny = [phase(1, f64::MIN_POSITIVE); 2];
        assert_eq!(run(1e-20, 1e-20, tiny), Err(PeriodicError::NumericRange));
        let lost = [phase(1000, 1.0), phase(1000, 0.0)];
        assert_eq!(run(0.001, 1.0, lost), Err(PeriodicError::NumericRange));
    }
}
