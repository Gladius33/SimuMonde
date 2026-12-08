//! A typed sandbox for reviewing a potential neutral workload branch.
use super::{
    command_checkpoint, fail, guarded_error, read_workload, stage_workload, validate_fork_source,
};
use simumonde_core::command_checkpoint::{
    CheckpointChange, CheckpointWriter, CommandCheckpoint, CommandSession,
};
use std::path::Path;

pub(super) const USAGE: &str = "\n       simumonde-scenario prepare-workload-candidate <checkpoint> <workload-file> <new-candidate>\n       simumonde-scenario verify-workload-candidate <reference-checkpoint> <workload-file> <candidate>\n       simumonde-scenario publish-reviewed-workload <checkpoint> <reference-checkpoint> <workload-file> <candidate> <new-branch>\n       simumonde-scenario commit-reviewed-workload <checkpoint> <reference-checkpoint> <workload-file> <candidate>\n       simumonde-scenario inspect-reviewed-workload <checkpoint> <reference-checkpoint> <workload-file> <candidate>";

struct Candidate {
    bytes: Vec<u8>,
    checkpoint: CommandCheckpoint,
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
        checkpoint,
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

fn checked_candidate(
    reference: CommandCheckpoint,
    workload: &Path,
    candidate_path: &Path,
) -> Result<Candidate, String> {
    let candidate = produce(reference, workload)?;
    let (reviewed, _) = command_checkpoint::read_published_v2(candidate_path).map_err(fail)?;
    if reviewed != candidate.bytes {
        return Err("candidate bytes differ from the expected workload and receipts".into());
    }
    Ok(candidate)
}

pub(super) fn verify(
    reference: &Path,
    workload: &Path,
    candidate: &Path,
) -> Result<String, String> {
    let (_, reference) = command_checkpoint::read_published_v2(reference).map_err(fail)?;
    let candidate = checked_candidate(reference, workload, candidate)?;
    Ok(format!(
        concat!(
            r#"{{"scope":"neutral-reviewed-workload-v1","candidate_exact":true,"#,
            r#""source_state":{},"predicted_state":{}}}"#
        ),
        candidate.source_state, candidate.predicted_state,
    ))
}

pub(super) fn publish(
    source: &Path,
    reference: &Path,
    workload: &Path,
    candidate: &Path,
    branch: &Path,
) -> Result<String, String> {
    let (observed, _) = command_checkpoint::read_published_v2(source).map_err(fail)?;
    let (expected, original) = command_checkpoint::read_published_v2(reference).map_err(fail)?;
    if observed != expected {
        return Err("published source no longer matches the reviewed reference".into());
    }
    let candidate = checked_candidate(original, workload, candidate)?;
    // Re-check the stopped source before the independent no-clobber publication.
    // This is not a two-file lock or a promise to handle a concurrent writer.
    let (observed, _) = command_checkpoint::read_published_v2(source).map_err(fail)?;
    if observed != expected {
        return Err("published source changed during workload review".into());
    }
    CommandSession::create_from_v2(branch, &candidate.bytes).map_err(fail)?;
    Ok(format!(
        concat!(
            r#"{{"scope":"neutral-reviewed-workload-v1","candidate_exact":true,"#,
            r#""new_branch_published":true,"source_state":{},"predicted_state":{}}}"#
        ),
        candidate.source_state, candidate.predicted_state,
    ))
}

pub(super) fn commit(
    source: &Path,
    reference: &Path,
    workload: &Path,
    candidate_path: &Path,
) -> Result<String, String> {
    let (expected, original) = command_checkpoint::read_published_v2(reference).map_err(fail)?;
    let candidate = checked_candidate(original, workload, candidate_path)?;
    let mut writer = CheckpointWriter::acquire(source).map_err(fail)?;
    writer
        .update_if_bytes_match(&expected, |checkpoint| {
            *checkpoint = candidate.checkpoint;
            Ok(CheckpointChange::Replace(format!(
                concat!(
                    r#"{{"scope":"neutral-reviewed-workload-v1","candidate_exact":true,"#,
                    r#""committed_in_place":true,"workload":{}}}"#
                ),
                candidate.workload,
            )))
        })
        .map_err(guarded_error)
}

pub(super) fn inspect_commit(
    source: &Path,
    reference: &Path,
    workload: &Path,
    candidate_path: &Path,
) -> Result<String, String> {
    let (expected, original) = command_checkpoint::read_published_v2(reference).map_err(fail)?;
    let candidate = checked_candidate(original, workload, candidate_path)?;
    let (observed, checkpoint) = command_checkpoint::read_published_v2(source).map_err(fail)?;
    validate_fork_source(&checkpoint)?;
    let relation = if observed == candidate.bytes {
        "exact-reviewed-candidate"
    } else if observed == expected {
        "exact-reviewed-reference"
    } else {
        "different-published-checkpoint"
    };
    Ok(format!(
        r#"{{"scope":"neutral-reviewed-workload-v1","published_relation":"{relation}","read_only":true}}"#
    ))
}
