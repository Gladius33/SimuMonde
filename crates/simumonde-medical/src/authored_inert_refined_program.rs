//! Transactional bounded adaptive execution of a fictional inert program.
//!
//! Each authored phase uses the existing paired-grid comparison on a
//! private candidate. Grid agreement is a numerical observation, not an
//! error guarantee or clinical validation. No phase is published until
//! every phase in the requested program or chunk succeeds.

use core::ops::Range;

use crate::{
    authored_inert_refinement::{
        InertRefinementError, InertRefinementResult, InertRefinementTolerance, refine_inert_phase,
    },
    authored_inert_subdivision::{InertSubdividedPhase, MAX_INERT_SUBSTEPS},
    authored_reciprocal_program::AuthoredReciprocalProgram,
    reciprocal_inert_trial::ReciprocalInertTrial,
};

/// Validated bounds and tolerances shared by all authored phases.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertProgramRefinementPlan {
    max_substeps: usize,
    tolerance: InertRefinementTolerance,
}

impl InertProgramRefinementPlan {
    /// Require 2–64 maximum microsteps and all finite positive tolerances.
    pub fn new(
        max_substeps: usize,
        tolerance: InertRefinementTolerance,
    ) -> Result<Self, InertRefinedProgramError> {
        use InertRefinedProgramError as Error;

        if !(2..=MAX_INERT_SUBSTEPS).contains(&max_substeps) {
            return Err(Error::InvalidMaximum);
        }
        if ![tolerance.air_l, tolerance.liquid_a_ml, tolerance.tracer_a]
            .into_iter()
            .all(|value| value.is_finite() && value > 0.0)
        {
            return Err(Error::InvalidTolerance);
        }
        Ok(Self {
            max_substeps,
            tolerance,
        })
    }

    /// Maximum candidate subdivision count per authored phase.
    #[must_use]
    pub const fn max_substeps(self) -> usize {
        self.max_substeps
    }

    /// Absolute coordinate tolerances used for both-grid comparison.
    #[must_use]
    pub const fn tolerance(self) -> InertRefinementTolerance {
        self.tolerance
    }
}

/// Invalid plan/range or an indexed authored phase failure.
#[derive(Debug)]
pub enum InertRefinedProgramError {
    InvalidMaximum,
    InvalidTolerance,
    Range,
    Frontier {
        index: usize,
    },
    Phase {
        index: usize,
        source: InertRefinementError,
    },
}

/// Commit every authored phase together, after verifying the selected grids.
pub fn run_refined_inert_program(
    model: &mut ReciprocalInertTrial,
    program: &AuthoredReciprocalProgram,
    plan: InertProgramRefinementPlan,
) -> Result<Vec<InertRefinementResult>, InertRefinedProgramError> {
    run_refined_inert_program_chunk(model, program, plan, 0..program.steps().len())
}

/// Apply one nonempty range of authored phases atomically.
///
/// The range is zero-based in the input program. The caller of a suffix
/// supplies its correct initial model; this does not replay/authenticate it.
pub fn run_refined_inert_program_chunk(
    model: &mut ReciprocalInertTrial,
    program: &AuthoredReciprocalProgram,
    plan: InertProgramRefinementPlan,
    range: Range<usize>,
) -> Result<Vec<InertRefinementResult>, InertRefinedProgramError> {
    use InertRefinedProgramError as Error;

    let start_index = range.start;
    let phases = program.steps().get(range).ok_or(Error::Range)?;
    if phases.is_empty() {
        return Err(Error::Range);
    }
    let mut staged = *model;
    let mut results = Vec::with_capacity(phases.len());
    for (offset, &phase) in phases.iter().enumerate() {
        let index = start_index + offset;
        let start_ms = staged.elapsed_ms();
        let duration_ms = phase.duration.as_millis();
        let end_ms = start_ms
            .checked_add(duration_ms)
            .ok_or(Error::Frontier { index })?;
        let row = refine_inert_phase(&mut staged, phase, plan.max_substeps, plan.tolerance)
            .map_err(|source| Error::Phase { index, source })?;
        if staged.elapsed_ms() != end_ms
            || !grid_frontier(&row.coarse, start_ms, end_ms)
            || !grid_frontier(&row.fine, start_ms, end_ms)
            || row.coarse.substeps.checked_mul(2) != Some(row.fine.substeps)
            || row.fine.substeps > plan.max_substeps
            || row.fine.substeps as u64 > duration_ms
        {
            return Err(Error::Frontier { index });
        }
        results.push(row);
    }
    *model = staged;
    Ok(results)
}

fn grid_frontier(grid: &InertSubdividedPhase, start: u64, end: u64) -> bool {
    let step = grid.final_step;
    grid.start_ms == start
        && [
            grid.end_ms,
            step.mechanics.air.elapsed_ms,
            step.mechanics.liquid.liquid.state.elapsed_ms,
            step.tracer.state.elapsed_ms,
        ] == [end; 4]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial;
    use InertRefinedProgramError as Error;

    const HEADER: &str = "p01-reciprocal-program-v1\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n";
    const WIDE: InertRefinementTolerance = InertRefinementTolerance {
        air_l: 1.0,
        liquid_a_ml: 100.0,
        tracer_a: 100.0,
    };

    fn source(phases: &str) -> AuthoredReciprocalProgram {
        AuthoredReciprocalProgram::parse(format!("{HEADER}{phases}").as_bytes()).unwrap()
    }

    #[test]
    fn exact_selected_grid_records_match_whole_and_split_with_odd_durations() {
        let mut whole = new_reciprocal_inert_fixture_trial().unwrap();
        let mut split = whole;
        let plan = InertProgramRefinementPlan::new(8, WIDE).unwrap();
        assert_eq!(plan.max_substeps(), 8);
        assert_eq!(plan.tolerance(), WIDE);
        let program = source("1001\t0\t0\t0\t1\n799\t1\t0\t0\t0\n333\t0.4\t0\t0\t0.3");
        let all = run_refined_inert_program(&mut whole, &program, plan).unwrap();
        let mut pieces = run_refined_inert_program_chunk(&mut split, &program, plan, 0..1).unwrap();
        pieces.extend(run_refined_inert_program_chunk(&mut split, &program, plan, 1..3).unwrap());
        assert_eq!(all.len(), 3);
        assert_eq!(all.len(), pieces.len());
        for ((full, resumed), (start, end)) in
            all.into_iter()
                .zip(pieces)
                .zip([(0, 1001), (1001, 1800), (1800, 2133)])
        {
            assert_eq!(full.coarse, resumed.coarse);
            assert_eq!(full.fine, resumed.fine);
            assert_eq!(full.deltas, resumed.deltas);
            assert_eq!((full.fine.start_ms, full.fine.end_ms), (start, end));
            assert_eq!(full.fine.final_step.tracer.state.elapsed_ms, end);
        }
        assert_eq!(whole.encode_checkpoint(), split.encode_checkpoint());
    }

    #[test]
    fn late_unresolved_or_invalid_phase_rolls_back_the_whole_chunk() {
        let mut model = new_reciprocal_inert_fixture_trial().unwrap();
        let before = model;
        let plan = InertProgramRefinementPlan::new(8, WIDE).unwrap();
        let too_short = source("1001\t0\t0\t0\t1\n1\t1\t0\t0\t0");
        assert!(matches!(
            run_refined_inert_program(&mut model, &too_short, plan),
            Err(Error::Phase {
                index: 1,
                source: InertRefinementError::Unresolved { .. }
            })
        ));
        assert_eq!(model, before);
        let late_model_failure = source("1001\t0\t0\t0\t1\n70\t1\t0\t-1000\t0");
        assert!(matches!(
            run_refined_inert_program(&mut model, &late_model_failure, plan),
            Err(Error::Phase {
                index: 1,
                source: InertRefinementError::Grid { .. }
            })
        ));
        assert_eq!(model, before);
        for range in [0..0, Range { start: 2, end: 1 }, 0..3] {
            assert!(matches!(
                run_refined_inert_program_chunk(&mut model, &too_short, plan, range),
                Err(Error::Range)
            ));
        }
        assert_eq!(model, before);
    }

    #[test]
    fn plan_requires_positive_finite_tolerances_and_bounded_maximum() {
        for invalid in [0, 1, MAX_INERT_SUBSTEPS + 1, usize::MAX] {
            assert!(matches!(
                InertProgramRefinementPlan::new(invalid, WIDE),
                Err(Error::InvalidMaximum)
            ));
        }
        for invalid in [f64::NAN, f64::INFINITY, 0.0, -0.5] {
            let tolerance = InertRefinementTolerance {
                tracer_a: invalid,
                ..WIDE
            };
            assert!(matches!(
                InertProgramRefinementPlan::new(2, tolerance),
                Err(Error::InvalidTolerance)
            ));
        }
        assert!(InertProgramRefinementPlan::new(MAX_INERT_SUBSTEPS, WIDE).is_ok());
    }
}
