//! Change fictional mechanical coefficients once at an authored boundary.

use std::ops::Range;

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
    run_authored_inert_retune_chunk(model, program, update, 0..program.steps().len())
}

/// Apply a nonempty authored range from its supplied committed model state.
/// The event runs immediately before the phase at `after_phases`. A prefix
/// ending exactly there has not applied the event; its suffix will do so.
/// A caller must supply the actual state produced by the intended prefix.
pub(crate) fn run_authored_inert_retune_chunk(
    model: &mut ReciprocalInertTrial,
    program: &AuthoredReciprocalProgram,
    update: AuthoredAirRetune,
    range: Range<usize>,
) -> Result<Vec<AuthoredReciprocalInertFrame>, AuthoredInertRetuneError> {
    use AuthoredInertRetuneError as Error;
    let count = program.steps().len();
    let cut = update.after_phases;
    if cut == 0 || cut >= count {
        return Err(Error::Boundary);
    }
    if range.is_empty() || range.end > count {
        return Err(Error::Run(AuthoredReciprocalInertError::Range));
    }
    if !range.contains(&cut) {
        return run_authored_reciprocal_inert_chunk(model, program, range).map_err(Error::Run);
    }

    let mut trial = *model;
    let mut rows = if range.start < cut {
        run_authored_reciprocal_inert_chunk(&mut trial, program, range.start..cut)
            .map_err(Error::Run)?
    } else {
        Vec::new()
    };
    let saved_time = trial.elapsed_ms();
    trial
        .reconfigure_air(update.resistance, update.compliance, update.wall_compliance)
        .map_err(Error::Retune)?;
    if trial.elapsed_ms() != saved_time {
        return Err(Error::Boundary);
    }
    rows.extend(
        run_authored_reciprocal_inert_chunk(&mut trial, program, cut..range.end)
            .map_err(Error::Run)?,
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

    #[test]
    fn chunks_match_whole_before_at_and_after_event() {
        let p = program();
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        let count = p.steps().len();
        for (split, cut) in [(1, 2), (1, 1), (2, 1)] {
            let update = AuthoredAirRetune {
                after_phases: cut,
                ..UPDATE
            };
            let mut whole = initial;
            let expected = run_authored_inert_retune(&mut whole, &p, update).unwrap();
            let mut staged = initial;
            let mut rows =
                run_authored_inert_retune_chunk(&mut staged, &p, update, 0..split).unwrap();
            assert_eq!(rows, expected[..split]);
            if split <= cut {
                let mut control = initial;
                run_authored_reciprocal_inert_chunk(&mut control, &p, 0..split).unwrap();
                assert_eq!(staged.encode_checkpoint(), control.encode_checkpoint());
            }
            rows.extend(
                run_authored_inert_retune_chunk(&mut staged, &p, update, split..count).unwrap(),
            );
            assert_eq!(rows, expected);
            assert_eq!(staged.encode_checkpoint(), whole.encode_checkpoint());
        }
    }

    #[test]
    fn invalid_ranges_or_zero_event_boundary_do_not_change_model() {
        let p = program();
        let mut trial = new_reciprocal_inert_fixture_trial().unwrap();
        let before = trial.encode_checkpoint();
        for range in [1..1, 0..4] {
            assert_eq!(
                run_authored_inert_retune_chunk(&mut trial, &p, UPDATE, range),
                Err(AuthoredInertRetuneError::Run(
                    AuthoredReciprocalInertError::Range
                )),
            );
        }
        assert_eq!(
            run_authored_inert_retune_chunk(
                &mut trial,
                &p,
                AuthoredAirRetune {
                    after_phases: 0,
                    ..UPDATE
                },
                1..2,
            ),
            Err(AuthoredInertRetuneError::Boundary),
        );
        assert_eq!(trial.encode_checkpoint(), before);
    }
}
