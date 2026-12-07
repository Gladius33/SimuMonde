//! A typed sandbox for reviewing a potential neutral workload branch.
use super::{command_checkpoint, fail, read_workload, stage_workload, validate_fork_source};
use simumonde_core::command_checkpoint::{CommandCheckpoint, CommandSession};
use std::path::Path;

pub(super) const USAGE: &str = "\n       simumonde-scenario prepare-workload-candidate <checkpoint> <workload-file> <new-candidate>";

struct Candidate {
    bytes: Vec<u8>,
    source_state: String,
    predicted_state: String,
    workload: String,
}

fn produce(mut checkpoint: CommandCheckpoint, workload: &Path) -> Result<Candidate, String> {
    let source_state = validate_fork_source(&checkpoint)?;
    let rows = read_workload(workload)?;
    let staged = stage_workload(&mut checkpoint, &rows)?;
    if !staged.would_publish {
        return Err("a reviewed workload requires fresh receipt keys".into());
    }
    let predicted_state = validate_fork_source(&checkpoint)?;
    let bytes = command_checkpoint::encode_v2(&checkpoint).map_err(fail)?;
    Ok(Candidate {
        bytes,
        source_state,
        predicted_state,
        workload: staged.response,
    })
}

pub(super) fn prepare(
    source: &Path,
    workload: &Path,
    destination: &Path,
) -> Result<String, String> {
    let (_, checkpoint) = command_checkpoint::read_published_v2(source).map_err(fail)?;
    let candidate = produce(checkpoint, workload)?;
    CommandSession::create_from_v2(destination, &candidate.bytes).map_err(fail)?;
    Ok(format!(
        concat!(
            r#"{{"scope":"neutral-reviewed-workload-v1","candidate_created":true,"#,
            r#""source_state":{},"predicted_state":{},"workload":{}}}"#
        ),
        candidate.source_state, candidate.predicted_state, candidate.workload,
    ))
}
