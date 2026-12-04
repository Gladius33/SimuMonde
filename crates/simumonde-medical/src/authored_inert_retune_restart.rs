//! Exact restart of a fictional trial with one authored coefficient change.
//! Equality binds the authored inputs; the record is not authentication.
use crate::{
    authored_inert_retune::{
        AuthoredAirRetune, AuthoredInertRetuneError, run_authored_inert_retune_chunk,
    },
    authored_program::MAX_AUTHORED_PROGRAM_BYTES,
    authored_reciprocal_inert::AuthoredReciprocalInertFrame,
    authored_reciprocal_program::{AuthoredReciprocalProgram, AuthoredReciprocalProgramError},
    checkpoint_file::{CheckpointFileError, read_bounded_regular, write_new_record},
    reciprocal_inert_checkpoint::{
        RECIPROCAL_INERT_CHECKPOINT_LEN, ReciprocalInertCheckpointError,
    },
    reciprocal_inert_trial::ReciprocalInertTrial,
};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMARTV01";
const HEADER: usize = 56;
const MAX_RECORD: usize = HEADER + MAX_AUTHORED_PROGRAM_BYTES + RECIPROCAL_INERT_CHECKPOINT_LEN;

#[derive(Debug)]
pub enum AuthoredInertRetuneRestartError {
    InitialFrontier,
    Split,
    Boundary,
    Format,
    SourceMismatch,
    UpdateMismatch,
    FrontierMismatch,
    StateMismatch,
    Program(AuthoredReciprocalProgramError),
    Run(AuthoredInertRetuneError),
    Model(ReciprocalInertCheckpointError),
    File(CheckpointFileError),
}
use AuthoredInertRetuneRestartError as Error;

fn prefix_time(
    program: &AuthoredReciprocalProgram,
    update: AuthoredAirRetune,
    completed: usize,
) -> Result<u64, Error> {
    let count = program.steps().len();
    if completed == 0 || completed >= count {
        return Err(Error::Split);
    }
    if update.after_phases == 0 || update.after_phases >= count {
        return Err(Error::Boundary);
    }
    program.steps()[..completed]
        .iter()
        .try_fold(0_u64, |time, phase| {
            time.checked_add(phase.duration.as_millis())
                .ok_or(Error::FrontierMismatch)
        })
}

fn update_bytes(update: AuthoredAirRetune) -> Result<[u8; 42], Error> {
    let mut result = [0; 42];
    let ordinal = u16::try_from(update.after_phases).map_err(|_| Error::Boundary)?;
    result[..2].copy_from_slice(&ordinal.to_le_bytes());
    let [r0, r1] = update.resistance;
    let [c0, c1] = update.compliance;
    for (field, word) in
        result[2..]
            .chunks_exact_mut(8)
            .zip([r0, r1, c0, c1, update.wall_compliance])
    {
        field.copy_from_slice(&word.to_bits().to_le_bytes());
    }
    Ok(result)
}

/// Save only after the actual future, including any pending event, succeeds.
pub fn save_authored_inert_retune(
    mut initial: ReciprocalInertTrial,
    source: &[u8],
    update: AuthoredAirRetune,
    completed: usize,
    path: &Path,
) -> Result<Vec<AuthoredReciprocalInertFrame>, Error> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let program = AuthoredReciprocalProgram::parse(source).map_err(Error::Program)?;
    let expected_ms = prefix_time(&program, update, completed)?;
    let prefix = run_authored_inert_retune_chunk(&mut initial, &program, update, 0..completed)
        .map_err(Error::Run)?;
    if initial.elapsed_ms() != expected_ms {
        return Err(Error::FrontierMismatch);
    }
    let mut future = initial;
    run_authored_inert_retune_chunk(
        &mut future,
        &program,
        update,
        completed..program.steps().len(),
    )
    .map_err(Error::Run)?;
    let length = u32::try_from(source.len()).map_err(|_| Error::Format)?;
    let completed = u16::try_from(completed).map_err(|_| Error::Split)?;
    let mut raw = Vec::with_capacity(HEADER + source.len() + RECIPROCAL_INERT_CHECKPOINT_LEN);
    raw.extend_from_slice(MAGIC);
    raw.extend_from_slice(&update_bytes(update)?);
    raw.extend_from_slice(&length.to_le_bytes());
    raw.extend_from_slice(&completed.to_le_bytes());
    raw.extend_from_slice(source);
    raw.extend_from_slice(&initial.encode_checkpoint());
    write_new_record(path, &raw).map_err(Error::File)?;
    Ok(prefix)
}

/// Restore the exact replayed frontier. An event precisely at the split
/// applies before the first resumed phase, not in the saved prefix.
pub fn resume_authored_inert_retune(
    mut initial: ReciprocalInertTrial,
    source: &[u8],
    update: AuthoredAirRetune,
    path: &Path,
) -> Result<Vec<AuthoredReciprocalInertFrame>, Error> {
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
        raw[50..54].try_into().map_err(|_| Error::Format)?,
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
    if raw[8..50] != update_bytes(update)? {
        return Err(Error::UpdateMismatch);
    }
    let completed = usize::from(u16::from_le_bytes(
        raw[54..56].try_into().map_err(|_| Error::Format)?,
    ));
    let expected_ms = prefix_time(&program, update, completed)?;
    let mut loaded =
        ReciprocalInertTrial::decode_checkpoint(&raw[HEADER + length..]).map_err(Error::Model)?;
    if loaded.elapsed_ms() != expected_ms {
        return Err(Error::FrontierMismatch);
    }
    run_authored_inert_retune_chunk(&mut initial, &program, update, 0..completed)
        .map_err(Error::Run)?;
    if initial.encode_checkpoint() != loaded.encode_checkpoint() {
        return Err(Error::StateMismatch);
    }
    run_authored_inert_retune_chunk(
        &mut loaded,
        &program,
        update,
        completed..program.steps().len(),
    )
    .map_err(Error::Run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_inert_retune::run_authored_inert_retune,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    };
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    const SOURCE: &[u8] = concat!(
        "p01-reciprocal-program-v1\n",
        "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
        "1000\t0\t0\t0\t1\n1000\t1\t0\t0\t0\n800\t0.4\t0\t0\t0.3\n700\t0.2\t0\t0\t0.2\n",
    )
    .as_bytes();
    const UPDATE: AuthoredAirRetune = AuthoredAirRetune {
        after_phases: 2,
        resistance: [2.0, 1.0],
        compliance: [1.0; 2],
        wall_compliance: 2.0,
    };
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "simumonde-retune-restart-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn exact_replay_before_on_and_after_event() {
        let directory = Directory::new();
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        let program = AuthoredReciprocalProgram::parse(SOURCE).unwrap();
        let mut continuous = initial;
        let whole = run_authored_inert_retune(&mut continuous, &program, UPDATE).unwrap();
        for split in [1, 2, 3] {
            let path = directory.0.join(split.to_string());
            let mut stitched =
                save_authored_inert_retune(initial, SOURCE, UPDATE, split, &path).unwrap();
            let saved = fs::read(&path).unwrap();
            stitched.extend(resume_authored_inert_retune(initial, SOURCE, UPDATE, &path).unwrap());
            assert_eq!(whole, stitched);
            assert_eq!(saved, fs::read(&path).unwrap());
        }
    }

    #[test]
    fn wrong_inputs_or_exact_clock_wrong_model_fail() {
        let directory = Directory::new();
        let path = directory.0.join("saved");
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        save_authored_inert_retune(initial, SOURCE, UPDATE, 3, &path).unwrap();
        let original = fs::read(&path).unwrap();
        assert!(matches!(
            resume_authored_inert_retune(
                initial,
                SOURCE,
                AuthoredAirRetune {
                    wall_compliance: f64::from_bits(2.0_f64.to_bits() + 1),
                    ..UPDATE
                },
                &path
            ),
            Err(Error::UpdateMismatch)
        ));
        assert!(matches!(
            resume_authored_inert_retune(
                initial,
                SOURCE,
                AuthoredAirRetune {
                    after_phases: 1,
                    ..UPDATE
                },
                &path
            ),
            Err(Error::UpdateMismatch)
        ));
        let changed = std::str::from_utf8(SOURCE).unwrap().replace("0.4", "0.40");
        assert!(matches!(
            resume_authored_inert_retune(initial, changed.as_bytes(), UPDATE, &path),
            Err(Error::SourceMismatch)
        ));
        let program = AuthoredReciprocalProgram::parse(SOURCE).unwrap();
        let mut ordinary = initial;
        crate::authored_reciprocal_inert::run_authored_reciprocal_inert_chunk(
            &mut ordinary,
            &program,
            0..3,
        )
        .unwrap();
        let mut substituted = original;
        substituted[HEADER + SOURCE.len()..].copy_from_slice(&ordinary.encode_checkpoint());
        fs::write(&path, substituted).unwrap();
        assert!(matches!(
            resume_authored_inert_retune(initial, SOURCE, UPDATE, &path),
            Err(Error::StateMismatch)
        ));
    }

    #[test]
    fn invalid_pending_event_never_writes_and_no_clobber() {
        let directory = Directory::new();
        let path = directory.0.join("saved");
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        assert!(matches!(
            save_authored_inert_retune(
                initial,
                SOURCE,
                AuthoredAirRetune {
                    wall_compliance: 0.0,
                    ..UPDATE
                },
                1,
                &path
            ),
            Err(Error::Run(_))
        ));
        assert!(!path.exists());
        fs::write(&path, b"old").unwrap();
        assert!(matches!(
            save_authored_inert_retune(initial, SOURCE, UPDATE, 1, &path),
            Err(Error::File(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), b"old");
    }
}
