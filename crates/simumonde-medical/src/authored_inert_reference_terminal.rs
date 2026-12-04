//! Terminal reference comparison of a fictional mechanical/inert benchmark.
use crate::{
    authored_reciprocal_inert::AuthoredReciprocalInertFrame,
    authored_reciprocal_inert_observation::{
        InertTrialChannel, InertTrialSampleError, project_inert_frame,
    },
    synthetic_observation::Availability,
    synthetic_sampling::MAX_SOURCE_ROWS,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertTerminalReference {
    pub end_ms: u64,
    pub air_l: f64,
    pub liquid_a_ml: f64,
    pub inert_a: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertTerminalTolerance {
    pub air_l: f64,
    pub liquid_a_ml: f64,
    pub inert_a: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertTerminalComparison {
    pub observed: InertTerminalReference,
    pub reference: InertTerminalReference,
    /// Total air excursion (L), liquid A (mL), and inert A (arbitrary units).
    pub absolute_errors: [f64; 3],
    pub within: [bool; 3],
}

impl InertTerminalComparison {
    pub fn matches(self) -> bool {
        self.within.into_iter().all(|value| value)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InertTerminalReferenceError {
    RowCount,
    InvalidReference,
    InvalidTolerance,
    Frame(InertTrialSampleError),
    TerminalTime { actual: u64, expected: u64 },
    NumericRange,
}

/// Compare simultaneous modeled states at one exact terminal clock.
/// A valid but out-of-tolerance comparison still returns all three errors.
pub fn check_inert_terminal_reference(
    frames: &[AuthoredReciprocalInertFrame],
    reference: InertTerminalReference,
    tolerance: InertTerminalTolerance,
) -> Result<InertTerminalComparison, InertTerminalReferenceError> {
    use InertTerminalReferenceError as Error;
    if frames.is_empty() || frames.len() > MAX_SOURCE_ROWS {
        return Err(Error::RowCount);
    }
    if reference.end_ms == 0
        || !reference.air_l.is_finite()
        || ![reference.liquid_a_ml, reference.inert_a]
            .into_iter()
            .all(|v| v.is_finite() && v >= 0.0)
    {
        return Err(Error::InvalidReference);
    }
    let limits = [tolerance.air_l, tolerance.liquid_a_ml, tolerance.inert_a];
    if !limits.into_iter().all(|v| v.is_finite() && v > 0.0) {
        return Err(Error::InvalidTolerance);
    }
    let mut previous_end = None;
    let mut air_l = 0.0;
    for (index, frame) in frames.iter().enumerate() {
        let reading =
            project_inert_frame(frame, previous_end, index, InertTrialChannel::AirExcursion)
                .map_err(Error::Frame)?;
        let Availability::Available(value) = reading.availability else {
            return Err(Error::NumericRange);
        };
        air_l = value;
        previous_end = Some(reading.source_ms);
    }
    let last = frames.last().ok_or(Error::RowCount)?;
    if last.end_ms != reference.end_ms {
        return Err(Error::TerminalTime {
            actual: last.end_ms,
            expected: reference.end_ms,
        });
    }
    let observed = InertTerminalReference {
        end_ms: last.end_ms,
        air_l,
        liquid_a_ml: last.observation.mechanics.liquid.liquid.state.a_ml,
        inert_a: last.observation.tracer.state.a_amount,
    };
    let absolute_errors = [
        (observed.air_l - reference.air_l).abs(),
        (observed.liquid_a_ml - reference.liquid_a_ml).abs(),
        (observed.inert_a - reference.inert_a).abs(),
    ];
    if !absolute_errors.into_iter().all(f64::is_finite)
        || observed.liquid_a_ml < 0.0
        || observed.inert_a < 0.0
    {
        return Err(Error::NumericRange);
    }
    let within = core::array::from_fn(|index| absolute_errors[index] <= limits[index]);
    Ok(InertTerminalComparison {
        observed,
        reference,
        absolute_errors,
        within,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_reciprocal_inert::run_authored_reciprocal_inert,
        authored_reciprocal_program::AuthoredReciprocalProgram,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    };
    const TOL: InertTerminalTolerance = InertTerminalTolerance {
        air_l: 1e-10,
        liquid_a_ml: 1e-10,
        inert_a: 0.25,
    };

    fn result() -> Vec<AuthoredReciprocalInertFrame> {
        let source = concat!(
            "p01-reciprocal-program-v1\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\t",
            "external_b_pa\treturn_ml_per_s\n1000\t0\t0\t0\t1\n1000\t1\t0\t0\t0\n"
        );
        let program = AuthoredReciprocalProgram::parse(source.as_bytes()).unwrap();
        run_authored_reciprocal_inert(&mut new_reciprocal_inert_fixture_trial().unwrap(), &program)
            .unwrap()
    }

    #[test]
    fn mismatch_is_a_valid_quantitative_result_not_a_different_clock() {
        let rows = result();
        let reference = InertTerminalReference {
            end_ms: 2000,
            air_l: 0.666245252960781,
            liquid_a_ml: 100.07761634513909,
            inert_a: 98.77319600917892,
        };
        assert!(
            check_inert_terminal_reference(&rows, reference, TOL)
                .unwrap()
                .matches()
        );
        let bad_stock = InertTerminalReference {
            inert_a: reference.inert_a - 1.0,
            ..reference
        };
        let compared = check_inert_terminal_reference(&rows, bad_stock, TOL).unwrap();
        assert_eq!(compared.within, [true, true, false]);
        assert!((compared.absolute_errors[2] - 1.0).abs() < 1e-10);
        let wrong_time = InertTerminalReference {
            end_ms: 1999,
            ..reference
        };
        assert_eq!(
            check_inert_terminal_reference(&rows, wrong_time, TOL),
            Err(InertTerminalReferenceError::TerminalTime {
                actual: 2000,
                expected: 1999
            }),
        );
    }

    #[test]
    fn validates_all_shared_clocks_even_if_only_terminal_values_are_reported() {
        let mut rows = result();
        rows[0].observation.tracer.state.elapsed_ms -= 1;
        let reference = InertTerminalReference {
            end_ms: 2000,
            air_l: -1.0,
            liquid_a_ml: 100.0,
            inert_a: 99.0,
        };
        assert_eq!(
            check_inert_terminal_reference(&rows, reference, TOL),
            Err(InertTerminalReferenceError::Frame(
                InertTrialSampleError::Frontier { index: 0 }
            )),
        );
        let negative = InertTerminalReference {
            inert_a: -1.0,
            ..reference
        };
        assert_eq!(
            check_inert_terminal_reference(&rows, negative, TOL),
            Err(InertTerminalReferenceError::InvalidReference)
        );
        let bad_tolerance = InertTerminalTolerance {
            air_l: f64::INFINITY,
            ..TOL
        };
        assert_eq!(
            check_inert_terminal_reference(&rows, reference, bad_tolerance),
            Err(InertTerminalReferenceError::InvalidTolerance)
        );
    }
}
