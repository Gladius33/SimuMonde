//! Bounded, transactional programs of held inputs to the fictional joint model.
//!
//! Every phase uses the latest already committed respiratory observation
//! from within the candidate program, including at the boundary between
//! successive segments. The commands and all observations are strictly
//! synthetic; this interface has no interpretation as a patient record,
//! equipment command, or therapeutic protocol.

use crate::{
    arterial_reservoir::FlowMlPerS,
    respiratory_mechanics::HeldAirwayPressure,
    synthetic_air_liquid_coupling::SyntheticCouplingLaw,
    synthetic_cardiorespiratory::{
        SyntheticCardiorespiratory, SyntheticCardiorespiratoryError, SyntheticCardiorespiratoryStep,
    },
    units::StepMs,
};

/// Maximum nonempty phase count per atomic program.
pub const MAX_JOINT_PROGRAM_STEPS: usize = 128;

/// Commands held at the prevailing frontier for one positive duration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldJointPhase {
    pub duration: StepMs,
    pub airway: HeldAirwayPressure,
    pub inflow: FlowMlPerS,
}

/// Original held input and the complete observation from the accepted phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointProgramFrame {
    pub start_ms: u64,
    pub end_ms: u64,
    pub phase: HeldJointPhase,
    pub observation: SyntheticCardiorespiratoryStep,
}

/// A rejected sequence; no frames or partial state escape on error.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JointProgramError {
    Empty,
    TooManySteps,
    Step {
        index: usize,
        source: SyntheticCardiorespiratoryError,
    },
}

/// Apply a validated caller-selected law across a nonempty held sequence.
///
/// Each step is advanced through the joint owner's native atomic API.
/// Publication occurs only after the final step succeeds, and the original
/// state and clock remain untouched on an indexed error.
pub fn run_joint_program(
    model: &mut SyntheticCardiorespiratory,
    phases: &[HeldJointPhase],
    law: SyntheticCouplingLaw,
) -> Result<Vec<JointProgramFrame>, JointProgramError> {
    if phases.is_empty() {
        return Err(JointProgramError::Empty);
    }
    if phases.len() > MAX_JOINT_PROGRAM_STEPS {
        return Err(JointProgramError::TooManySteps);
    }
    let mut candidate = *model;
    let mut frames = Vec::with_capacity(phases.len());
    for (index, phase) in phases.iter().copied().enumerate() {
        let start_ms = candidate.elapsed_ms();
        let observation = candidate
            .advance(phase.duration, phase.airway, phase.inflow, law)
            .map_err(|source| JointProgramError::Step { index, source })?;
        frames.push(JointProgramFrame {
            start_ms,
            end_ms: candidate.elapsed_ms(),
            phase,
            observation,
        });
    }
    *model = candidate;
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        arterial_rcr::ArterialRcr,
        arterial_reservoir::{
            ArterialReservoir, ComplianceMlPerMmhg, PressureMmhg, ResistanceMmhgSPerMl, VolumeMl,
        },
        parallel_respiration::ParallelRespiration,
        respiratory_mechanics::{PassiveCompartment, PassiveRc},
    };

    fn start() -> SyntheticCardiorespiratory {
        let a = PassiveCompartment::new(PassiveRc::new(1.0, 1.0).unwrap(), 0.0).unwrap();
        let b = PassiveCompartment::new(PassiveRc::new(2.0, 1.0).unwrap(), 0.0).unwrap();
        let reservoir = ArterialReservoir::new(
            PressureMmhg::new(1.0).unwrap(),
            ComplianceMlPerMmhg::new(1.0).unwrap(),
            ResistanceMmhgSPerMl::new(1.0).unwrap(),
            VolumeMl::new(1.0).unwrap(),
        )
        .unwrap();
        SyntheticCardiorespiratory::new(
            ParallelRespiration::new([a, b]),
            ArterialRcr::new(reservoir, 0.5).unwrap(),
        )
        .unwrap()
    }

    fn phase(ms: u64, pressure: f64, inflow: f64) -> HeldJointPhase {
        HeldJointPhase {
            duration: StepMs::from_millis(ms).unwrap(),
            airway: HeldAirwayPressure::from_cmh2o(pressure).unwrap(),
            inflow: FlowMlPerS::new(inflow).unwrap(),
        }
    }

    fn law() -> SyntheticCouplingLaw {
        SyntheticCouplingLaw::new(1.0, FlowMlPerS::new(2.0).unwrap()).unwrap()
    }

    #[test]
    fn exact_causal_frontiers_match_manual_advances_and_split() {
        let initial = start();
        let phases = [
            phase(500, 2.0, 3.0),
            phase(1250, 0.5, 2.0),
            phase(750, -0.5, 4.0),
        ];
        let mut whole = initial;
        let frames = run_joint_program(&mut whole, &phases, law()).unwrap();
        let mut manual = initial;
        let mut prior = 0.0;
        for ((frame, phase), frontier) in
            frames
                .iter()
                .zip(phases)
                .zip([(0, 500), (500, 1750), (1750, 2500)])
        {
            assert_eq!((frame.start_ms, frame.end_ms), frontier);
            assert_eq!(frame.phase, phase);
            assert_eq!(
                frame.observation,
                manual
                    .advance(phase.duration, phase.airway, phase.inflow, law())
                    .unwrap()
            );
            assert_eq!(frame.observation.coupling.prior_total_excursion_l, prior);
            prior = frame
                .observation
                .respiratory
                .regions
                .iter()
                .map(|region| region.volume_excursion_l)
                .sum();
        }
        assert_eq!(frames[0].observation.coupling.reduction.get(), 0.0);
        assert!(frames[1].observation.coupling.reduction.get() > 0.0);
        assert_eq!(whole, manual);

        for split in [1, 2] {
            let mut resumed = initial;
            let mut separated = run_joint_program(&mut resumed, &phases[..split], law()).unwrap();
            separated.extend(run_joint_program(&mut resumed, &phases[split..], law()).unwrap());
            assert_eq!(separated, frames);
            assert_eq!(resumed, whole);
        }
    }

    #[test]
    fn a_late_arterial_failure_keeps_the_existing_program_frontier() {
        let mut model = start();
        run_joint_program(&mut model, &[phase(100, 1.0, 2.0)], law()).unwrap();
        let before = model;
        let good = phase(100, 2.0, 3.0);
        let invalid = phase(2000, -0.25, f64::MAX);
        assert!(matches!(
            run_joint_program(&mut model, &[good, good, invalid], law()),
            Err(JointProgramError::Step {
                index: 2,
                source: SyntheticCardiorespiratoryError::Arterial(_),
            })
        ));
        assert_eq!(model, before);
        let retried = run_joint_program(&mut model, &[good], law()).unwrap();
        assert_eq!((retried[0].start_ms, retried[0].end_ms), (100, 200));
    }

    #[test]
    fn checks_program_count_before_advancing() {
        let mut model = start();
        let before = model;
        let too_many = [phase(1, 0.0, 1.0); MAX_JOINT_PROGRAM_STEPS + 1];
        assert_eq!(
            run_joint_program(&mut model, &[], law()),
            Err(JointProgramError::Empty)
        );
        assert_eq!(
            run_joint_program(&mut model, &too_many, law()),
            Err(JointProgramError::TooManySteps)
        );
        assert_eq!(model, before);
        let maximum =
            run_joint_program(&mut model, &too_many[..MAX_JOINT_PROGRAM_STEPS], law()).unwrap();
        assert_eq!(maximum.len(), MAX_JOINT_PROGRAM_STEPS);
        assert_eq!(model.elapsed_ms(), 128);
    }
}
