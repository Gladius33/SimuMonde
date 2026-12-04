//! Transactional authored phases for the isolated mechanical/inert trial.
//!
//! The supplied held commands are forwarded without adjustments. The
//! model samples its own committed boundary according to its declared
//! phase policy. No partial frame or state is published on failure,
//! and no part of this interface represents a real substance or person.

use core::ops::Range;

use crate::{
    authored_reciprocal_program::{AuthoredReciprocalPhase, AuthoredReciprocalProgram},
    reciprocal_inert_trial::{
        ReciprocalInertTrial, ReciprocalInertTrialError, ReciprocalInertTrialStep,
    },
};

/// Original command and its committed observation on an exact common frontier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuthoredReciprocalInertFrame {
    pub start_ms: u64,
    pub end_ms: u64,
    pub phase: AuthoredReciprocalPhase,
    pub observation: ReciprocalInertTrialStep,
}

/// Invalid authored phase range or the zero-based authored index of a failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthoredReciprocalInertError {
    Range,
    Frontier {
        index: usize,
    },
    Phase {
        index: usize,
        source: ReciprocalInertTrialError,
    },
}

/// Apply the entire validated program atomically at the current model frontier.
pub fn run_authored_reciprocal_inert(
    trial: &mut ReciprocalInertTrial,
    program: &AuthoredReciprocalProgram,
) -> Result<Vec<AuthoredReciprocalInertFrame>, AuthoredReciprocalInertError> {
    run_authored_reciprocal_inert_chunk(trial, program, 0..program.steps().len())
}

/// Apply a nonempty authored range at the supplied committed frontier.
///
/// Indices refer to the full input, not absolute timestamps. A continuation
/// caller must supply the state that actually results from the intended prefix;
/// this method does not authenticate or reconstruct that prior state.
pub fn run_authored_reciprocal_inert_chunk(
    trial: &mut ReciprocalInertTrial,
    program: &AuthoredReciprocalProgram,
    range: Range<usize>,
) -> Result<Vec<AuthoredReciprocalInertFrame>, AuthoredReciprocalInertError> {
    use AuthoredReciprocalInertError as Error;

    let start_index = range.start;
    let phases = program.steps().get(range).ok_or(Error::Range)?;
    if phases.is_empty() {
        return Err(Error::Range);
    }
    let mut staged = *trial;
    let mut frames = Vec::with_capacity(phases.len());
    for (offset, &phase) in phases.iter().enumerate() {
        let index = start_index + offset;
        let start_ms = staged.elapsed_ms();
        let end_ms = start_ms
            .checked_add(phase.duration.as_millis())
            .ok_or(Error::Frontier { index })?;
        let observation = staged
            .advance(phase.duration, phase.held, phase.return_ml_per_s)
            .map_err(|source| Error::Phase { index, source })?;
        if [
            staged.elapsed_ms(),
            observation.mechanics.air.elapsed_ms,
            observation.mechanics.liquid.liquid.state.elapsed_ms,
            observation.tracer.state.elapsed_ms,
        ] != [end_ms; 4]
        {
            return Err(Error::Frontier { index });
        }
        frames.push(AuthoredReciprocalInertFrame {
            start_ms,
            end_ms,
            phase,
            observation,
        });
    }
    *trial = staged;
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_mechanics::ChestWallMechanics,
        chest_wall_reciprocal_pair::ChestWallReciprocalPair,
        closed_compliant_pair::ClosedCompliantPair,
        steady_inert_circulation::SteadyInertCirculation,
    };

    const HEADER: &str = "p01-reciprocal-program-v1\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n";

    fn authored(rows: &str) -> AuthoredReciprocalProgram {
        AuthoredReciprocalProgram::parse(format!("{HEADER}{rows}").as_bytes()).unwrap()
    }

    fn initial() -> ReciprocalInertTrial {
        let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let liquid = ClosedCompliantPair::new(120.0, 80.0, 1.0, 1.0, 0.5).unwrap();
        let pair = ChestWallReciprocalPair::new(air, liquid, 120.0).unwrap();
        ReciprocalInertTrial::new(pair, SteadyInertCirculation::new(100.0, 0.0).unwrap()).unwrap()
    }

    #[test]
    fn exact_irregular_frontiers_preserve_authored_commands_and_split_equivalence() {
        let program = authored("100\t1\t0\t0\t20\n450\t0.5\t0.1\t1\t20\n150\t-0.25\t0\t0\t4");
        let mut whole = initial();
        let mut manual = whole;
        let expected = run_authored_reciprocal_inert(&mut whole, &program).unwrap();
        for ((frame, phase), frontier) in
            expected
                .iter()
                .zip(program.steps())
                .zip([(0, 100), (100, 550), (550, 700)])
        {
            assert_eq!((frame.start_ms, frame.end_ms), frontier);
            assert_eq!(frame.phase, *phase);
            assert_eq!(
                frame.observation,
                manual
                    .advance(phase.duration, phase.held, phase.return_ml_per_s)
                    .unwrap()
            );
            assert!(
                (frame.observation.tracer.state.a_amount + frame.observation.tracer.state.b_amount
                    - 100.0)
                    .abs()
                    <= 1e-13
            );
        }
        assert!(expected[0].observation.tracer.moved_a_to_b_amount > 0.0);
        assert!(expected[1].observation.tracer.moved_b_to_a_amount > 0.0);
        assert_eq!(whole, manual);
        for split in [1, 2] {
            let mut chunks = initial();
            let mut frames =
                run_authored_reciprocal_inert_chunk(&mut chunks, &program, 0..split).unwrap();
            frames.extend(
                run_authored_reciprocal_inert_chunk(&mut chunks, &program, split..3).unwrap(),
            );
            assert_eq!(frames, expected);
            assert_eq!(chunks, whole);
        }
    }

    #[test]
    fn late_invalid_donor_budget_rolls_back_earlier_staged_rows() {
        let invalid = authored("1000\t0\t0\t0\t20\n10000\t1\t0\t0\t20");
        let mut trial = initial();
        let before = trial;
        assert!(matches!(
            run_authored_reciprocal_inert(&mut trial, &invalid),
            Err(AuthoredReciprocalInertError::Phase {
                index: 1,
                source: ReciprocalInertTrialError::Tracer(_)
            })
        ));
        assert_eq!(trial, before);
        let prefix = run_authored_reciprocal_inert_chunk(&mut trial, &invalid, 0..1).unwrap();
        assert_eq!(prefix[0].end_ms, 1000);
        let before = trial;
        assert!(matches!(
            run_authored_reciprocal_inert_chunk(&mut trial, &invalid, 1..2),
            Err(AuthoredReciprocalInertError::Phase {
                index: 1,
                source: ReciprocalInertTrialError::Tracer(_)
            })
        ));
        assert_eq!(trial, before);
        for range in [0..0, Range { start: 2, end: 1 }, 0..3] {
            assert_eq!(
                run_authored_reciprocal_inert_chunk(&mut trial, &invalid, range),
                Err(AuthoredReciprocalInertError::Range)
            );
        }
        assert_eq!(trial, before);
    }
}
