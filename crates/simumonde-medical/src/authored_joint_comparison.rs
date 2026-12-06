//! Two complete alternative numerical suffixes starting from the same
//! validated mechanical state. Deliberately excludes ranking, health outcomes,
//! interpolation, or interpretation of any measured difference.
use crate::{
    authored_joint_checkpoint::{
        JOINT_CHECKPOINT_LIMIT, JointCheckpointError, verified_joint_boundary,
    },
    authored_joint_passive::{AuthoredJointError, AuthoredJointPassive},
    authored_program::MAX_AUTHORED_PROGRAM_BYTES,
    checkpoint_file::{CheckpointFileError, read_bounded_regular},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    joint_fork_alignment::{JointForkAlignmentError, validate_alignment},
    joint_passive_work::JointPassiveWork,
};
use std::path::Path;

#[derive(Debug)]
pub enum JointComparisonError {
    Checkpoint(JointCheckpointError),
    Alignment(JointForkAlignmentError),
    CheckpointFile(CheckpointFileError),
    AlternateFile(CheckpointFileError),
    AlternateProgram(AuthoredJointError),
    Baseline(AuthoredJointError),
    Alternate(AuthoredJointError),
    InvalidPair,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointComparisonRow {
    pub baseline: JointPassiveWork,
    pub alternate: JointPassiveWork,
    pub liquid_a_delta_ml: f64,
    pub external_work_delta_j: f64,
    pub physical_loss_delta_j: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JointComparison {
    pub fork_elapsed_ms: u64,
    pub rows: Vec<JointComparisonRow>,
}

pub fn compare_joint_suffixes(
    checkpoint: &[u8],
    baseline: &AuthoredJointPassive,
    alternate: &AuthoredJointPassive,
    initial: ChestWallReciprocalPair,
) -> Result<JointComparison, JointComparisonError> {
    use JointComparisonError as E;
    let (count, fork) =
        verified_joint_boundary(checkpoint, baseline, initial).map_err(E::Checkpoint)?;
    validate_alignment(baseline, alternate, count).map_err(E::Alignment)?;
    let base = baseline
        .span(fork, count, baseline.phases())
        .map_err(E::Baseline)?;
    let alt = alternate
        .span(fork, count, alternate.phases())
        .map_err(E::Alternate)?;
    if base.rows.len() != alt.rows.len() || base.rows.is_empty() {
        return Err(E::InvalidPair);
    }
    let mut rows = Vec::with_capacity(base.rows.len());
    for (baseline, alternate) in base.rows.into_iter().zip(alt.rows) {
        let liquid_a_delta_ml = alternate.frame.liquid_ml[0] - baseline.frame.liquid_ml[0];
        let external_work_delta_j = alternate.external_work_j - baseline.external_work_j;
        let physical_loss_delta_j = alternate.physical_loss_j - baseline.physical_loss_j;
        if baseline.frame.elapsed_ms != alternate.frame.elapsed_ms
            || ![
                liquid_a_delta_ml,
                external_work_delta_j,
                physical_loss_delta_j,
            ]
            .into_iter()
            .all(f64::is_finite)
        {
            return Err(E::InvalidPair);
        }
        rows.push(JointComparisonRow {
            baseline,
            alternate,
            liquid_a_delta_ml,
            external_work_delta_j,
            physical_loss_delta_j,
        });
    }
    Ok(JointComparison {
        fork_elapsed_ms: fork.elapsed_ms(),
        rows,
    })
}

/// Read the two bounded files without changing either of them.
pub fn compare_joint_suffixes_from_files(
    checkpoint: &Path,
    alternate: &Path,
    baseline: &AuthoredJointPassive,
    initial: ChestWallReciprocalPair,
) -> Result<JointComparison, JointComparisonError> {
    let source = read_bounded_regular(alternate, MAX_AUTHORED_PROGRAM_BYTES)
        .map_err(JointComparisonError::AlternateFile)?;
    let alternate =
        AuthoredJointPassive::parse(&source).map_err(JointComparisonError::AlternateProgram)?;
    let record = read_bounded_regular(checkpoint, JOINT_CHECKPOINT_LIMIT)
        .map_err(JointComparisonError::CheckpointFile)?;
    compare_joint_suffixes(&record, baseline, &alternate, initial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_joint_checkpoint::prepare_joint_checkpoint,
        authored_joint_passive::{demonstration_initial, tests::SOURCE},
    };

    #[test]
    fn separate_joint_alternatives_begin_at_the_same_reconstructed_boundary() {
        let baseline = AuthoredJointPassive::parse(SOURCE).unwrap();
        let initial = demonstration_initial();
        let checkpoint = prepare_joint_checkpoint(&baseline, initial, 1).unwrap();
        let same = compare_joint_suffixes(&checkpoint, &baseline, &baseline, initial).unwrap();
        assert_eq!(same.fork_elapsed_ms, 1000);
        assert!(
            same.rows
                .iter()
                .all(|r| r.liquid_a_delta_ml == 0.0 && r.external_work_delta_j == 0.0)
        );
        let alternative = AuthoredJointPassive::parse(
            String::from_utf8_lossy(SOURCE)
                .replace("500\t0.75\t", "500\t0.55\t")
                .as_bytes(),
        )
        .unwrap();
        let pair = compare_joint_suffixes(&checkpoint, &baseline, &alternative, initial).unwrap();
        let full = alternative.run(initial).unwrap();
        assert_eq!(pair.rows[0].alternate, full.rows[1]);
        assert_eq!(pair.rows[1].alternate, full.rows[2]);
        assert!(pair.rows[0].liquid_a_delta_ml.abs() > 0.1);
    }

    #[test]
    fn unusable_late_alternate_aborts_the_whole_joint_comparison() {
        let baseline = AuthoredJointPassive::parse(SOURCE).unwrap();
        let initial = demonstration_initial();
        let checkpoint = prepare_joint_checkpoint(&baseline, initial, 1).unwrap();
        let alternative = AuthoredJointPassive::parse(
            String::from_utf8_lossy(SOURCE)
                .replace("1250\t-0.2\t", "1250\t1e13\t")
                .as_bytes(),
        )
        .unwrap();
        assert!(matches!(
            compare_joint_suffixes(&checkpoint, &baseline, &alternative, initial),
            Err(JointComparisonError::Alternate(AuthoredJointError::Phase {
                phase: 3,
                ..
            }))
        ));
    }
}
