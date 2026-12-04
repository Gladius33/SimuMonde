//! Exact integer subdivisions of one held fictional joint inert phase.
//!
//! Boundary i is floor(i * duration / count), so multiplying the count by
//! an integer preserves the coarser boundaries even for odd durations.
//! Each microstep samples the latest candidate state; these updates are a
//! held-step approximation, not an interpolation or a clinical model.

use crate::{
    authored_reciprocal_program::AuthoredReciprocalPhase,
    reciprocal_inert_trial::{
        ReciprocalInertTrial, ReciprocalInertTrialError, ReciprocalInertTrialStep,
    },
    units::StepMs,
};

/// At most this many exact microsteps may be run per authored phase.
pub const MAX_INERT_SUBSTEPS: usize = 64;

/// Accepted fine frontier and nonnegative integrals over the entire phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertSubdividedPhase {
    pub start_ms: u64,
    pub end_ms: u64,
    pub substeps: usize,
    /// Last microstep only; nested fields are not whole-phase integrals.
    pub final_step: ReciprocalInertTrialStep,
    pub passive_a_to_b_ml: f64,
    pub passive_b_to_a_ml: f64,
    pub returned_b_to_a_ml: f64,
    pub inert_a_to_b: f64,
    pub inert_b_to_a: f64,
}

/// Rejected input, inconsistent frontier, or indexed failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InertSubdivisionError {
    SubstepCount,
    ClockOverflow,
    Frontier {
        index: usize,
    },
    NumericRange {
        index: usize,
    },
    Step {
        index: usize,
        source: ReciprocalInertTrialError,
    },
}

fn boundary(duration: u64, index: usize, count: usize) -> u64 {
    // All validated indices are <= the positive count (at most 64), so
    // both the widened numerator and resulting narrowing are in range.
    ((u128::from(duration) * index as u128) / count as u128) as u64
}

/// Stage one authored phase over an exact nested-capable partition.
///
/// The original held values apply unchanged to every microstep. The
/// owner is updated only if all steps, clocks, and integrals validate.
pub fn advance_inert_subdivided(
    model: &mut ReciprocalInertTrial,
    phase: AuthoredReciprocalPhase,
    substeps: usize,
) -> Result<InertSubdividedPhase, InertSubdivisionError> {
    use InertSubdivisionError as Error;

    let duration = phase.duration.as_millis();
    if !(1..=MAX_INERT_SUBSTEPS).contains(&substeps) || substeps as u64 > duration {
        return Err(Error::SubstepCount);
    }
    let start_ms = model.elapsed_ms();
    let end_ms = start_ms.checked_add(duration).ok_or(Error::ClockOverflow)?;
    let mut staged = *model;
    let mut previous = 0;
    let mut terminal = None;
    let mut integrals = [0.0; 5];
    for index in 0..substeps {
        let elapsed = boundary(duration, index + 1, substeps);
        let chunk = elapsed
            .checked_sub(previous)
            .and_then(StepMs::from_millis)
            .ok_or(Error::Frontier { index })?;
        let expected = start_ms.checked_add(elapsed).ok_or(Error::ClockOverflow)?;
        let step = staged
            .advance(chunk, phase.held, phase.return_ml_per_s)
            .map_err(|source| Error::Step { index, source })?;
        if [
            staged.elapsed_ms(),
            step.mechanics.air.elapsed_ms,
            step.mechanics.liquid.liquid.state.elapsed_ms,
            step.tracer.state.elapsed_ms,
        ] != [expected; 4]
        {
            return Err(Error::Frontier { index });
        }
        let row = totals_for_step(step);
        for (total, value) in integrals.iter_mut().zip(row) {
            if !value.is_finite() || value < 0.0 {
                return Err(Error::NumericRange { index });
            }
            *total += value;
            if !total.is_finite() {
                return Err(Error::NumericRange { index });
            }
        }
        previous = elapsed;
        terminal = Some(step);
    }
    let final_step = terminal.ok_or(Error::SubstepCount)?;
    let [
        passive_a_to_b_ml,
        passive_b_to_a_ml,
        returned_b_to_a_ml,
        inert_a_to_b,
        inert_b_to_a,
    ] = integrals;
    *model = staged;
    Ok(InertSubdividedPhase {
        start_ms,
        end_ms,
        substeps,
        final_step,
        passive_a_to_b_ml,
        passive_b_to_a_ml,
        returned_b_to_a_ml,
        inert_a_to_b,
        inert_b_to_a,
    })
}

fn totals_for_step(step: ReciprocalInertTrialStep) -> [f64; 5] {
    [
        step.mechanics.liquid.forward_a_to_b_ml,
        step.mechanics.liquid.reverse_b_to_a_ml,
        step.mechanics.liquid.liquid.returned_b_to_a_ml,
        step.tracer.moved_a_to_b_amount,
        step.tracer.moved_b_to_a_amount,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_closed_system::HeldChestWallPhase, chest_wall_mechanics::ChestWallMechanics,
        chest_wall_reciprocal_pair::ChestWallReciprocalPair,
        closed_compliant_pair::ClosedCompliantPair, respiratory_mechanics::HeldAirwayPressure,
        shared_gauge_pressure::GaugePressurePa, steady_inert_circulation::SteadyInertCirculation,
    };

    fn build(a: f64, b: f64, conductance: f64) -> ReciprocalInertTrial {
        let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let liquid = ClosedCompliantPair::new(a, b, 1.0, 1.0, conductance).unwrap();
        let pair = ChestWallReciprocalPair::new(air, liquid, a).unwrap();
        ReciprocalInertTrial::new(pair, SteadyInertCirculation::new(100.0, 0.0).unwrap()).unwrap()
    }

    fn phase(ms: u64, airway: f64, return_ml_per_s: f64) -> AuthoredReciprocalPhase {
        AuthoredReciprocalPhase {
            duration: StepMs::from_millis(ms).unwrap(),
            held: HeldChestWallPhase {
                airway: HeldAirwayPressure::from_cmh2o(airway).unwrap(),
                muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
                external_b: GaugePressurePa::from_pa(0.0).unwrap(),
            },
            return_ml_per_s,
        }
    }

    #[test]
    fn odd_nested_time_boundaries_match_native_manual_fine_steps_and_totals() {
        let mut actual = build(120.0, 80.0, 0.5);
        let init = phase(19, 0.0, 0.0);
        actual
            .advance(init.duration, init.held, init.return_ml_per_s)
            .unwrap();
        let mut manual = actual;
        let mut coarse = actual;
        let phase = phase(1001, 0.5, 20.0);
        let report = advance_inert_subdivided(&mut actual, phase, 6).unwrap();
        let coarse = advance_inert_subdivided(&mut coarse, phase, 3).unwrap();
        assert_eq!((coarse.start_ms, coarse.end_ms), (19, 1020));
        assert_eq!(
            (report.start_ms, report.end_ms, report.substeps),
            (19, 1020, 6)
        );
        for (index, time) in [0, 333, 667, 1001].into_iter().enumerate() {
            assert_eq!(boundary(1001, index, 3), time);
            assert_eq!(boundary(1001, index * 2, 6), time);
        }
        assert_eq!(boundary(u64::MAX, 64, 64), u64::MAX);
        let mut totals = [0.0; 5];
        let mut end = 19;
        for dt in [166, 167, 167, 167, 167, 167] {
            let frame = manual
                .advance(StepMs::from_millis(dt).unwrap(), phase.held, 20.0)
                .unwrap();
            end += dt;
            assert_eq!(frame.tracer.state.elapsed_ms, end);
            for (sum, value) in totals.iter_mut().zip(totals_for_step(frame)) {
                *sum += value;
            }
            if end == report.end_ms {
                assert_eq!(report.final_step, frame);
            }
        }
        assert_eq!(actual, manual);
        assert_eq!(
            totals,
            [
                report.passive_a_to_b_ml,
                report.passive_b_to_a_ml,
                report.returned_b_to_a_ml,
                report.inert_a_to_b,
                report.inert_b_to_a
            ]
        );
        assert!((report.returned_b_to_a_ml - 20.02).abs() <= 1e-13);
        assert!(
            report.returned_b_to_a_ml
                > report.final_step.mechanics.liquid.liquid.returned_b_to_a_ml
        );
    }

    #[test]
    fn late_invalid_donor_and_invalid_counts_never_publish() {
        use InertSubdivisionError as Error;
        let mut model = build(150.0, 50.0, 0.2);
        let before = model;
        let phase = phase(2000, 0.0, 40.0);
        let mut first = model;
        first
            .advance(
                StepMs::from_millis(1000).unwrap(),
                phase.held,
                phase.return_ml_per_s,
            )
            .unwrap();
        assert!(matches!(
            advance_inert_subdivided(&mut model, phase, 2),
            Err(Error::Step {
                index: 1,
                source: ReciprocalInertTrialError::Tracer(_)
            })
        ));
        assert_eq!(model, before);
        for count in [0, MAX_INERT_SUBSTEPS + 1] {
            assert_eq!(
                advance_inert_subdivided(&mut model, phase, count),
                Err(Error::SubstepCount)
            );
        }
        let too_short = AuthoredReciprocalPhase {
            duration: StepMs::from_millis(1).unwrap(),
            ..phase
        };
        assert_eq!(
            advance_inert_subdivided(&mut model, too_short, 2),
            Err(Error::SubstepCount)
        );
        assert_eq!(model, before);
    }
}
