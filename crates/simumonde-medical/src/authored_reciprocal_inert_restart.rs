//! Exact authored-source restart of the bounded fictional inert trial.
//! Magic and little-endian lengths, original TSV, exact nested model.
//! This consistency record does not sign or authenticate the source.

use crate::{
    authored_program::MAX_AUTHORED_PROGRAM_BYTES,
    authored_reciprocal_inert::{
        AuthoredReciprocalInertError, AuthoredReciprocalInertFrame,
        run_authored_reciprocal_inert_chunk,
    },
    authored_reciprocal_prefix::{ReciprocalPrefixError, validate_reciprocal_continuation_prefix},
    authored_reciprocal_program::{AuthoredReciprocalProgram, AuthoredReciprocalProgramError},
    checkpoint_file::{CheckpointFileError, read_bounded_regular, write_new_record},
    reciprocal_inert_checkpoint::{
        RECIPROCAL_INERT_CHECKPOINT_LEN, ReciprocalInertCheckpointError,
    },
    reciprocal_inert_trial::ReciprocalInertTrial,
};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMARIV01";
const HEADER: usize = 14;
const MAX_RECORD: usize = HEADER + MAX_AUTHORED_PROGRAM_BYTES + RECIPROCAL_INERT_CHECKPOINT_LEN;

#[derive(Debug)]
pub enum AuthoredReciprocalInertRestartError {
    InitialFrontier,
    Split,
    Format,
    SourceMismatch,
    FrontierMismatch,
    StateMismatch,
    Program(AuthoredReciprocalProgramError),
    Prefix(ReciprocalPrefixError),
    Run(AuthoredReciprocalInertError),
    Model(ReciprocalInertCheckpointError),
    File(CheckpointFileError),
}
use AuthoredReciprocalInertRestartError as Error;

fn prefix_time(program: &AuthoredReciprocalProgram, completed: usize) -> Result<u64, Error> {
    if completed == 0 || completed >= program.steps().len() {
        return Err(Error::Split);
    }
    program.steps()[..completed]
        .iter()
        .try_fold(0_u64, |t, phase| {
            t.checked_add(phase.duration.as_millis())
                .ok_or(Error::FrontierMismatch)
        })
}

/// Save a proper interior boundary only after the remaining phases also run.
pub fn save_authored_reciprocal_inert(
    mut initial: ReciprocalInertTrial,
    source: &[u8],
    completed: usize,
    path: &Path,
) -> Result<Vec<AuthoredReciprocalInertFrame>, AuthoredReciprocalInertRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let program = AuthoredReciprocalProgram::parse(source).map_err(Error::Program)?;
    let expected_ms = prefix_time(&program, completed)?;
    let prefix = run_authored_reciprocal_inert_chunk(&mut initial, &program, 0..completed)
        .map_err(Error::Run)?;
    if initial.elapsed_ms() != expected_ms {
        return Err(Error::FrontierMismatch);
    }
    let mut future = initial;
    run_authored_reciprocal_inert_chunk(&mut future, &program, completed..program.steps().len())
        .map_err(Error::Run)?;
    let length = u32::try_from(source.len()).map_err(|_| Error::Format)?;
    let completed = u16::try_from(completed).map_err(|_| Error::Split)?;
    let mut raw = Vec::with_capacity(HEADER + source.len() + RECIPROCAL_INERT_CHECKPOINT_LEN);
    raw.extend_from_slice(MAGIC);
    raw.extend_from_slice(&length.to_le_bytes());
    raw.extend_from_slice(&completed.to_le_bytes());
    raw.extend_from_slice(source);
    raw.extend_from_slice(&initial.encode_checkpoint());
    write_new_record(path, &raw).map_err(Error::File)?;
    Ok(prefix)
}

struct SavedInertTrial<'a> {
    source: &'a [u8],
    completed: usize,
    model: &'a [u8],
}

fn decode_saved(raw: &[u8]) -> Result<SavedInertTrial<'_>, Error> {
    if raw.len() < HEADER + RECIPROCAL_INERT_CHECKPOINT_LEN
        || raw.len() > MAX_RECORD
        || &raw[..8] != MAGIC
    {
        return Err(Error::Format);
    }
    let length = usize::try_from(u32::from_le_bytes(
        raw[8..12].try_into().map_err(|_| Error::Format)?,
    ))
    .map_err(|_| Error::Format)?;
    if length == 0
        || length > MAX_AUTHORED_PROGRAM_BYTES
        || raw.len() != HEADER + length + RECIPROCAL_INERT_CHECKPOINT_LEN
    {
        return Err(Error::Format);
    }
    Ok(SavedInertTrial {
        source: &raw[HEADER..HEADER + length],
        completed: usize::from(u16::from_le_bytes(
            raw[12..14].try_into().map_err(|_| Error::Format)?,
        )),
        model: &raw[HEADER + length..],
    })
}

fn verify_saved(
    mut initial: ReciprocalInertTrial,
    program: &AuthoredReciprocalProgram,
    saved: &SavedInertTrial<'_>,
) -> Result<ReciprocalInertTrial, Error> {
    let expected_ms = prefix_time(program, saved.completed)?;
    let loaded = ReciprocalInertTrial::decode_checkpoint(saved.model).map_err(Error::Model)?;
    if loaded.elapsed_ms() != expected_ms {
        return Err(Error::FrontierMismatch);
    }
    run_authored_reciprocal_inert_chunk(&mut initial, program, 0..saved.completed)
        .map_err(Error::Run)?;
    if initial.encode_checkpoint() != loaded.encode_checkpoint() {
        return Err(Error::StateMismatch);
    }
    Ok(loaded)
}

fn continue_saved(
    mut model: ReciprocalInertTrial,
    program: &AuthoredReciprocalProgram,
    completed: usize,
) -> Result<Vec<AuthoredReciprocalInertFrame>, Error> {
    run_authored_reciprocal_inert_chunk(&mut model, program, completed..program.steps().len())
        .map_err(Error::Run)
}

/// Continue from the exact verified model record; never rewrite the saved file.
pub fn resume_authored_reciprocal_inert(
    initial: ReciprocalInertTrial,
    source: &[u8],
    path: &Path,
) -> Result<Vec<AuthoredReciprocalInertFrame>, AuthoredReciprocalInertRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let program = AuthoredReciprocalProgram::parse(source).map_err(Error::Program)?;
    let raw = read_bounded_regular(path, MAX_RECORD).map_err(Error::File)?;
    let saved = decode_saved(&raw)?;
    if saved.source != source {
        return Err(Error::SourceMismatch);
    }
    let model = verify_saved(initial, &program, &saved)?;
    continue_saved(model, &program, saved.completed)
}

/// Apply a verified alternate future from a private copy of the saved model.
///
/// The authored header and completed rows must match exactly. The source and
/// saved checkpoint are not changed. Consistency does not authenticate data.
pub fn branch_authored_reciprocal_inert(
    initial: ReciprocalInertTrial,
    alternate: &[u8],
    path: &Path,
) -> Result<Vec<AuthoredReciprocalInertFrame>, AuthoredReciprocalInertRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let raw = read_bounded_regular(path, MAX_RECORD).map_err(Error::File)?;
    let saved = decode_saved(&raw)?;
    let alternate =
        validate_reciprocal_continuation_prefix(saved.source, alternate, saved.completed)
            .map_err(Error::Prefix)?;
    let original = AuthoredReciprocalProgram::parse(saved.source).map_err(Error::Program)?;
    let model = verify_saved(initial, &original, &saved)?;
    continue_saved(model, &alternate, saved.completed)
}

/// Baseline suffix followed by alternate suffix from one verified prefix.
pub type AuthoredReciprocalInertBranchFrames = (
    Vec<AuthoredReciprocalInertFrame>,
    Vec<AuthoredReciprocalInertFrame>,
);

/// Run both suffixes from the same verified checkpoint snapshot.
///
/// The full baseline must match the source bound to the checkpoint. The
/// alternate must share the exact completed prefix. A failure in either
/// suffix returns neither trace and never writes to the checkpoint.
pub fn compare_prefix_authored_reciprocal_inert(
    initial: ReciprocalInertTrial,
    baseline: &[u8],
    alternate: &[u8],
    path: &Path,
) -> Result<AuthoredReciprocalInertBranchFrames, AuthoredReciprocalInertRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let raw = read_bounded_regular(path, MAX_RECORD).map_err(Error::File)?;
    let saved = decode_saved(&raw)?;
    if saved.source != baseline {
        return Err(Error::SourceMismatch);
    }
    let alternate =
        validate_reciprocal_continuation_prefix(saved.source, alternate, saved.completed)
            .map_err(Error::Prefix)?;
    let baseline = AuthoredReciprocalProgram::parse(baseline).map_err(Error::Program)?;
    let model = verify_saved(initial, &baseline, &saved)?;
    let original = continue_saved(model, &baseline, saved.completed)?;
    let alternate = continue_saved(model, &alternate, saved.completed)?;
    Ok((original, alternate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_reciprocal_inert::run_authored_reciprocal_inert,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    };
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    const SOURCE: &[u8] = concat!(
        "p01-reciprocal-program-v1\n",
        "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
        "1000\t0\t0\t0\t1\n1000\t1\t0\t0\t0\n800\t0.4\t0\t0\t0.3\n",
    )
    .as_bytes();

    struct Tmp(PathBuf);
    impl Tmp {
        fn create() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "simumonde-inert-restart-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn exact_replay_includes_tracer_at_both_splits_and_no_clobber() {
        let home = Tmp::create();
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        let mut live = initial;
        let program = AuthoredReciprocalProgram::parse(SOURCE).unwrap();
        let full = run_authored_reciprocal_inert(&mut live, &program).unwrap();
        for split in [1, 2] {
            let path = home.0.join(format!("split-{split}"));
            let mut rows = save_authored_reciprocal_inert(initial, SOURCE, split, &path).unwrap();
            let original = fs::read(&path).unwrap();
            assert!(matches!(
                save_authored_reciprocal_inert(initial, SOURCE, split, &path),
                Err(Error::File(_))
            ));
            rows.extend(resume_authored_reciprocal_inert(initial, SOURCE, &path).unwrap());
            assert_eq!(rows, full);
            assert!(matches!(
                resume_authored_reciprocal_inert(initial, &SOURCE[..SOURCE.len() - 1], &path),
                Err(Error::SourceMismatch)
            ));
            assert_eq!(fs::read(&path).unwrap(), original);
            let mut edited = original;
            let at = edited.len() - 8;
            edited[at..].copy_from_slice(&0.0_f64.to_le_bytes());
            assert!(
                ReciprocalInertTrial::decode_checkpoint(&edited[HEADER + SOURCE.len()..]).is_ok()
            );
            let wrong = home.0.join(format!("different-stock-{split}"));
            fs::write(&wrong, &edited).unwrap();
            assert!(matches!(
                resume_authored_reciprocal_inert(initial, SOURCE, &wrong),
                Err(Error::StateMismatch)
            ));
        }
    }

    #[test]
    fn late_invalid_phase_leaves_no_checkpoint() {
        let home = Tmp::create();
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        let path = home.0.join("absent");
        let mut source = SOURCE.to_vec();
        source.extend_from_slice(b"1000\t1\t0\t-1000\t0\n");
        assert!(matches!(
            save_authored_reciprocal_inert(initial, &source, 1, &path),
            Err(Error::Run(_))
        ));
        assert!(!path.exists());
    }

    #[test]
    fn both_causal_futures_match_full_native_runs_without_mutating_the_file() {
        let home = Tmp::create();
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        let path = home.0.join("original.bin");
        let lexical = std::str::from_utf8(SOURCE).unwrap();
        let alternate = lexical.replace("1000\t1\t0\t0\t0", "700\t0.5\t0\t0\t0.2");
        save_authored_reciprocal_inert(initial, SOURCE, 1, &path).unwrap();
        let before = fs::read(&path).unwrap();
        let (original, branch) =
            compare_prefix_authored_reciprocal_inert(initial, SOURCE, alternate.as_bytes(), &path)
                .unwrap();
        assert_eq!(
            original,
            resume_authored_reciprocal_inert(initial, SOURCE, &path).unwrap()
        );
        assert_eq!(
            branch,
            branch_authored_reciprocal_inert(initial, alternate.as_bytes(), &path).unwrap()
        );
        assert_eq!(original[0].start_ms, 1000);
        assert_eq!(branch[0].start_ms, 1000);
        assert_ne!(original[0].end_ms, branch[0].end_ms);
        assert_ne!(original[0].observation, branch[0].observation);
        let mut whole = initial;
        let alternate_program = AuthoredReciprocalProgram::parse(alternate.as_bytes()).unwrap();
        assert_eq!(
            branch,
            run_authored_reciprocal_inert(&mut whole, &alternate_program).unwrap()[1..]
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(matches!(
            compare_prefix_authored_reciprocal_inert(initial, alternate.as_bytes(), SOURCE, &path),
            Err(Error::SourceMismatch)
        ));
    }

    #[test]
    fn altered_common_prefix_or_inconsistent_saved_model_has_no_effect() {
        let home = Tmp::create();
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        let path = home.0.join("state.bin");
        save_authored_reciprocal_inert(initial, SOURCE, 1, &path).unwrap();
        let before = fs::read(&path).unwrap();
        let lexical = std::str::from_utf8(SOURCE).unwrap();
        let spelling = lexical.replacen("1000\t0\t0\t0\t1", "1000\t0.0\t0\t0\t1", 1);
        assert!(matches!(
            branch_authored_reciprocal_inert(initial, spelling.as_bytes(), &path),
            Err(Error::Prefix(ReciprocalPrefixError::PrefixMismatch))
        ));
        assert_eq!(fs::read(&path).unwrap(), before);
        let other = home.0.join("lookalike.bin");
        let altered = lexical.replacen("1000\t0\t0\t0\t1", "1000\t1\t0\t0\t1", 1);
        let mut tampered = before;
        tampered[HEADER..HEADER + SOURCE.len()].copy_from_slice(altered.as_bytes());
        fs::write(&other, &tampered).unwrap();
        assert!(matches!(
            branch_authored_reciprocal_inert(initial, altered.as_bytes(), &other),
            Err(Error::StateMismatch)
        ));
        assert!(matches!(
            compare_prefix_authored_reciprocal_inert(
                initial,
                altered.as_bytes(),
                altered.as_bytes(),
                &other
            ),
            Err(Error::StateMismatch)
        ));
        assert_eq!(fs::read(&other).unwrap(), tampered);
    }
}
