//! Restart an authored artificial program from its exact validated prefix.
use crate::{
    authored_reciprocal_checkpoint::{
        AUTHORED_RECIPROCAL_CHECKPOINT_MAX_LEN, AuthoredReciprocalCheckpoint,
        AuthoredReciprocalCheckpointError,
    },
    authored_reciprocal_prefix::{ReciprocalPrefixError, validate_reciprocal_continuation_prefix},
    authored_reciprocal_program::{AuthoredReciprocalProgram, AuthoredReciprocalProgramError},
    authored_reciprocal_runner::{
        AuthoredReciprocalFrame, AuthoredReciprocalRunError, run_authored_reciprocal_chunk,
    },
    checkpoint_file::{CheckpointFileError, read_bounded_regular, write_new_record},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
};
use std::path::Path;

#[derive(Debug)]
pub enum AuthoredReciprocalRestartError {
    InitialFrontier,
    Split,
    SourceMismatch,
    StateMismatch,
    Prefix(ReciprocalPrefixError),
    Program(AuthoredReciprocalProgramError),
    Run(AuthoredReciprocalRunError),
    Envelope(AuthoredReciprocalCheckpointError),
    File(CheckpointFileError),
}
use AuthoredReciprocalRestartError as Error;

/// Evaluate all phases before publishing an interior checkpoint at a new path.
pub fn save_authored_reciprocal(
    mut initial: ChestWallReciprocalPair,
    source: &[u8],
    completed: usize,
    path: &Path,
) -> Result<Vec<AuthoredReciprocalFrame>, AuthoredReciprocalRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let program = AuthoredReciprocalProgram::parse(source).map_err(Error::Program)?;
    let count = program.steps().len();
    if completed == 0 || completed >= count {
        return Err(Error::Split);
    }
    let prefix =
        run_authored_reciprocal_chunk(&mut initial, &program, 0..completed).map_err(Error::Run)?;
    let mut future = initial;
    run_authored_reciprocal_chunk(&mut future, &program, completed..count).map_err(Error::Run)?;
    let record =
        AuthoredReciprocalCheckpoint::new(source, completed, &initial).map_err(Error::Envelope)?;
    write_new_record(path, &record.encode()).map_err(Error::File)?;
    Ok(prefix)
}

/// Verify exact source and actual checkpoint state, then run only the suffix
/// from the restored state. The original file is never modified.
pub fn resume_authored_reciprocal(
    mut initial: ChestWallReciprocalPair,
    source: &[u8],
    path: &Path,
) -> Result<Vec<AuthoredReciprocalFrame>, AuthoredReciprocalRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let program = AuthoredReciprocalProgram::parse(source).map_err(Error::Program)?;
    let raw =
        read_bounded_regular(path, AUTHORED_RECIPROCAL_CHECKPOINT_MAX_LEN).map_err(Error::File)?;
    let record = AuthoredReciprocalCheckpoint::decode(&raw).map_err(Error::Envelope)?;
    if record.source() != source {
        return Err(Error::SourceMismatch);
    }
    let count = program.steps().len();
    let completed = record.completed();
    if completed == 0 || completed >= count {
        return Err(Error::Split);
    }
    run_authored_reciprocal_chunk(&mut initial, &program, 0..completed).map_err(Error::Run)?;
    let mut loaded = record.model();
    if initial.encode_checkpoint() != loaded.encode_checkpoint() {
        return Err(Error::StateMismatch);
    }
    run_authored_reciprocal_chunk(&mut loaded, &program, completed..count).map_err(Error::Run)
}

/// Evaluate only the alternate future, once the executed prefix and actual
/// saved state have been independently verified. Never rewrite the file.
pub fn branch_authored_reciprocal(
    mut initial: ChestWallReciprocalPair,
    alternate: &[u8],
    path: &Path,
) -> Result<Vec<AuthoredReciprocalFrame>, AuthoredReciprocalRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let raw =
        read_bounded_regular(path, AUTHORED_RECIPROCAL_CHECKPOINT_MAX_LEN).map_err(Error::File)?;
    let record = AuthoredReciprocalCheckpoint::decode(&raw).map_err(Error::Envelope)?;
    let completed = record.completed();
    let alternate = validate_reciprocal_continuation_prefix(record.source(), alternate, completed)
        .map_err(Error::Prefix)?;
    let original = AuthoredReciprocalProgram::parse(record.source()).map_err(Error::Program)?;
    run_authored_reciprocal_chunk(&mut initial, &original, 0..completed).map_err(Error::Run)?;
    let mut loaded = record.model();
    if initial.encode_checkpoint() != loaded.encode_checkpoint() {
        return Err(Error::StateMismatch);
    }
    run_authored_reciprocal_chunk(&mut loaded, &alternate, completed..alternate.steps().len())
        .map_err(Error::Run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_mechanics::ChestWallMechanics, closed_compliant_pair::ClosedCompliantPair,
    };
    use std::{fs, path::PathBuf};
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn model(total_a: f64) -> ChestWallReciprocalPair {
        ChestWallReciprocalPair::new(
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap(),
            ClosedCompliantPair::new(total_a, 100.0, 1.0, 1.0, 0.5).unwrap(),
            100.0,
        )
        .unwrap()
    }
    const INPUT: &[u8] = concat!(
        "p01-reciprocal-program-v1\n",
        "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
        "1000\t1\t0\t0\t0\n250\t1\t0\t0\t2\n"
    )
    .as_bytes();

    #[test]
    fn the_same_clock_and_source_do_not_authorize_another_model_state() {
        let scratch = Scratch(std::env::temp_dir().join(format!(
            "simumonde-reciprocal-file-prefix-{}",
            std::process::id()
        )));
        fs::create_dir(&scratch.0).unwrap();
        let file = scratch.0.join("other-origin.bin");
        save_authored_reciprocal(model(101.0), INPUT, 1, &file).unwrap();
        let original = fs::read(&file).unwrap();
        assert!(matches!(
            resume_authored_reciprocal(model(100.0), INPUT, &file),
            Err(Error::StateMismatch)
        ));
        assert_eq!(fs::read(&file).unwrap(), original);
        assert!(resume_authored_reciprocal(model(101.0), INPUT, &file).is_ok());
    }
    #[test]
    fn branching_preserves_the_original_resume_and_only_uses_the_future() {
        let scratch = Scratch(std::env::temp_dir().join(format!(
            "simumonde-reciprocal-branch-lib-{}",
            std::process::id()
        )));
        fs::create_dir(&scratch.0).unwrap();
        let file = scratch.0.join("original.bin");
        let initial = model(100.0);
        let prefix = save_authored_reciprocal(initial, INPUT, 1, &file).unwrap();
        let content = fs::read(&file).unwrap();
        let alternate = std::str::from_utf8(INPUT)
            .unwrap()
            .replace("250\t1\t0\t0\t2", "500\t0\t0\t0\t3");
        let mut observed = prefix;
        observed.extend(branch_authored_reciprocal(initial, alternate.as_bytes(), &file).unwrap());
        let p = AuthoredReciprocalProgram::parse(alternate.as_bytes()).unwrap();
        let mut from_zero = initial;
        let baseline =
            crate::authored_reciprocal_runner::run_authored_reciprocal(&mut from_zero, &p).unwrap();
        assert_eq!(observed, baseline);
        assert!(matches!(
            resume_authored_reciprocal(initial, alternate.as_bytes(), &file),
            Err(Error::SourceMismatch)
        ));
        assert!(matches!(
            branch_authored_reciprocal(model(101.0), alternate.as_bytes(), &file),
            Err(Error::StateMismatch)
        ));
        let bad = alternate.replace("500\t0\t0\t0\t3", "500\t0\t0\t1000\t0");
        assert!(matches!(
            branch_authored_reciprocal(initial, bad.as_bytes(), &file),
            Err(Error::Run(_))
        ));
        assert_eq!(fs::read(&file).unwrap(), content);
    }
}
