//! Run a bounded in-memory sequence of fictional held boundary inputs.
//!
//! The runner starts from the same fixed synthetic baseline as the calculated
//! demonstration. It never interprets input as patient state, medication, or
//! device settings. Transfer is computed by the existing passive model law.
//! This parser-independent interface returns a complete ordered trace or an
//! indexed error; neither a partial trace nor mutable state escapes a failure.

use core::fmt;

use crate::{
    arterial_reservoir::FlowMlPerS,
    calculated_scenario::{
        BASELINE_AIR_L, BASELINE_FLUID_L, CalculatedScenarioError, start_calculated_fixture,
    },
    coupled_passive::{
        CalculatedCoupledError, CalculatedPassiveInput, CalculatedPassiveStep, CoupledPassive,
    },
    exchange_contract::ExchangeDirection,
    respiratory_mechanics::HeldAirwayPressure,
    subject::{BUILTIN_ADULT, SyntheticSubjectId},
    units::StepMs,
};

pub const AUTHORED_RUN_SCHEMA: u32 = 1;
pub const MAX_AUTHORED_STEPS: usize = 128;
pub const MAX_AUTHORED_DURATION_MS: u64 = 600_000;
pub const MAX_AUTHORED_STEP_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundaryStep {
    pub duration: StepMs,
    pub airway: HeldAirwayPressure,
    pub hydraulic_inflow: FlowMlPerS,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuthoredObservation {
    /// Zero-based index in the caller's input.
    pub index: usize,
    pub drive: BoundaryStep,
    pub result: CalculatedPassiveStep,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AuthoredRun {
    pub schema: u32,
    pub subject: SyntheticSubjectId,
    pub observations: Vec<AuthoredObservation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthoredRunError {
    Empty,
    TooManySteps,
    StepDuration {
        index: usize,
    },
    DurationBudget {
        index: usize,
    },
    InvalidSplit {
        completed: usize,
    },
    PrefixMismatch {
        completed: usize,
    },
    Fixture(CalculatedScenarioError),
    Step {
        index: usize,
        source: CalculatedCoupledError,
    },
}

pub fn run_authored(steps: &[BoundaryStep]) -> Result<AuthoredRun, AuthoredRunError> {
    validate(steps)?;
    let (mut model, law) = start_calculated_fixture().map_err(AuthoredRunError::Fixture)?;
    let mut observations = Vec::with_capacity(steps.len());
    execute(&mut model, law, steps, 0, |row| observations.push(row))?;
    Ok(trace(observations))
}

/// Execute a nonempty proper prefix and return its owned model state. Validate
/// the complete program and preflight the future suffix on a scratch copy so
/// a failed later step cannot publish a checkpointable partial run.
pub fn run_authored_prefix(
    steps: &[BoundaryStep],
    completed: usize,
) -> Result<(AuthoredRun, CoupledPassive), AuthoredRunError> {
    validate_split(steps, completed)?;
    let (mut state, law) = start_calculated_fixture().map_err(AuthoredRunError::Fixture)?;
    let mut observations = Vec::with_capacity(completed);
    execute(&mut state, law, &steps[..completed], 0, |row| {
        observations.push(row)
    })?;
    let mut preflight = state;
    execute(&mut preflight, law, &steps[completed..], completed, |_| {})?;
    Ok((trace(observations), state))
}

/// Verify the provided state against this program's exact encoded prefix,
/// then execute the suffix using that provided state. A standalone runner
/// matches state, not the identity or provenance of the caller's source file.
pub fn resume_authored(
    steps: &[BoundaryStep],
    completed: usize,
    mut state: CoupledPassive,
) -> Result<AuthoredRun, AuthoredRunError> {
    validate_split(steps, completed)?;
    let (mut expected, law) = start_calculated_fixture().map_err(AuthoredRunError::Fixture)?;
    execute(&mut expected, law, &steps[..completed], 0, |_| {})?;
    if state.encode_checkpoint() != expected.encode_checkpoint() {
        return Err(AuthoredRunError::PrefixMismatch { completed });
    }
    let mut observations = Vec::with_capacity(steps.len() - completed);
    execute(&mut state, law, &steps[completed..], completed, |row| {
        observations.push(row)
    })?;
    Ok(trace(observations))
}

fn trace(observations: Vec<AuthoredObservation>) -> AuthoredRun {
    AuthoredRun {
        schema: AUTHORED_RUN_SCHEMA,
        subject: BUILTIN_ADULT.id(),
        observations,
    }
}

fn validate_split(steps: &[BoundaryStep], completed: usize) -> Result<(), AuthoredRunError> {
    validate(steps)?;
    if completed == 0 || completed >= steps.len() {
        return Err(AuthoredRunError::InvalidSplit { completed });
    }
    Ok(())
}

fn validate(steps: &[BoundaryStep]) -> Result<(), AuthoredRunError> {
    if steps.is_empty() {
        return Err(AuthoredRunError::Empty);
    }
    if steps.len() > MAX_AUTHORED_STEPS {
        return Err(AuthoredRunError::TooManySteps);
    }
    let mut total = 0_u64;
    for (index, step) in steps.iter().enumerate() {
        let duration = step.duration.as_millis();
        if duration > MAX_AUTHORED_STEP_MS {
            return Err(AuthoredRunError::StepDuration { index });
        }
        total = total
            .checked_add(duration)
            .filter(|&elapsed| elapsed <= MAX_AUTHORED_DURATION_MS)
            .ok_or(AuthoredRunError::DurationBudget { index })?;
    }

    Ok(())
}

fn execute(
    model: &mut CoupledPassive,
    law: crate::passive_transfer::PassiveTransferLaw,
    steps: &[BoundaryStep],
    offset: usize,
    mut observe: impl FnMut(AuthoredObservation),
) -> Result<(), AuthoredRunError> {
    for (boundary_index, &drive) in steps.iter().enumerate() {
        let index = offset + boundary_index;
        let result = model
            .advance_with_transfer_law(
                CalculatedPassiveInput {
                    duration: drive.duration,
                    airway: drive.airway,
                    hydraulic_inflow: drive.hydraulic_inflow,
                    baseline_air_volume_l: BASELINE_AIR_L,
                    baseline_fluid_volume_l: BASELINE_FLUID_L,
                },
                law,
            )
            .map_err(|source| AuthoredRunError::Step { index, source })?;
        observe(AuthoredObservation {
            index,
            drive,
            result,
        });
    }
    Ok(())
}

impl fmt::Display for AuthoredRun {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(out, "schema={}", self.schema)?;
        writeln!(out, "fixture=authored-boundary")?;
        writeln!(out, "intended_use=fictional-simulation")?;
        writeln!(out, "subject={}", self.subject)?;
        writeln!(
            out,
            concat!(
                "index\tstep_ms\telapsed_ms\theld_airway_cmh2o\theld_inflow_ml_per_s\t",
                "air_excursion_l\tair_pressure_cmh2o\tfinal_air_flow_l_per_s\t",
                "fluid_excess_ml\tfluid_outflow_ml_per_s\t",
                "transfer_direction\ttransfer_nmol\tair_nmol\tfluid_nmol\ttotal_nmol"
            )
        )?;
        for row in &self.observations {
            let frame = row.result.committed;
            let proposal = row.result.proposal;
            let direction = match (proposal.amount.get(), proposal.direction) {
                (0, _) => "none",
                (_, ExchangeDirection::AirToFluid) => "air-to-fluid",
                (_, ExchangeDirection::FluidToAir) => "fluid-to-air",
            };
            writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                row.index,
                row.drive.duration.as_millis(),
                frame.elapsed.as_millis(),
                row.drive.airway.get(),
                row.drive.hydraulic_inflow.get(),
                frame.respiratory.volume_excursion_l,
                frame.respiratory.alveolar_pressure_cmh2o,
                frame.respiratory.final_flow_l_per_s,
                frame.hydraulic.end.excess_volume.get(),
                frame.hydraulic.end.outflow.get(),
                direction,
                proposal.amount.get(),
                frame.exchange.air().get(),
                frame.exchange.fluid().get(),
                frame.exchange.total_nanomoles()
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{calculated_scenario::calculated_scenario, passive_transfer::TransferLawError};
    use core::f64::consts::LN_2;

    fn drive(ms: u64, pressure: f64, inflow: f64) -> BoundaryStep {
        BoundaryStep {
            duration: StepMs::from_millis(ms).unwrap(),
            airway: HeldAirwayPressure::from_cmh2o(pressure).unwrap(),
            hydraulic_inflow: FlowMlPerS::new(inflow).unwrap(),
        }
    }

    #[test]
    fn actual_authored_drives_match_shared_fixture_and_preserve_order() {
        let inputs = [0.0, -0.5, 0.5].map(|p| drive(1000, p, 8.0 * LN_2));
        let result = run_authored(&inputs).unwrap();
        let fixed = calculated_scenario().unwrap();
        assert_eq!(result.subject, fixed.subject);
        for (index, row) in result.observations.iter().enumerate() {
            assert_eq!(row.index, index);
            assert_eq!(row.drive, inputs[index]);
            assert_eq!(row.result, fixed.observations[index].step);
            assert_eq!(row.result.committed.exchange.total_nanomoles(), 100);
        }
        let text = result.to_string();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines[1], "fixture=authored-boundary");
        assert_eq!(lines.len(), 8);
        assert!(lines[4].contains("held_inflow_ml_per_s"));
        for (i, label) in ["none", "air-to-fluid", "fluid-to-air"]
            .into_iter()
            .enumerate()
        {
            assert_eq!(lines[i + 5].split('\t').nth(10), Some(label));
        }
    }

    #[test]
    fn varying_time_and_inflow_change_the_native_outputs() {
        let result = run_authored(&[
            drive(1000, 0.0, 8.0 * LN_2),
            drive(1000, 0.0, 0.0),
            drive(2000, 0.0, 8.0 * LN_2),
        ])
        .unwrap();
        let expected = [(1000, 8.0), (2000, 4.0), (4000, 7.0)];
        for (row, (time, volume)) in result.observations.iter().zip(expected) {
            assert_eq!(row.result.committed.elapsed.as_millis(), time);
            let actual = row.result.committed.hydraulic.end.excess_volume.get();
            assert!((actual - volume).abs() <= 1e-12);
            assert_eq!(row.result.committed.exchange.total_nanomoles(), 100);
        }
    }

    #[test]
    fn exact_bounds_and_indexed_duration_rejection() {
        assert_eq!(run_authored(&[]), Err(AuthoredRunError::Empty));
        let neutral = drive(1, 0.0, 0.0);
        let longest = [neutral; MAX_AUTHORED_STEPS];
        assert_eq!(
            run_authored(&longest).unwrap().observations.len(),
            MAX_AUTHORED_STEPS
        );
        assert_eq!(
            run_authored(&[neutral; MAX_AUTHORED_STEPS + 1]),
            Err(AuthoredRunError::TooManySteps)
        );
        let last = drive(MAX_AUTHORED_STEP_MS, 0.0, 0.0);
        let at_limit = [last; 10];
        assert_eq!(
            run_authored(&at_limit)
                .unwrap()
                .observations
                .last()
                .unwrap()
                .result
                .committed
                .elapsed
                .as_millis(),
            MAX_AUTHORED_DURATION_MS
        );
        let mut too_long = at_limit.to_vec();
        too_long.push(neutral);
        assert_eq!(
            run_authored(&too_long),
            Err(AuthoredRunError::DurationBudget { index: 10 })
        );
        for bad in [MAX_AUTHORED_STEP_MS + 1, u64::MAX] {
            assert_eq!(
                run_authored(&[neutral, drive(bad, 0.0, 0.0)]),
                Err(AuthoredRunError::StepDuration { index: 1 })
            );
        }
    }

    #[test]
    fn exact_encoded_prefix_and_suffix_match_uninterrupted_for_both_splits() {
        let inputs = [
            drive(500, 0.0, 8.0 * LN_2),
            drive(1000, -0.5, 0.0),
            drive(2000, 0.5, 8.0 * LN_2),
        ];
        let whole = run_authored(&inputs).unwrap();
        for completed in 1..=2 {
            let (prefix, paused) = run_authored_prefix(&inputs, completed).unwrap();
            let bytes = paused.encode_checkpoint();
            let loaded = CoupledPassive::decode_checkpoint(&bytes).unwrap();
            let suffix = resume_authored(&inputs, completed, loaded).unwrap();
            assert_eq!(prefix.observations, whole.observations[..completed]);
            assert_eq!(suffix.observations, whole.observations[completed..]);
            assert_eq!(paused.encode_checkpoint(), bytes);
            assert_eq!(suffix.subject, whole.subject);
        }
    }

    #[test]
    fn rejects_wrong_clock_and_byte_distinct_equal_float_state() {
        use crate::respiratory_mechanics::{PassiveCompartment, PassiveRc};
        let inputs = [drive(1000, 0.0, 8.0 * LN_2); 3];
        let (_, first) = run_authored_prefix(&inputs, 1).unwrap();
        assert_eq!(
            resume_authored(&inputs, 2, first),
            Err(AuthoredRunError::PrefixMismatch { completed: 2 })
        );

        let (reservoir, respiratory, stores) = first.checkpoint_parts();
        let (resistance, compliance) = respiratory.checkpoint_configuration();
        let opposite_zero =
            PassiveCompartment::new(PassiveRc::new(resistance, compliance).unwrap(), -0.0).unwrap();
        let mismatch = CoupledPassive::from_checkpoint_parts(reservoir, opposite_zero, stores);
        assert_eq!(first, mismatch);
        assert_ne!(first.encode_checkpoint(), mismatch.encode_checkpoint());
        assert_eq!(
            resume_authored(&inputs, 1, mismatch),
            Err(AuthoredRunError::PrefixMismatch { completed: 1 })
        );
        let wrong_config =
            PassiveCompartment::new(PassiveRc::new(resistance * 2.0, compliance).unwrap(), 0.0)
                .unwrap();
        let mismatch = CoupledPassive::from_checkpoint_parts(reservoir, wrong_config, stores);
        assert_eq!(
            resume_authored(&inputs, 1, mismatch),
            Err(AuthoredRunError::PrefixMismatch { completed: 1 })
        );
    }

    #[test]
    fn rejects_invalid_splits_and_model_invalid_future_without_returning_prefix() {
        let valid = drive(1000, 0.0, 8.0 * LN_2);
        let invalid = drive(1000, -4.0, 0.0);
        let inputs = [valid; 2];
        let (_, original) = run_authored_prefix(&inputs, 1).unwrap();
        for completed in [0, inputs.len(), usize::MAX] {
            assert_eq!(
                run_authored_prefix(&inputs, completed),
                Err(AuthoredRunError::InvalidSplit { completed })
            );
            assert_eq!(
                resume_authored(&inputs, completed, original),
                Err(AuthoredRunError::InvalidSplit { completed })
            );
        }
        assert_eq!(run_authored_prefix(&[], 0), Err(AuthoredRunError::Empty));
        assert_eq!(
            resume_authored(&[], 0, original),
            Err(AuthoredRunError::Empty)
        );
        let bad = [valid, invalid];
        let rejected = AuthoredRunError::Step {
            index: 1,
            source: CalculatedCoupledError::Law(TransferLawError::InvalidVolume),
        };
        for error in [
            run_authored_prefix(&[valid, drive(MAX_AUTHORED_STEP_MS + 1, 0.0, 0.0)], 1)
                .unwrap_err(),
            resume_authored(
                &[valid, drive(MAX_AUTHORED_STEP_MS + 1, 0.0, 0.0)],
                1,
                original,
            )
            .unwrap_err(),
        ] {
            assert_eq!(error, AuthoredRunError::StepDuration { index: 1 });
        }
        let persisted = original.encode_checkpoint();
        assert_eq!(run_authored_prefix(&bad, 1), Err(rejected));
        assert_eq!(resume_authored(&bad, 1, original), Err(rejected));
        assert_eq!(original.encode_checkpoint(), persisted);
    }

    #[test]
    fn invalid_final_effective_volume_reports_only_indexed_error() {
        let valid = drive(1000, 0.0, 8.0 * LN_2);
        let bad = drive(1000, -4.0, 0.0);
        let first = run_authored(&[valid]).unwrap();
        assert_eq!(
            run_authored(&[valid, bad]),
            Err(AuthoredRunError::Step {
                index: 1,
                source: CalculatedCoupledError::Law(TransferLawError::InvalidVolume),
            })
        );
        assert_eq!(run_authored(&[valid]).unwrap(), first);
    }
}
