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
    coupled_passive::{CalculatedCoupledError, CalculatedPassiveInput, CalculatedPassiveStep},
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
    Fixture(CalculatedScenarioError),
    Step {
        index: usize,
        source: CalculatedCoupledError,
    },
}

pub fn run_authored(steps: &[BoundaryStep]) -> Result<AuthoredRun, AuthoredRunError> {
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

    let (mut model, law) = start_calculated_fixture().map_err(AuthoredRunError::Fixture)?;
    let mut observations = Vec::with_capacity(steps.len());
    for (index, &drive) in steps.iter().enumerate() {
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
        observations.push(AuthoredObservation {
            index,
            drive,
            result,
        });
    }
    Ok(AuthoredRun {
        schema: AUTHORED_RUN_SCHEMA,
        subject: BUILTIN_ADULT.id(),
        observations,
    })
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
