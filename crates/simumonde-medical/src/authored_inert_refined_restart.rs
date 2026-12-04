//! Exact persistence of a bounded artificial adaptive run; not authentication.

use crate::{
    authored_inert_refined_program::{
        InertProgramRefinementPlan, InertRefinedProgramError, run_refined_inert_program_chunk,
    },
    authored_inert_refinement::InertRefinementResult,
    authored_program::MAX_AUTHORED_PROGRAM_BYTES,
    authored_reciprocal_program::{AuthoredReciprocalProgram, AuthoredReciprocalProgramError},
    checkpoint_file::{CheckpointFileError, read_bounded_regular, write_new_record},
    reciprocal_inert_checkpoint::{
        RECIPROCAL_INERT_CHECKPOINT_LEN, ReciprocalInertCheckpointError,
    },
    reciprocal_inert_trial::ReciprocalInertTrial,
};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMARFV01";
const HEADER: usize = 40;
const MAX_RECORD: usize = HEADER + MAX_AUTHORED_PROGRAM_BYTES + RECIPROCAL_INERT_CHECKPOINT_LEN;

#[derive(Debug)]
pub enum InertRefinedRestartError {
    InitialFrontier,
    Split,
    Format,
    SourceMismatch,
    PlanMismatch,
    FrontierMismatch,
    StateMismatch,
    Program(AuthoredReciprocalProgramError),
    Run(InertRefinedProgramError),
    Model(ReciprocalInertCheckpointError),
    File(CheckpointFileError),
}
use InertRefinedRestartError as Error;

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

fn plan_bytes(plan: InertProgramRefinementPlan) -> Result<[u8; 26], Error> {
    let mut result = [0; 26];
    result[..2].copy_from_slice(
        &u16::try_from(plan.max_substeps())
            .map_err(|_| Error::Format)?
            .to_le_bytes(),
    );
    let t = plan.tolerance();
    for (field, word) in result[2..]
        .chunks_exact_mut(8)
        .zip([t.air_l, t.liquid_a_ml, t.tracer_a])
    {
        field.copy_from_slice(&word.to_bits().to_le_bytes());
    }
    Ok(result)
}

/// Save a proper interior boundary only after the remaining phases also run.
pub fn save_refined_authored_inert(
    mut initial: ReciprocalInertTrial,
    source: &[u8],
    plan: InertProgramRefinementPlan,
    completed: usize,
    path: &Path,
) -> Result<Vec<InertRefinementResult>, InertRefinedRestartError> {
    if initial.elapsed_ms() != 0 {
        return Err(Error::InitialFrontier);
    }
    let program = AuthoredReciprocalProgram::parse(source).map_err(Error::Program)?;
    let expected_ms = prefix_time(&program, completed)?;
    let config = plan_bytes(plan)?;
    let prefix = run_refined_inert_program_chunk(&mut initial, &program, plan, 0..completed)
        .map_err(Error::Run)?;
    if initial.elapsed_ms() != expected_ms {
        return Err(Error::FrontierMismatch);
    }
    let mut future = initial;
    run_refined_inert_program_chunk(
        &mut future,
        &program,
        plan,
        completed..program.steps().len(),
    )
    .map_err(Error::Run)?;
    let length = u32::try_from(source.len()).map_err(|_| Error::Format)?;
    let completed = u16::try_from(completed).map_err(|_| Error::Split)?;
    let mut raw = Vec::with_capacity(HEADER + source.len() + RECIPROCAL_INERT_CHECKPOINT_LEN);
    raw.extend_from_slice(MAGIC);
    raw.extend_from_slice(&config);
    raw.extend_from_slice(&length.to_le_bytes());
    raw.extend_from_slice(&completed.to_le_bytes());
    raw.extend_from_slice(source);
    raw.extend_from_slice(&initial.encode_checkpoint());
    write_new_record(path, &raw).map_err(Error::File)?;
    Ok(prefix)
}

/// Resume only a source, plan and initial state that reproduce the exact prefix.
pub fn resume_refined_authored_inert(
    mut initial: ReciprocalInertTrial,
    source: &[u8],
    plan: InertProgramRefinementPlan,
    path: &Path,
) -> Result<Vec<InertRefinementResult>, InertRefinedRestartError> {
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
        raw[34..38].try_into().map_err(|_| Error::Format)?,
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
    if raw[8..34] != plan_bytes(plan)? {
        return Err(Error::PlanMismatch);
    }
    let completed = usize::from(u16::from_le_bytes(
        raw[38..40].try_into().map_err(|_| Error::Format)?,
    ));
    let expected_ms = prefix_time(&program, completed)?;
    let mut loaded =
        ReciprocalInertTrial::decode_checkpoint(&raw[HEADER + length..]).map_err(Error::Model)?;
    if loaded.elapsed_ms() != expected_ms {
        return Err(Error::FrontierMismatch);
    }
    run_refined_inert_program_chunk(&mut initial, &program, plan, 0..completed)
        .map_err(Error::Run)?;
    if initial.encode_checkpoint() != loaded.encode_checkpoint() {
        return Err(Error::StateMismatch);
    }
    run_refined_inert_program_chunk(
        &mut loaded,
        &program,
        plan,
        completed..program.steps().len(),
    )
    .map_err(Error::Run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_inert_refined_program::run_refined_inert_program,
        authored_inert_refinement::InertRefinementTolerance,
        reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial,
    };
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    const SOURCE: &[u8] = concat!(
        "p01-reciprocal-program-v1\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
        "1001\t0.1\t0\t0\t1\n12000\t0\t0\t0\t30\n601\t0.1\t0\t0\t0\n",
    ).as_bytes();

    struct Tmp(PathBuf);
    impl Tmp {
        fn create() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "simumonde-inert-refined-restart-{}-{}",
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

    fn plan(air_l: f64) -> InertProgramRefinementPlan {
        InertProgramRefinementPlan::new(
            64,
            InertRefinementTolerance {
                air_l,
                liquid_a_ml: 1000.0,
                tracer_a: 1000.0,
            },
        )
        .unwrap()
    }

    #[test]
    fn exact_replay_of_actual_grid_choices_and_plan_fingerprint() {
        let home = Tmp::create();
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        let mut live = initial;
        let p = AuthoredReciprocalProgram::parse(SOURCE).unwrap();
        let conf = plan(1000.0);
        let full = run_refined_inert_program(&mut live, &p, conf).unwrap();
        assert_eq!(full[0].fine.substeps, 2);
        assert!(full[1].fine.substeps > 2);
        for split in [1, 2] {
            let path = home.0.join(format!("split-{split}"));
            let mut rows =
                save_refined_authored_inert(initial, SOURCE, conf, split, &path).unwrap();
            let original = fs::read(&path).unwrap();
            assert!(matches!(
                save_refined_authored_inert(initial, SOURCE, conf, split, &path),
                Err(Error::File(_))
            ));
            rows.extend(resume_refined_authored_inert(initial, SOURCE, conf, &path).unwrap());
            assert_eq!(rows.len(), full.len());
            for (a, b) in rows.iter().zip(&full) {
                assert_eq!((a.coarse, a.fine, a.deltas), (b.coarse, b.fine, b.deltas));
            }
            let changed = plan(f64::from_bits(1000.0_f64.to_bits() + 1));
            assert!(matches!(
                resume_refined_authored_inert(initial, SOURCE, changed, &path),
                Err(Error::PlanMismatch)
            ));
            assert!(matches!(
                resume_refined_authored_inert(initial, &SOURCE[..SOURCE.len() - 1], conf, &path),
                Err(Error::SourceMismatch)
            ));
            assert_eq!(fs::read(&path).unwrap(), original);
        }
    }

    #[test]
    fn no_file_when_late_authored_phase_is_invalid() {
        let home = Tmp::create();
        let path = home.0.join("absent");
        let initial = new_reciprocal_inert_fixture_trial().unwrap();
        let mut source = SOURCE.to_vec();
        source.extend_from_slice(b"1000\t1\t0\t-1000\t0\n");
        assert!(matches!(
            save_refined_authored_inert(initial, &source, plan(1000.0), 1, &path),
            Err(Error::Run(_))
        ));
        assert!(!path.exists());
    }
}
