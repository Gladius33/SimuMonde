//! Exact authored-source restart of the bounded fictional inert trial.
//! Magic and little-endian lengths, original TSV, exact nested model.
//! This consistency record does not sign or authenticate the source.

use crate::{
    authored_program::MAX_AUTHORED_PROGRAM_BYTES,
    authored_reciprocal_inert::{
        AuthoredReciprocalInertError, AuthoredReciprocalInertFrame,
        run_authored_reciprocal_inert_chunk,
    },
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

/// Continue from the exact verified model record; never rewrite the saved file.
pub fn resume_authored_reciprocal_inert(
    mut initial: ReciprocalInertTrial,
    source: &[u8],
    path: &Path,
) -> Result<Vec<AuthoredReciprocalInertFrame>, AuthoredReciprocalInertRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let program = AuthoredReciprocalProgram::parse(source).map_err(Error::Program)?;
    let raw = read_bounded_regular(path, MAX_RECORD).map_err(Error::File)?;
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
    if &raw[HEADER..HEADER + length] != source {
        return Err(Error::SourceMismatch);
    }
    let completed = usize::from(u16::from_le_bytes(
        raw[12..14].try_into().map_err(|_| Error::Format)?,
    ));
    let expected_ms = prefix_time(&program, completed)?;
    let mut loaded =
        ReciprocalInertTrial::decode_checkpoint(&raw[HEADER + length..]).map_err(Error::Model)?;
    if loaded.elapsed_ms() != expected_ms {
        return Err(Error::FrontierMismatch);
    }
    run_authored_reciprocal_inert_chunk(&mut initial, &program, 0..completed)
        .map_err(Error::Run)?;
    if initial.encode_checkpoint() != loaded.encode_checkpoint() {
        return Err(Error::StateMismatch);
    }
    run_authored_reciprocal_inert_chunk(&mut loaded, &program, completed..program.steps().len())
        .map_err(Error::Run)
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
}
