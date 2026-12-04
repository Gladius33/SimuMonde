//! Paired mathematical comparison; deliberately not an organism model.
//!
//! The only changed policy is whether positive prior branch excursions
//! may reduce a synthetic imposed inflow by a bounded amount. The paired
//! branches do not infer intrathoracic pressure or any clinical quantity.

use std::{f64::consts::LN_2, fmt, path::Path};

use crate::{
    arterial_rcr::{ArterialRcr, ArterialRcrError},
    arterial_reservoir::{
        ArterialReservoir, ComplianceMlPerMmhg, FlowMlPerS, PressureMmhg, ReservoirError,
        ReservoirState, ResistanceMmhgSPerMl, VolumeMl,
    },
    parallel_respiration::ParallelRespiration,
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError, PassiveCompartment, PassiveRc},
    synthetic_air_liquid_coupling::{SyntheticCouplingError, SyntheticCouplingLaw},
    synthetic_cardiorespiratory::{
        SyntheticCardiorespiratory, SyntheticCardiorespiratoryError, SyntheticCardiorespiratoryStep,
    },
    synthetic_joint_checkpoint::JointCheckpointFileError,
    synthetic_joint_ledger::{JointLedgerError, audit_step},
    synthetic_joint_program::{HeldJointPhase, JointProgramError, run_joint_program},
    units::StepMs,
};

#[derive(Debug)]
pub enum PairedCardiorespiratoryError {
    Duration,
    Arterial(ReservoirError),
    Respiratory(MechanicsError),
    Rcr(ArterialRcrError),
    Law(SyntheticCouplingError),
    Joint(SyntheticCardiorespiratoryError),
    Program(JointProgramError),
    Ledger(JointLedgerError),
    Checkpoint(JointCheckpointFileError),
    InvalidSplit,
    PrefixMismatch,
}

impl From<ReservoirError> for PairedCardiorespiratoryError {
    fn from(error: ReservoirError) -> Self {
        Self::Arterial(error)
    }
}

impl From<MechanicsError> for PairedCardiorespiratoryError {
    fn from(error: MechanicsError) -> Self {
        Self::Respiratory(error)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PairedCardiorespiratoryFixture {
    frames: [[SyntheticCardiorespiratoryStep; 2]; 2],
}

fn initial_models()
-> Result<(SyntheticCardiorespiratory, ReservoirState), PairedCardiorespiratoryError> {
    let resp = ParallelRespiration::new([
        PassiveCompartment::new(PassiveRc::new(0.5 / LN_2, 1.0)?, 0.0)?,
        PassiveCompartment::new(PassiveRc::new(1.0 / LN_2, 1.0)?, 0.0)?,
    ]);
    let arterial = ArterialReservoir::new(
        PressureMmhg::new(1.0)?,
        ComplianceMlPerMmhg::new(2.0)?,
        ResistanceMmhgSPerMl::new(0.5 / LN_2)?,
        VolumeMl::new(8.0)?,
    )?;
    let arterial = ArterialRcr::new(arterial, 0.5).map_err(PairedCardiorespiratoryError::Rcr)?;
    let state = arterial.reservoir_state();
    let model = SyntheticCardiorespiratory::new(resp, arterial)
        .map_err(PairedCardiorespiratoryError::Joint)?;
    Ok((model, state))
}

pub fn run_paired_cardiorespiratory_fixture()
-> Result<PairedCardiorespiratoryFixture, PairedCardiorespiratoryError> {
    let (initial, _) = initial_models()?;
    let duration = StepMs::from_millis(1000).ok_or(PairedCardiorespiratoryError::Duration)?;
    let command = FlowMlPerS::new(8.0 * LN_2)?;
    let run_branch = |mut model: SyntheticCardiorespiratory, gain| {
        let law = SyntheticCouplingLaw::new(gain, FlowMlPerS::new(2.0)?)
            .map_err(PairedCardiorespiratoryError::Law)?;
        let phase = |model: &mut SyntheticCardiorespiratory, held| {
            model
                .advance(
                    duration,
                    HeldAirwayPressure::from_cmh2o(held)?,
                    command,
                    law,
                )
                .map_err(PairedCardiorespiratoryError::Joint)
        };
        Ok::<_, PairedCardiorespiratoryError>([phase(&mut model, 2.0)?, phase(&mut model, 1.25)?])
    };
    Ok(PairedCardiorespiratoryFixture {
        frames: [run_branch(initial, 0.0)?, run_branch(initial, 1.0)?],
    })
}

impl fmt::Display for PairedCardiorespiratoryFixture {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            out,
            "schema=1\nmodel=synthetic-cardiorespiratory-coupling\nintended_use=fictional-simulation\nclinical_use=unsupported\ncoupling_input=committed-prior-excursion"
        )?;
        writeln!(
            out,
            "branch\telapsed_ms\tprior_excursion_l\tcurrent_excursion_l\tinflow_ml_per_s\treduction_ml_per_s\tarterial_storage_ml\tarterial_inlet_mmhg"
        )?;
        for (name, branch) in ["open", "coupled"].into_iter().zip(&self.frames) {
            for frame in branch {
                writeln!(
                    out,
                    "{name}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    frame.respiratory.elapsed_ms,
                    frame.coupling.prior_total_excursion_l,
                    frame
                        .respiratory
                        .regions
                        .iter()
                        .map(|r| r.volume_excursion_l)
                        .sum::<f64>(),
                    frame.coupling.effective.get(),
                    frame.coupling.reduction.get(),
                    frame.arterial.reservoir.end.excess_volume.get(),
                    frame.arterial.inlet_end.get(),
                )?;
            }
        }
        Ok(())
    }
}

fn joint_budget_inputs()
-> Result<([HeldJointPhase; 4], SyntheticCouplingLaw), PairedCardiorespiratoryError> {
    let law = SyntheticCouplingLaw::new(1.0, FlowMlPerS::new(2.0)?)
        .map_err(PairedCardiorespiratoryError::Law)?;
    let phase = |duration, pressure, flow| -> Result<_, PairedCardiorespiratoryError> {
        Ok(HeldJointPhase {
            duration: StepMs::from_millis(duration)
                .ok_or(PairedCardiorespiratoryError::Duration)?,
            airway: HeldAirwayPressure::from_cmh2o(pressure)?,
            inflow: FlowMlPerS::new(flow)?,
        })
    };
    let phases = [
        phase(1000, 2.0, 8.0 * LN_2)?,
        phase(1000, 1.25, 0.0)?,
        phase(2000, 0.0, 4.0 * LN_2)?,
        phase(1000, 2.0, 0.0)?,
    ];
    Ok((phases, law))
}

/// Audit every boundary of a deliberately fictitious four-phase program.
pub fn run_joint_budget_fixture() -> Result<String, PairedCardiorespiratoryError> {
    let (mut model, _) = initial_models()?;
    let (phases, law) = joint_budget_inputs()?;
    render_joint_budget(&mut model, &phases, law)
}

/// Save an interior frontier of the fixed fixture. The file is published
/// only after the entire displayed prefix and its balances are accepted.
pub fn save_joint_budget_fixture(
    completed: usize,
    path: &Path,
) -> Result<String, PairedCardiorespiratoryError> {
    let (mut model, _) = initial_models()?;
    let (phases, law) = joint_budget_inputs()?;
    if !(1..phases.len()).contains(&completed) {
        return Err(PairedCardiorespiratoryError::InvalidSplit);
    }
    let report = render_joint_budget(&mut model, &phases[..completed], law)?;
    model
        .save_new_checkpoint(path)
        .map_err(PairedCardiorespiratoryError::Checkpoint)?;
    Ok(report)
}

/// Restore only verified prefixes of this built-in fixture. Generic SDK
/// opens still accept other valid model states but make no provenance claim.
pub fn resume_joint_budget_fixture(path: &Path) -> Result<String, PairedCardiorespiratoryError> {
    use PairedCardiorespiratoryError as Error;
    let mut loaded =
        SyntheticCardiorespiratory::load_checkpoint(path).map_err(Error::Checkpoint)?;
    let (mut expected, _) = initial_models()?;
    let (phases, law) = joint_budget_inputs()?;
    let mut elapsed = 0;
    let split = phases
        .iter()
        .take(phases.len() - 1)
        .position(|phase| {
            elapsed += phase.duration.as_millis();
            elapsed == loaded.elapsed_ms()
        })
        .map(|i| i + 1)
        .ok_or(Error::InvalidSplit)?;
    run_joint_program(&mut expected, &phases[..split], law).map_err(Error::Program)?;
    if expected.encode_checkpoint() != loaded.encode_checkpoint() {
        return Err(Error::PrefixMismatch);
    }
    render_joint_budget(&mut loaded, &phases[split..], law)
}

fn render_joint_budget(
    model: &mut SyntheticCardiorespiratory,
    phases: &[HeldJointPhase],
    law: SyntheticCouplingLaw,
) -> Result<String, PairedCardiorespiratoryError> {
    use std::fmt::Write as _;
    let mut staged = *model;
    let mut state = model.checkpoint_parts().1.reservoir_state();
    let frames = run_joint_program(&mut staged, phases, law)
        .map_err(PairedCardiorespiratoryError::Program)?;
    let mut report = String::from(concat!(
        "schema=1\nmodel=synthetic-joint-budget\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "start_ms\tend_ms\tprior_excursion_l\teffective_ml_per_s\tentered_ml\tstored_delta_ml\tdischarged_ml\tresidual_ml\tstorage_ml\n"
    ));
    for frame in frames {
        let o = frame.observation;
        let ledger = audit_step(state, frame.phase.duration, 1.0 / LN_2, &o)
            .map_err(PairedCardiorespiratoryError::Ledger)?;
        state = o.arterial.reservoir.end;
        writeln!(
            report,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            frame.start_ms,
            frame.end_ms,
            o.coupling.prior_total_excursion_l,
            o.coupling.effective.get(),
            ledger.entered_ml,
            ledger.storage_delta_ml,
            ledger.discharged_ml,
            ledger.residual_ml,
            state.excess_volume.get(),
        )
        .expect("writing to a String is infallible");
    }
    *model = staged;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn fixed_prefix_matches_all_three_exact_continuations() {
        let path = Temp(std::env::temp_dir().join(format!(
            "simumonde-joint-fixture-library-{}",
            std::process::id()
        )));
        fs::create_dir(&path.0).unwrap();
        let full = run_joint_budget_fixture().unwrap();
        let expected = full.lines().skip(5).collect::<Vec<_>>();
        let mut tampered = None;
        for split in 1..=3 {
            let file = path.0.join(format!("{split}.bin"));
            let pre = save_joint_budget_fixture(split, &file).unwrap();
            let post = resume_joint_budget_fixture(&file).unwrap();
            let combined = pre
                .lines()
                .skip(5)
                .chain(post.lines().skip(5))
                .collect::<Vec<_>>();
            assert_eq!(combined, expected);
            if split == 2 {
                let mut unexpected = fs::read(&file).unwrap();
                // Change only a real, well-formed reservoir volume at the
                // correct elapsed frontier. It is not the commanded prefix.
                unexpected[88..96].copy_from_slice(&3.125_f64.to_le_bytes());
                assert!(SyntheticCardiorespiratory::decode_checkpoint(&unexpected).is_ok());
                tampered = Some(unexpected);
            }
        }
        let forged = path.0.join("other-same-time.bin");
        fs::write(&forged, tampered.unwrap()).unwrap();
        assert!(matches!(
            resume_joint_budget_fixture(&forged),
            Err(PairedCardiorespiratoryError::PrefixMismatch)
        ));
    }
}
