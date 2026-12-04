//! Exact restart of a bounded fictional boundary program. The checkpoint
//! binds the exact input bytes, not a medical record or authenticated source.

use std::path::Path;

use crate::{
    authored_checkpoint::{self, AuthoredCheckpointError, MAX_AUTHORED_CHECKPOINT_BYTES},
    authored_program::{AuthoredProgram, AuthoredProgramError},
    authored_runner::{
        AuthoredRun, AuthoredRunError, BoundaryStep, resume_authored, run_authored_prefix,
    },
    checkpoint_file::{CheckpointFileError, read_bounded_regular, write_new_record},
};

#[derive(Debug)]
pub enum AuthoredRestartError {
    Program(AuthoredProgramError),
    Run(AuthoredRunError),
    Checkpoint(AuthoredCheckpointError),
    File(CheckpointFileError),
    ProgramMismatch,
}

/// Read and validate exact source bytes before conversion to the SDK inputs.
pub fn authored_boundaries(source: &[u8]) -> Result<Vec<BoundaryStep>, AuthoredProgramError> {
    Ok(AuthoredProgram::parse(source)?
        .steps()
        .iter()
        .map(|step| BoundaryStep {
            duration: step.duration,
            airway: step.airway,
            hydraulic_inflow: step.hydraulic_inflow,
        })
        .collect())
}

/// Complete the requested prefix, publish a new checkpoint, and return the
/// prefix trace. A rejected split, prefix or write never replaces a file.
pub fn save(
    path: &Path,
    source: &[u8],
    completed: usize,
) -> Result<AuthoredRun, AuthoredRestartError> {
    let boundaries = authored_boundaries(source).map_err(AuthoredRestartError::Program)?;
    let (observations, state) =
        run_authored_prefix(&boundaries, completed).map_err(AuthoredRestartError::Run)?;
    let bytes = authored_checkpoint::encode(source, completed, &state)
        .map_err(AuthoredRestartError::Checkpoint)?;
    write_new_record(path, &bytes).map_err(AuthoredRestartError::File)?;
    Ok(observations)
}

/// Check the exact input and initial prefix state, then run only the suffix.
/// Read-only; a mismatched input, state or invalid suffix returns no trace.
pub fn resume(path: &Path, source: &[u8]) -> Result<AuthoredRun, AuthoredRestartError> {
    let boundaries = authored_boundaries(source).map_err(AuthoredRestartError::Program)?;
    let bytes = read_bounded_regular(path, MAX_AUTHORED_CHECKPOINT_BYTES)
        .map_err(AuthoredRestartError::File)?;
    let loaded = authored_checkpoint::decode(&bytes).map_err(AuthoredRestartError::Checkpoint)?;
    if loaded.program != source {
        return Err(AuthoredRestartError::ProgramMismatch);
    }
    resume_authored(&boundaries, loaded.completed, loaded.state).map_err(AuthoredRestartError::Run)
}
