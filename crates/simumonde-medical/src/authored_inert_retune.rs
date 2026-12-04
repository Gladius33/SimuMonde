//! Change fictional mechanical coefficients once at an authored boundary.

use crate::{
    authored_reciprocal_inert::{
        AuthoredReciprocalInertError, AuthoredReciprocalInertFrame,
        run_authored_reciprocal_inert_chunk,
    },
    authored_reciprocal_program::AuthoredReciprocalProgram,
    reciprocal_inert_trial::{ReciprocalInertTrial, ReciprocalInertTrialError},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuthoredAirRetune {
    pub after_phases: usize,
    pub resistance: [f64; 2],
    pub compliance: [f64; 2],
    pub wall_compliance: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthoredInertRetuneError {
    Boundary,
    Run(AuthoredReciprocalInertError),
    Retune(ReciprocalInertTrialError),
}

/// Run the authored prefix, apply a structural change without advancing
/// the simulation clock, then run the suffix. All three are transactional.
pub fn run_authored_inert_retune(
    model: &mut ReciprocalInertTrial,
    program: &AuthoredReciprocalProgram,
    update: AuthoredAirRetune,
) -> Result<Vec<AuthoredReciprocalInertFrame>, AuthoredInertRetuneError> {
    use AuthoredInertRetuneError as Error;
    let count = program.steps().len();
    let cut = update.after_phases;
    if cut == 0 || cut >= count {
        return Err(Error::Boundary);
    }
    let mut trial = *model;
    let mut rows =
        run_authored_reciprocal_inert_chunk(&mut trial, program, 0..cut).map_err(Error::Run)?;
    let saved_time = trial.elapsed_ms();
    trial
        .reconfigure_air(update.resistance, update.compliance, update.wall_compliance)
        .map_err(Error::Retune)?;
    if trial.elapsed_ms() != saved_time {
        return Err(Error::Boundary);
    }
    rows.extend(
        run_authored_reciprocal_inert_chunk(&mut trial, program, cut..count).map_err(Error::Run)?,
    );
    *model = trial;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_reciprocal_inert::run_authored_reciprocal_inert,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    };
    fn program() -> AuthoredReciprocalProgram {
        AuthoredReciprocalProgram::parse(
            concat!(
                "p01-reciprocal-program-v1\n",
                "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
                "1000\t0\t0\t0\t1\n1000\t1\t0\t0\t0\n800\t0.4\t0\t0\t0.3\n",
            )
            .as_bytes(),
        )
        .unwrap()
    }
    const UPDATE: AuthoredAirRetune = AuthoredAirRetune {
        after_phases: 1,
        resistance: [2.0, 1.0],
        compliance: [1.0; 2],
        wall_compliance: 2.0,
    };
    #[test]
    fn exact_prefix_and_later_liquid_change_are_causally_separate() {
        let p = program();
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        let (mut control, mut alternate) = (initial, initial);
        let ordinary = run_authored_reciprocal_inert(&mut control, &p).unwrap();
        let altered = run_authored_inert_retune(&mut alternate, &p, UPDATE).unwrap();
        assert_eq!(ordinary[0], altered[0]);
        assert_eq!(altered[1].start_ms, 1000);
        assert_ne!(
            ordinary[1].observation.mechanics.air,
            altered[1].observation.mechanics.air
        );
        assert_eq!(
            ordinary[1].observation.mechanics.liquid,
            altered[1].observation.mechanics.liquid
        );
        assert_eq!(
            ordinary[1].observation.tracer,
            altered[1].observation.tracer
        );
        assert_ne!(
            ordinary[2].observation.mechanics.liquid,
            altered[2].observation.mechanics.liquid
        );
        assert_ne!(
            ordinary[2].observation.tracer,
            altered[2].observation.tracer
        );
    }
    #[test]
    fn invalid_change_after_real_prefix_leaves_original_state_untouched() {
        let p = program();
        let mut initial = new_reciprocal_inert_fixture_trial().unwrap();
        let old = initial.encode_checkpoint();
        assert!(matches!(
            run_authored_inert_retune(
                &mut initial,
                &p,
                AuthoredAirRetune {
                    wall_compliance: 0.0,
                    ..UPDATE
                }
            ),
            Err(AuthoredInertRetuneError::Retune(_))
        ));
        assert_eq!(initial.encode_checkpoint(), old);
        assert_eq!(
            run_authored_inert_retune(
                &mut initial,
                &p,
                AuthoredAirRetune {
                    after_phases: 3,
                    ..UPDATE
                }
            ),
            Err(AuthoredInertRetuneError::Boundary)
        );
    }
}
