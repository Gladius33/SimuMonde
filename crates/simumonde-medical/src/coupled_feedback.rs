//! Two fully advanced branches of a fixed fictional coupled benchmark.
//!
//! The first held disturbance is identical for both branches and the state
//! committed at 1,000 ms is the common release state. On each later step,
//! feedback computes a command from the preceding committed excursion of its
//! own branch. The current step is never observed early. Both branches
//! integrate the same hydraulic input and calculate their own passive
//! inventory transfer from their actual mechanical results. This is a fixed
//! synthetic arithmetic fixture, not a medical model or equipment guidance.

use core::f64::consts::LN_2;

use crate::{
    arterial_reservoir::{FlowMlPerS, ReservoirError},
    calculated_scenario::{
        BASELINE_AIR_L, BASELINE_FLUID_L, CalculatedScenarioError, start_calculated_fixture,
    },
    coupled_passive::{CalculatedCoupledError, CalculatedPassiveInput, CalculatedPassiveStep},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError},
    subject::{BUILTIN_ADULT, SyntheticSubjectId},
    synthetic_feedback::{Feedback, FeedbackError},
    units::StepMs,
};

pub const COUPLED_FEEDBACK_SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CoupledFeedbackEvent {
    Release,
    Recovery,
}

impl CoupledFeedbackEvent {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Recovery => "recovery",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeedbackBranch {
    Shared,
    Open,
    Corrected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoupledFeedbackError {
    InvalidScript,
    Fixture(CalculatedScenarioError),
    Airway(MechanicsError),
    Inflow(ReservoirError),
    Configuration(FeedbackError),
    Command {
        index: usize,
        source: FeedbackError,
    },
    Step {
        index: usize,
        branch: FeedbackBranch,
        source: CalculatedCoupledError,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoupledFeedbackObservation {
    pub event: CoupledFeedbackEvent,
    pub disturbance: HeldAirwayPressure,
    pub open_command: HeldAirwayPressure,
    pub corrected_command: HeldAirwayPressure,
    pub open: CalculatedPassiveStep,
    pub corrected: CalculatedPassiveStep,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoupledFeedbackFixture {
    pub schema: u32,
    pub subject: SyntheticSubjectId,
    pub release_ms: u64,
    pub observations: [CoupledFeedbackObservation; 5],
}

/// Execute the fixed pair of branches. No trace survives a failed step.
pub fn coupled_feedback_fixture() -> Result<CoupledFeedbackFixture, CoupledFeedbackError> {
    let feedback = Feedback::new(0.5, 0.25).map_err(CoupledFeedbackError::Configuration)?;
    run(feedback, [0.0; 4])
}

fn run(
    feedback: Feedback,
    disturbances: [f64; 4],
) -> Result<CoupledFeedbackFixture, CoupledFeedbackError> {
    let duration = StepMs::from_millis(1000).ok_or(CoupledFeedbackError::InvalidScript)?;
    let hydraulic_inflow = FlowMlPerS::new(8.0 * LN_2).map_err(CoupledFeedbackError::Inflow)?;
    let input = |airway| CalculatedPassiveInput {
        duration,
        airway,
        hydraulic_inflow,
        baseline_air_volume_l: BASELINE_AIR_L,
        baseline_fluid_volume_l: BASELINE_FLUID_L,
    };
    let (mut open_model, law) =
        start_calculated_fixture().map_err(CoupledFeedbackError::Fixture)?;
    let warmup = HeldAirwayPressure::from_cmh2o(1.0).map_err(CoupledFeedbackError::Airway)?;
    let shared = open_model
        .advance_with_transfer_law(input(warmup), law)
        .map_err(|source| CoupledFeedbackError::Step {
            index: 0,
            branch: FeedbackBranch::Shared,
            source,
        })?;
    let mut corrected_model = open_model;
    let release = CoupledFeedbackObservation {
        event: CoupledFeedbackEvent::Release,
        disturbance: warmup,
        open_command: warmup,
        corrected_command: warmup,
        open: shared,
        corrected: shared,
    };
    let mut observations = [release; 5];
    for (offset, raw) in disturbances.into_iter().enumerate() {
        let index = offset + 1;
        let disturbance =
            HeldAirwayPressure::from_cmh2o(raw).map_err(CoupledFeedbackError::Airway)?;
        let corrected_command = feedback
            .command(
                disturbance,
                corrected_model.respiratory_volume_excursion_l(),
            )
            .map_err(|source| CoupledFeedbackError::Command { index, source })?;
        let open = open_model
            .advance_with_transfer_law(input(disturbance), law)
            .map_err(|source| CoupledFeedbackError::Step {
                index,
                branch: FeedbackBranch::Open,
                source,
            })?;
        let corrected = corrected_model
            .advance_with_transfer_law(input(corrected_command), law)
            .map_err(|source| CoupledFeedbackError::Step {
                index,
                branch: FeedbackBranch::Corrected,
                source,
            })?;

        observations[index] = CoupledFeedbackObservation {
            event: CoupledFeedbackEvent::Recovery,
            disturbance,
            open_command: disturbance,
            corrected_command,
            open,
            corrected,
        };
    }
    Ok(CoupledFeedbackFixture {
        schema: COUPLED_FEEDBACK_SCHEMA,
        subject: BUILTIN_ADULT.id(),
        release_ms: shared.committed.elapsed.as_millis(),
        observations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::passive_transfer::TransferLawError;

    #[test]
    fn causal_commands_and_mechanics_match_hand_computed_sequence() {
        let fixture = coupled_feedback_fixture().unwrap();
        let rows = fixture.observations;
        assert_eq!(fixture.release_ms, 1000);
        assert_eq!(fixture.subject.as_str(), "sim-adult-demo-01");
        assert_eq!(rows[0].event, CoupledFeedbackEvent::Release);
        assert_eq!(rows[0].open, rows[0].corrected);
        assert_eq!(rows[0].open_command.get(), 1.0);
        assert_eq!(rows[0].corrected_command.get(), 1.0);

        let expected_open = [0.5, 0.25, 0.125, 0.0625, 0.03125];
        let expected_corrected = [0.5, 0.125, 0.03125, 0.0078125, 0.001953125];
        for (index, row) in rows.iter().enumerate() {
            let time = (index as u64 + 1) * 1000;
            assert_eq!(row.open.committed.elapsed.as_millis(), time);
            assert_eq!(row.corrected.committed.elapsed.as_millis(), time);
            assert_eq!(
                row.open.committed.hydraulic,
                row.corrected.committed.hydraulic
            );
            assert_eq!(row.open.committed.exchange.total_nanomoles(), 100);
            assert_eq!(row.corrected.committed.exchange.total_nanomoles(), 100);
            let actual_open = row.open.committed.respiratory.volume_excursion_l;
            let actual_corrected = row.corrected.committed.respiratory.volume_excursion_l;
            assert!((actual_open - expected_open[index]).abs() < 1e-12);
            assert!((actual_corrected - expected_corrected[index]).abs() < 1e-12);
            if index != 0 {
                assert_eq!(row.event, CoupledFeedbackEvent::Recovery);
                assert_eq!(row.disturbance.get(), 0.0);
                assert_eq!(row.open_command, row.disturbance);
                assert!(row.corrected_command.get() < 0.0);
                assert!(
                    (row.corrected_command.get() + expected_corrected[index - 1] * 0.5).abs()
                        < 1e-12
                );
                assert!(row.open.committed.respiratory.final_flow_l_per_s < 0.0);
                assert!(row.corrected.committed.respiratory.final_flow_l_per_s < 0.0);
            }
        }
        assert!(
            rows[1..]
                .iter()
                .any(|row| row.open.proposal != row.corrected.proposal)
        );
    }

    #[test]
    fn zero_feedback_identically_replays_open_and_late_error_has_no_trace() {
        let off = Feedback::new(0.0, 0.25).unwrap();
        let control = run(off, [0.0; 4]).unwrap();
        for row in control.observations {
            assert_eq!(row.open, row.corrected);
            assert_eq!(row.open_command, row.corrected_command);
        }
        assert_eq!(
            run(off, [0.0, 0.0, 0.0, -4.0]),
            Err(CoupledFeedbackError::Step {
                index: 4,
                branch: FeedbackBranch::Open,
                source: CalculatedCoupledError::Law(TransferLawError::InvalidVolume),
            })
        );
        assert_eq!(run(off, [0.0; 4]).unwrap(), control);
    }
}
