//! Persist a causal authored exercise without re-applying its one-step edit.
//! The policy is reconstructed from the exact authored bytes and threshold
//! solely to verify the effective program. The suffix uses the loaded state.

use std::path::Path;

use crate::{
    authored_runner::{
        AuthoredRun, AuthoredRunError, resume_authored, run_authored, run_authored_prefix,
    },
    authored_trigger_checkpoint::{self, MAX_TRIGGER_CHECKPOINT_BYTES, TriggerCheckpointError},
    authored_trigger_fixture::{TriggerFixtureError, prepare_trigger},
    checkpoint_file::{CheckpointFileError, read_bounded_regular, write_new_record},
};

#[derive(Debug)]
pub enum TriggerRestartError {
    Plan(TriggerFixtureError),
    Run(AuthoredRunError),
    File(CheckpointFileError),
    Checkpoint(TriggerCheckpointError),
    SourceMismatch,
    ThresholdMismatch,
}

pub fn run(source: &[u8], threshold: f64) -> Result<AuthoredRun, TriggerRestartError> {
    let plan = prepare_trigger(source, threshold).map_err(TriggerRestartError::Plan)?;
    run_authored(&plan.effective).map_err(TriggerRestartError::Run)
}

pub fn save(
    path: &Path,
    source: &[u8],
    threshold: f64,
    completed: usize,
) -> Result<AuthoredRun, TriggerRestartError> {
    let plan = prepare_trigger(source, threshold).map_err(TriggerRestartError::Plan)?;
    let (observations, state) =
        run_authored_prefix(&plan.effective, completed).map_err(TriggerRestartError::Run)?;
    let bytes = authored_trigger_checkpoint::encode(source, threshold, completed, &state)
        .map_err(TriggerRestartError::Checkpoint)?;
    write_new_record(path, &bytes).map_err(TriggerRestartError::File)?;
    Ok(observations)
}

pub fn resume(
    path: &Path,
    source: &[u8],
    threshold: f64,
) -> Result<AuthoredRun, TriggerRestartError> {
    let bytes = read_bounded_regular(path, MAX_TRIGGER_CHECKPOINT_BYTES)
        .map_err(TriggerRestartError::File)?;
    let record =
        authored_trigger_checkpoint::decode(&bytes).map_err(TriggerRestartError::Checkpoint)?;
    if record.source != source {
        return Err(TriggerRestartError::SourceMismatch);
    }
    if record.threshold.to_bits() != threshold.to_bits() {
        return Err(TriggerRestartError::ThresholdMismatch);
    }
    let plan = prepare_trigger(source, threshold).map_err(TriggerRestartError::Plan)?;
    resume_authored(&plan.effective, record.completed, record.state)
        .map_err(TriggerRestartError::Run)
}
