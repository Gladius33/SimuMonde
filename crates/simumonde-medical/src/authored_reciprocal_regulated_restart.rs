//! Exact file-backed restart of a bounded fictional regulated program.

use crate::{
    authored_reciprocal_program::{AuthoredReciprocalProgram, AuthoredReciprocalProgramError},
    authored_reciprocal_regulated::{
        RegulatedReciprocalError, RegulatedReciprocalFrame, run_regulated_reciprocal_chunk,
    },
    authored_reciprocal_regulated_checkpoint::{
        REGULATED_RECIPROCAL_CHECKPOINT_MAX_LEN, RegulatedReciprocalCheckpoint,
        RegulatedReciprocalCheckpointError,
    },
    checkpoint_file::{CheckpointFileError, read_bounded_regular, write_new_record},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    reciprocal_volume_gate::{GateState, ReciprocalVolumeGate},
};
use std::path::Path;

#[derive(Debug)]
pub enum RegulatedReciprocalRestartError {
    InitialFrontier,
    Split,
    SourceMismatch,
    GateMismatch,
    StateMismatch,
    Program(AuthoredReciprocalProgramError),
    Run(RegulatedReciprocalError),
    Envelope(RegulatedReciprocalCheckpointError),
    File(CheckpointFileError),
}
use RegulatedReciprocalRestartError as Error;

/// Publish a proper-prefix checkpoint only if the entire program runs.
pub fn save_regulated_reciprocal(
    mut initial: ChestWallReciprocalPair,
    gate: ReciprocalVolumeGate,
    source: &[u8],
    completed: usize,
    path: &Path,
) -> Result<Vec<RegulatedReciprocalFrame>, RegulatedReciprocalRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let program = AuthoredReciprocalProgram::parse(source).map_err(Error::Program)?;
    let count = program.steps().len();
    if completed == 0 || completed >= count {
        return Err(Error::Split);
    }
    let mut state = GateState::Idle;
    let prefix =
        run_regulated_reciprocal_chunk(&mut initial, &mut state, gate, &program, 0..completed)
            .map_err(Error::Run)?;
    let (mut future, mut future_state) = (initial, state);
    run_regulated_reciprocal_chunk(
        &mut future,
        &mut future_state,
        gate,
        &program,
        completed..count,
    )
    .map_err(Error::Run)?;
    let record = RegulatedReciprocalCheckpoint::new(source, completed, &initial, gate, state)
        .map_err(Error::Envelope)?;
    write_new_record(path, &record.encode()).map_err(Error::File)?;
    Ok(prefix)
}

/// Verify the original prefix, including the gate memory, and then continue
/// from the loaded states. The checkpoint is never rewritten or authenticated.
pub fn resume_regulated_reciprocal(
    mut initial: ChestWallReciprocalPair,
    gate: ReciprocalVolumeGate,
    source: &[u8],
    path: &Path,
) -> Result<Vec<RegulatedReciprocalFrame>, RegulatedReciprocalRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let program = AuthoredReciprocalProgram::parse(source).map_err(Error::Program)?;
    let raw =
        read_bounded_regular(path, REGULATED_RECIPROCAL_CHECKPOINT_MAX_LEN).map_err(Error::File)?;
    let record = RegulatedReciprocalCheckpoint::decode(&raw).map_err(Error::Envelope)?;
    if record.source() != source {
        return Err(Error::SourceMismatch);
    }
    if record.gate().parameters().map(f64::to_bits) != gate.parameters().map(f64::to_bits) {
        return Err(Error::GateMismatch);
    }
    let completed = record.completed();
    let count = program.steps().len();
    if completed == 0 || completed >= count {
        return Err(Error::Split);
    }
    let mut expected_state = GateState::Idle;
    run_regulated_reciprocal_chunk(
        &mut initial,
        &mut expected_state,
        gate,
        &program,
        0..completed,
    )
    .map_err(Error::Run)?;
    let mut loaded = record.model();
    let mut loaded_state = record.state();
    if expected_state != loaded_state || initial.encode_checkpoint() != loaded.encode_checkpoint() {
        return Err(Error::StateMismatch);
    }
    run_regulated_reciprocal_chunk(
        &mut loaded,
        &mut loaded_state,
        record.gate(),
        &program,
        completed..count,
    )
    .map_err(Error::Run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_mechanics::ChestWallMechanics, closed_compliant_pair::ClosedCompliantPair,
    };
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let name = format!(
                "simumonde-gated-restart-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let folder = std::env::temp_dir().join(name);
            fs::create_dir(&folder).unwrap();
            Self(folder)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn initial(a: f64) -> ChestWallReciprocalPair {
        ChestWallReciprocalPair::new(
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap(),
            ClosedCompliantPair::new(a, 100.0, 1.0, 1.0, core::f64::consts::LN_2 / 2.0).unwrap(),
            100.0,
        )
        .unwrap()
    }
    const SOURCE: &[u8] = concat!(
        "p01-reciprocal-program-v1\n",
        "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
        "1000\t1\t0\t0\t0\n1000\t1\t0\t0\t0\n1000\t1\t0\t0\t0\n1000\t1\t0\t0\t0\n",
    )
    .as_bytes();

    #[test]
    fn exact_restart_keeps_hysteresis_memory_and_refuses_altered_inputs() {
        let home = Scratch::new();
        let path = home.0.join("state");
        let (m, gate) = (
            initial(100.0),
            ReciprocalVolumeGate::new(0.24, 0.55, 0.9).unwrap(),
        );
        let mut out = save_regulated_reciprocal(m, gate, SOURCE, 2, &path).unwrap();
        assert_eq!(out[1].gate_after, GateState::Engaged);
        let saved = fs::read(&path).unwrap();
        let after = resume_regulated_reciprocal(m, gate, SOURCE, &path).unwrap();
        assert_eq!(after[0].gate_before, GateState::Engaged);
        out.extend(after);
        let (mut clean, mut state) = (m, GateState::Idle);
        let program = AuthoredReciprocalProgram::parse(SOURCE).unwrap();
        assert_eq!(
            out,
            crate::authored_reciprocal_regulated::run_regulated_reciprocal(
                &mut clean, &mut state, gate, &program
            )
            .unwrap()
        );
        assert!(matches!(
            save_regulated_reciprocal(m, gate, SOURCE, 3, &path),
            Err(Error::File(_))
        ));
        let other_gate =
            ReciprocalVolumeGate::new(0.24, 0.55, f64::from_bits(0.9_f64.to_bits() + 1)).unwrap();
        assert!(matches!(
            resume_regulated_reciprocal(m, other_gate, SOURCE, &path),
            Err(Error::GateMismatch)
        ));
        assert!(matches!(
            resume_regulated_reciprocal(m, gate, &SOURCE[..SOURCE.len() - 1], &path),
            Err(Error::SourceMismatch)
        ));
        assert!(matches!(
            resume_regulated_reciprocal(initial(101.0), gate, SOURCE, &path),
            Err(Error::StateMismatch)
        ));
        assert_eq!(fs::read(&path).unwrap(), saved);

        let record = RegulatedReciprocalCheckpoint::decode(&saved).unwrap();
        let wrong =
            RegulatedReciprocalCheckpoint::new(SOURCE, 2, &record.model(), gate, GateState::Idle)
                .unwrap();
        let bad = home.0.join("wrong-memory");
        fs::write(&bad, wrong.encode()).unwrap();
        assert!(matches!(
            resume_regulated_reciprocal(m, gate, SOURCE, &bad),
            Err(Error::StateMismatch)
        ));
    }

    #[test]
    fn rejects_late_failure_without_writing_a_checkpoint() {
        let home = Scratch::new();
        let path = home.0.join("not-created");
        let gate = ReciprocalVolumeGate::new(0.24, 0.55, 0.9).unwrap();
        let mut source = SOURCE.to_vec();
        source.extend_from_slice(b"1000\t1\t0\t-1000\t0\n");
        assert!(matches!(
            save_regulated_reciprocal(initial(100.0), gate, &source, 2, &path),
            Err(Error::Run(RegulatedReciprocalError::Phase { index: 4, .. }))
        ));
        assert!(!path.exists());
    }
}
