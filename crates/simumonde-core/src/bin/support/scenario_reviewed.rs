//! A typed sandbox for reviewing a potential neutral workload branch.
use super::{
    command_checkpoint, fail, guarded_error, parse_workload, read_workload, stage_workload,
    validate_fork_source,
};
use simumonde_core::command_checkpoint::{
    CheckpointChange, CheckpointWriter, CommandCheckpoint, CommandSession, ExactReplacement,
};
use simumonde_core::reviewed_workload_frame::Frame;
use std::fmt::Write as _;
use std::path::Path;

pub(super) const USAGE: &str = "\n       simumonde-scenario prepare-workload-candidate <checkpoint> <workload-file> <new-candidate>\n       simumonde-scenario verify-workload-candidate <reference-checkpoint> <workload-file> <candidate>\n       simumonde-scenario publish-reviewed-workload <checkpoint> <reference-checkpoint> <workload-file> <candidate> <new-branch>\n       simumonde-scenario commit-reviewed-workload <checkpoint> <reference-checkpoint> <workload-file> <candidate>\n       simumonde-scenario retry-reviewed-workload <checkpoint> <reference-checkpoint> <workload-file> <candidate>\n       simumonde-scenario inspect-reviewed-workload <checkpoint> <reference-checkpoint> <workload-file> <candidate>\n       simumonde-scenario export-reviewed-workload-bundle <checkpoint> <workload-file> <new-bundle>\n       simumonde-scenario verify-reviewed-workload-bundle <bundle>\n       simumonde-scenario commit-reviewed-workload-bundle <checkpoint> <bundle>\n       simumonde-scenario retry-reviewed-workload-bundle <checkpoint> <bundle>\n       simumonde-scenario inspect-reviewed-workload-bundle <checkpoint> <bundle>";

struct Candidate {
    bytes: Vec<u8>,
    checkpoint: CommandCheckpoint,
    source_state: String,
    predicted_state: String,
    workload: String,
}

fn produce(checkpoint: CommandCheckpoint, workload: &Path) -> Result<Candidate, String> {
    produce_rows(checkpoint, &read_workload(workload)?)
}

fn produce_rows(
    mut checkpoint: CommandCheckpoint,
    rows: &[(String, u16)],
) -> Result<Candidate, String> {
    let source_state = validate_fork_source(&checkpoint)?;
    let staged = stage_workload(&mut checkpoint, rows)?;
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
    commit_checked(source, &expected, candidate)
}

fn commit_checked(source: &Path, expected: &[u8], candidate: Candidate) -> Result<String, String> {
    let mut writer = CheckpointWriter::acquire(source).map_err(fail)?;
    writer
        .update_if_bytes_match(expected, |checkpoint| {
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
    inspect_checked(source, &expected, candidate)
}

fn inspect_checked(source: &Path, expected: &[u8], candidate: Candidate) -> Result<String, String> {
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

fn canonical_workload(rows: &[(String, u16)]) -> Result<String, String> {
    let mut result = String::new();
    for (key, elapsed) in rows {
        writeln!(result, "{key}\t{elapsed}").map_err(fail)?;
    }
    Ok(result)
}

pub(super) fn export_bundle(
    source: &Path,
    workload: &Path,
    target: &Path,
) -> Result<String, String> {
    let (reference, checkpoint) = command_checkpoint::read_published_v2(source).map_err(fail)?;
    let rows = read_workload(workload)?;
    let candidate = produce_rows(checkpoint, &rows)?;
    let canonical = canonical_workload(&rows)?;
    let frame = Frame {
        reference: &reference,
        workload: canonical.as_bytes(),
        candidate: &candidate.bytes,
    }
    .encode()
    .ok_or("reviewed bundle exceeds the native frame limits")?;
    CommandSession::create_published(target, frame).map_err(fail)?;
    Ok(format!(
        r#"{{"scope":"neutral-reviewed-bundle-v1","bundle_created":true,"intervals":{}}}"#,
        rows.len()
    ))
}

struct CheckedBundle {
    reference: Vec<u8>,
    candidate: Candidate,
    intervals: usize,
}

fn open_bundle(bundle: &Path) -> Result<CheckedBundle, String> {
    let (_, outer) = command_checkpoint::read_published_v2(bundle).map_err(fail)?;
    if !outer.receipts.is_empty() {
        return Err("reviewed bundle must not carry outer receipts".into());
    }
    let frame = Frame::decode(&outer.state).ok_or("invalid reviewed bundle frame")?;
    let rows = parse_workload(frame.workload)?;
    if canonical_workload(&rows)?.as_bytes() != frame.workload {
        return Err("reviewed bundle workload is not canonical".into());
    }
    let original = command_checkpoint::decode_v2(frame.reference).map_err(fail)?;
    let candidate = produce_rows(original, &rows)?;
    if candidate.bytes != frame.candidate {
        return Err("bundled candidate differs from the regenerated workload".into());
    }
    Ok(CheckedBundle {
        reference: frame.reference.to_vec(),
        candidate,
        intervals: rows.len(),
    })
}

pub(super) fn verify_bundle(bundle: &Path) -> Result<String, String> {
    let checked = open_bundle(bundle)?;
    Ok(format!(
        r#"{{"scope":"neutral-reviewed-bundle-v1","candidate_exact":true,"intervals":{},"execution_authorized":false,"reference_bytes":{},"candidate_bytes":{}}}"#,
        checked.intervals,
        checked.reference.len(),
        checked.candidate.bytes.len()
    ))
}

pub(super) fn commit_bundle(source: &Path, bundle: &Path) -> Result<String, String> {
    let checked = open_bundle(bundle)?;
    commit_checked(source, &checked.reference, checked.candidate)
}

pub(super) fn inspect_bundle(source: &Path, bundle: &Path) -> Result<String, String> {
    let checked = open_bundle(bundle)?;
    inspect_checked(source, &checked.reference, checked.candidate)
}

pub(super) fn retry_bundle(source: &Path, bundle: &Path) -> Result<String, String> {
    let checked = open_bundle(bundle)?;
    retry_checked(source, &checked.reference, &checked.candidate)
}

fn retry_checked(source: &Path, expected: &[u8], candidate: &Candidate) -> Result<String, String> {
    let mut writer = CheckpointWriter::acquire(source).map_err(fail)?;
    let result = writer
        .replace_exact_or_confirm(expected, &candidate.checkpoint)
        .map_err(fail)?;
    let outcome = match result {
        ExactReplacement::Published => "published",
        ExactReplacement::AlreadyExact => "already-exact",
    };
    Ok(format!(
        r#"{{"scope":"neutral-reviewed-workload-retry-v1","outcome":"{outcome}","workload":{}}}"#,
        candidate.workload,
    ))
}

pub(super) fn retry(
    source: &Path,
    reference: &Path,
    workload: &Path,
    candidate_path: &Path,
) -> Result<String, String> {
    let (expected, original) = command_checkpoint::read_published_v2(reference).map_err(fail)?;
    let candidate = checked_candidate(original, workload, candidate_path)?;
    retry_checked(source, &expected, &candidate)
}
