//! Bounded coarse/fine agreement checks on an authored fictional trajectory.
use crate::{
    authored_reciprocal_program::AuthoredReciprocalProgram,
    chest_wall_phase_refinement::{
        MAX_COARSE_CHEST_WALL_SUBSTEPS, RefinementDeltas, RefinementTolerance,
    },
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    reciprocal_phase_refinement::{
        ReciprocalRefinementError, RefinedReciprocalPhase, compare_reciprocal_phase,
    },
};

#[derive(Debug)]
pub enum AuthoredReciprocalRefinementError {
    InvalidMaximum,
    Exhausted {
        index: usize,
        max_coarse: usize,
        deltas: RefinementDeltas,
    },
    Phase {
        index: usize,
        source: ReciprocalRefinementError,
    },
}

/// The tolerance tests only agreement between nested runs, not a bound on
/// error against any exact dynamics. Publish only a wholly successful run.
pub fn run_refined_reciprocal_program(
    model: &mut ChestWallReciprocalPair,
    program: &AuthoredReciprocalProgram,
    max_coarse: usize,
    tolerance: RefinementTolerance,
) -> Result<Vec<RefinedReciprocalPhase>, AuthoredReciprocalRefinementError> {
    use AuthoredReciprocalRefinementError as Error;
    if !(1..=MAX_COARSE_CHEST_WALL_SUBSTEPS).contains(&max_coarse) || !max_coarse.is_power_of_two()
    {
        return Err(Error::InvalidMaximum);
    }
    let mut staged = *model;
    let mut phases = Vec::with_capacity(program.steps().len());
    for (index, &phase) in program.steps().iter().enumerate() {
        let mut coarse = 1;
        loop {
            let mut candidate = staged;
            match compare_reciprocal_phase(&mut candidate, phase, coarse, tolerance) {
                Ok(result) => {
                    staged = candidate;
                    phases.push(result);
                    break;
                }
                Err(ReciprocalRefinementError::Disagreement(deltas)) => {
                    if coarse == max_coarse {
                        return Err(Error::Exhausted {
                            index,
                            max_coarse,
                            deltas,
                        });
                    }
                    coarse *= 2;
                }
                Err(source) => return Err(Error::Phase { index, source }),
            }
        }
    }
    *model = staged;
    Ok(phases)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_mechanics::ChestWallMechanics, closed_compliant_pair::ClosedCompliantPair,
    };
    fn fixture() -> (ChestWallReciprocalPair, AuthoredReciprocalProgram) {
        let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap();
        let model = ChestWallReciprocalPair::new(air, liquid, 100.0).unwrap();
        let program = AuthoredReciprocalProgram::parse(
            concat!(
                "p01-reciprocal-program-v1\n",
                "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
                "1024\t0\t0\t0\t0\n512\t1\t0\t0\t0\n"
            )
            .as_bytes(),
        )
        .unwrap();
        (model, program)
    }
    #[test]
    fn late_exhaustion_and_invalid_cap_do_not_expose_the_accepted_prefix() {
        let (mut model, p) = fixture();
        let before = model.encode_checkpoint();
        let t = RefinementTolerance {
            air_l: 1e-12,
            liquid_a_ml: 1e-12,
            pleural_cmh2o: 1e-12,
        };
        assert!(matches!(
            run_refined_reciprocal_program(&mut model, &p, 1, t),
            Err(AuthoredReciprocalRefinementError::Exhausted {
                index: 1,
                max_coarse: 1,
                ..
            })
        ));
        assert_eq!(model.encode_checkpoint(), before);
        for n in [0, 3, 128] {
            assert!(matches!(
                run_refined_reciprocal_program(&mut model, &p, n, t),
                Err(AuthoredReciprocalRefinementError::InvalidMaximum)
            ));
        }
        assert_eq!(model.encode_checkpoint(), before);
    }
    #[test]
    fn adaptive_policy_selects_the_first_exact_grid_that_fits() {
        let (mut model, p) = fixture();
        let mut manual = model;
        let t = RefinementTolerance {
            air_l: 0.02,
            liquid_a_ml: 0.8,
            pleural_cmh2o: 0.02,
        };
        let result = run_refined_reciprocal_program(&mut model, &p, 16, t).unwrap();
        assert_eq!(
            (result[0].start_ms, result[0].end_ms, result[1].end_ms),
            (0, 1024, 1536)
        );
        assert_eq!(result[0].fine_substeps, 2);
        assert!(result[1].fine_substeps > 2);
        let a = compare_reciprocal_phase(&mut manual, p.steps()[0], 1, t).unwrap();
        assert_eq!(a, result[0]);
        for n in [1, 2, 4, 8, 16] {
            if n == result[1].coarse_substeps {
                break;
            }
            assert!(matches!(
                compare_reciprocal_phase(&mut manual, p.steps()[1], n, t),
                Err(ReciprocalRefinementError::Disagreement(_))
            ));
        }
        let b = compare_reciprocal_phase(&mut manual, p.steps()[1], result[1].coarse_substeps, t)
            .unwrap();
        assert_eq!(b, result[1]);
        assert_eq!(manual.encode_checkpoint(), model.encode_checkpoint());
    }
}
