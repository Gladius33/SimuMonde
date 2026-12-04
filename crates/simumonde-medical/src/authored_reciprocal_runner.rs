//! Atomic execution of a bounded program for the fictional reciprocal model.
use crate::{
    authored_reciprocal_program::{AuthoredReciprocalPhase, AuthoredReciprocalProgram},
    chest_wall_closed_system::ChestWallClosedError,
    chest_wall_reciprocal_pair::{ChestWallReciprocalPair, ChestWallReciprocalStep},
};

#[derive(Clone, Debug, PartialEq)]
pub struct AuthoredReciprocalFrame {
    pub start_ms: u64,
    pub end_ms: u64,
    pub phase: AuthoredReciprocalPhase,
    pub observation: ChestWallReciprocalStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthoredReciprocalRunError {
    /// Clock cannot accommodate this phase or a branch reports the wrong boundary.
    Frontier { index: usize },
    /// Zero-based index of a rejected model transition.
    Phase {
        index: usize,
        source: ChestWallClosedError,
    },
}

/// Traverse every phase on a private copy and publish only after success.
/// Frames use the model's actual absolute clock, including nonzero starts.
pub fn run_authored_reciprocal(
    model: &mut ChestWallReciprocalPair,
    program: &AuthoredReciprocalProgram,
) -> Result<Vec<AuthoredReciprocalFrame>, AuthoredReciprocalRunError> {
    run_authored_reciprocal_chunk(model, program, 0..program.steps().len())
}

pub(crate) fn run_authored_reciprocal_chunk(
    model: &mut ChestWallReciprocalPair,
    program: &AuthoredReciprocalProgram,
    range: std::ops::Range<usize>,
) -> Result<Vec<AuthoredReciprocalFrame>, AuthoredReciprocalRunError> {
    use AuthoredReciprocalRunError as Error;
    let mut staged = *model;
    let Some(phases) = program.steps().get(range.clone()) else {
        return Err(Error::Frontier { index: range.start });
    };
    let mut frames = Vec::with_capacity(phases.len());
    for (index, phase) in range.zip(phases.iter().cloned()) {
        let start_ms = staged.elapsed_ms();
        let end_ms = start_ms
            .checked_add(phase.duration.as_millis())
            .ok_or(Error::Frontier { index })?;
        let observation = staged
            .advance(phase.duration, phase.held, phase.return_ml_per_s)
            .map_err(|source| Error::Phase { index, source })?;
        if [
            staged.elapsed_ms(),
            observation.air.elapsed_ms,
            observation.liquid.state.elapsed_ms,
        ] != [end_ms; 3]
        {
            return Err(Error::Frontier { index });
        }
        frames.push(AuthoredReciprocalFrame {
            start_ms,
            end_ms,
            phase,
            observation,
        });
    }
    *model = staged;
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_mechanics::ChestWallMechanics,
        closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    };

    fn model() -> ChestWallReciprocalPair {
        ChestWallReciprocalPair::new(
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap(),
            ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap(),
            100.0,
        )
        .unwrap()
    }
    fn program(rows: &str) -> AuthoredReciprocalProgram {
        AuthoredReciprocalProgram::parse(
            format!(
                concat!(
                    "p01-reciprocal-program-v1\n",
                    "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
                    "{}"
                ),
                rows
            )
            .as_bytes(),
        )
        .unwrap()
    }

    #[test]
    fn exact_order_and_absolute_frontiers_match_manual_steps() {
        let mut a = model();
        let p = program("1000\t1\t0\t0\t2\n250\t1\t0\t0\t4\n");
        run_authored_reciprocal(&mut a, &p).unwrap();
        let mut b = a;
        let result = run_authored_reciprocal(&mut a, &p).unwrap();
        assert_eq!(
            (result[0].start_ms, result[0].end_ms, result[1].end_ms),
            (1250, 2250, 2500)
        );
        for row in &result {
            assert_eq!(
                row.observation,
                b.advance(
                    row.phase.duration,
                    row.phase.held,
                    row.phase.return_ml_per_s
                )
                .unwrap()
            );
        }
        assert_eq!(a, b);
    }

    #[test]
    fn late_unsupported_liquid_equilibrium_rolls_back_the_whole_program() {
        let mut a = model();
        let b = a;
        let p = program("1000\t1\t0\t0\t0\n250\t1\t0\t1000\t0\n");
        assert_eq!(
            run_authored_reciprocal(&mut a, &p),
            Err(AuthoredReciprocalRunError::Phase {
                index: 1,
                source: ChestWallClosedError::Liquid(
                    ClosedCompliantPairError::EquilibriumOutsideStorage
                )
            })
        );
        assert_eq!(a, b);
    }
}
