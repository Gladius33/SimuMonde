//! Restart the fixed fictional passive scenario from a verified checkpoint.
//!
//! The accepted states are exactly the first and second deterministic prefix
//! states, including model parameters, clock, and inventories. This comparison
//! verifies compatibility with the current fixture, not checkpoint provenance
//! or authentication. Cross-platform floating-point differences may cause
//! rejection rather than an approximate match. Checkpoint publication is
//! no-clobber; reading and resuming never modify the checkpoint. The resulting
//! trace uses the scenario schema and contains only the unexecuted suffix.

use core::fmt;
use std::path::Path;

use crate::{
    checkpoint_file::{CheckpointFileError, read_checkpoint, write_new_checkpoint},
    coupled_passive::{CoupledPassive, PassiveBatchError, PassiveInput},
    passive_scenario::{
        PASSIVE_SCENARIO_SCHEMA, PassiveScenarioError, ScenarioObservation, ScriptedStep,
        fmt_scenario, scenario_start_and_steps,
    },
    subject::{BUILTIN_ADULT, SyntheticSubjectId},
};

#[derive(Debug)]
pub enum ScenarioRestartError {
    InvalidSplit,
    NotIntermediateFrontier,
    PrefixMismatch,
    Scenario(PassiveScenarioError),
    Batch(PassiveBatchError),
    File(CheckpointFileError),
}

impl From<PassiveScenarioError> for ScenarioRestartError {
    fn from(error: PassiveScenarioError) -> Self {
        Self::Scenario(error)
    }
}

impl From<PassiveBatchError> for ScenarioRestartError {
    fn from(error: PassiveBatchError) -> Self {
        Self::Batch(error)
    }
}

impl From<CheckpointFileError> for ScenarioRestartError {
    fn from(error: CheckpointFileError) -> Self {
        Self::File(error)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScenarioSegment {
    pub schema: u32,
    pub subject: SyntheticSubjectId,
    pub observations: Vec<ScenarioObservation>,
}

type PreparedScenario = (CoupledPassive, [ScriptedStep; 3], [PassiveInput; 3]);

fn prepare() -> Result<PreparedScenario, ScenarioRestartError> {
    let (state, script) = scenario_start_and_steps()?;
    let [a, b, c] = script;
    Ok((state, script, [a.input()?, b.input()?, c.input()?]))
}

/// Publish the documented fixture after exactly 1 or 2 steps. Refuses to
/// overwrite an existing destination, including malformed checkpoint files.
pub fn write_scenario_checkpoint(
    path: &Path,
    completed_steps: usize,
) -> Result<(), ScenarioRestartError> {
    if !matches!(completed_steps, 1 | 2) {
        return Err(ScenarioRestartError::InvalidSplit);
    }
    let (mut state, _, inputs) = prepare()?;
    state.advance_batch(&inputs[..completed_steps])?;
    write_new_checkpoint(path, &state)?;
    Ok(())
}

struct VerifiedPrefix {
    loaded: CoupledPassive,
    script: [ScriptedStep; 3],
    inputs: [PassiveInput; 3],
    completed: usize,
    frames: Vec<crate::coupled_passive::CoupledPassiveStep>,
}

fn verified_prefix(path: &Path) -> Result<VerifiedPrefix, ScenarioRestartError> {
    let loaded = read_checkpoint(path)?;
    let (mut expected, script, inputs) = prepare()?;
    let time = loaded.hydraulic_state().elapsed.as_millis();
    // Only the two intermediate frontiers have a nonempty continuation.
    let first = inputs[0].duration.as_millis();
    let second = first + inputs[1].duration.as_millis();
    let completed = if time == first {
        1
    } else if time == second {
        2
    } else {
        return Err(ScenarioRestartError::NotIntermediateFrontier);
    };
    let frames = expected.advance_batch(&inputs[..completed])?;
    if loaded.encode_checkpoint() != expected.encode_checkpoint() {
        return Err(ScenarioRestartError::PrefixMismatch);
    }
    Ok(VerifiedPrefix {
        loaded,
        script,
        inputs,
        completed,
        frames,
    })
}

fn segment(
    script: &[ScriptedStep],
    frames: Vec<crate::coupled_passive::CoupledPassiveStep>,
) -> ScenarioSegment {
    let observations = script
        .iter()
        .copied()
        .zip(frames)
        .map(|(step, frame)| step.observe(frame))
        .collect();
    ScenarioSegment {
        schema: PASSIVE_SCENARIO_SCHEMA,
        subject: BUILTIN_ADULT.id(),
        observations,
    }
}

/// Replay just the completed rows of the fixed scenario from a verified checkpoint.
pub fn replay_scenario_prefix(path: &Path) -> Result<ScenarioSegment, ScenarioRestartError> {
    let verified = verified_prefix(path)?;
    Ok(segment(
        &verified.script[..verified.completed],
        verified.frames,
    ))
}

/// Resume from the loaded intermediate state, not the reconstructed prefix.
pub fn resume_scenario(path: &Path) -> Result<ScenarioSegment, ScenarioRestartError> {
    let mut verified = verified_prefix(path)?;
    let frames = verified
        .loaded
        .advance_batch(&verified.inputs[verified.completed..])?;
    Ok(segment(&verified.script[verified.completed..], frames))
}

impl fmt::Display for ScenarioSegment {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_scenario(out, self.schema, self.subject, &self.observations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{exchange_contract::Nanomoles, passive_scenario::passive_scenario};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            loop {
                let key = NEXT.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "simumonde-scenario-restart-{}-{key}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => panic!("create test directory: {error}"),
                }
            }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn both_splits_match_full_record_suffix_and_never_change_disk() {
        let temp = TempDir::new();
        let full = passive_scenario().unwrap();
        let rendered = full.to_string();
        let lines: Vec<_> = rendered.lines().collect();
        for completed in 1..=2 {
            let path = temp.0.join(format!("split-{completed}.bin"));
            write_scenario_checkpoint(&path, completed).unwrap();
            let original = fs::read(&path).unwrap();
            let resumed = resume_scenario(&path).unwrap();
            assert_eq!(resumed.observations, full.observations[completed..]);
            assert_eq!(resumed.subject, full.subject);
            let resumed = resumed.to_string();
            let resumed_lines: Vec<_> = resumed.lines().collect();
            assert_eq!(&resumed_lines[..5], &lines[..5]);
            assert_eq!(&resumed_lines[5..], &lines[5 + completed..]);
            assert!(matches!(
                write_scenario_checkpoint(&path, completed),
                Err(ScenarioRestartError::File(CheckpointFileError::Io(error)))
                    if error.kind() == std::io::ErrorKind::AlreadyExists
            ));
            assert_eq!(fs::read(path).unwrap(), original);
        }
    }

    #[test]
    fn valid_but_unrelated_and_completed_checkpoints_do_not_resume() {
        let temp = TempDir::new();
        let path = temp.0.join("foreign.bin");
        let (mut foreign, _, mut inputs) = prepare().unwrap();
        inputs[1].transfer_amount = Nanomoles::new(1);
        foreign.advance_batch(&inputs[..2]).unwrap();
        write_new_checkpoint(&path, &foreign).unwrap();
        assert!(matches!(
            resume_scenario(&path),
            Err(ScenarioRestartError::PrefixMismatch)
        ));
        assert_eq!(read_checkpoint(&path).unwrap(), foreign);

        let path = temp.0.join("completed.bin");
        let (mut full, _, inputs) = prepare().unwrap();
        full.advance_batch(&inputs).unwrap();
        write_new_checkpoint(&path, &full).unwrap();
        assert!(matches!(
            resume_scenario(&path),
            Err(ScenarioRestartError::NotIntermediateFrontier)
        ));
        assert_eq!(read_checkpoint(&path).unwrap(), full);
        let invalid = temp.0.join("invalid.bin");
        for completed in [0, 3, usize::MAX] {
            assert!(matches!(
                write_scenario_checkpoint(&invalid, completed),
                Err(ScenarioRestartError::InvalidSplit)
            ));
        }
        assert!(!invalid.exists());
    }
}
