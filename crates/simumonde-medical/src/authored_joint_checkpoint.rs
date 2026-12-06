//! Policy-specific deterministic prefix recovery for the authored joint
//! reference. Exact input and initial state must be supplied by the caller.
//! No authenticity or power-loss durability is implied.
use crate::{
    authored_joint_passive::{AuthoredJointError, AuthoredJointPassive, JointRun},
    authored_program::MAX_AUTHORED_PROGRAM_BYTES,
    checkpoint_file::{CheckpointFileError, read_bounded_regular, write_new_record},
    chest_wall_reciprocal_checkpoint::RECIPROCAL_CHECKPOINT_LEN,
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMJAWV01";
const HEADER: usize = MAGIC.len() + 4 + 2;
pub const JOINT_CHECKPOINT_LIMIT: usize =
    HEADER + MAX_AUTHORED_PROGRAM_BYTES + 2 * RECIPROCAL_CHECKPOINT_LEN;

#[derive(Debug)]
pub enum JointCheckpointError {
    File(CheckpointFileError),
    Run(AuthoredJointError),
    Shape,
    WrongPolicy,
    SourceMismatch,
    InitialMismatch,
    PrefixMismatch,
}

fn validate_ordinal(
    program: &AuthoredJointPassive,
    count: usize,
) -> Result<(), JointCheckpointError> {
    if !(1..program.phases()).contains(&count) {
        return Err(JointCheckpointError::Run(AuthoredJointError::Ordinal));
    }
    Ok(())
}

pub fn prepare_joint_checkpoint(
    program: &AuthoredJointPassive,
    initial: ChestWallReciprocalPair,
    count: usize,
) -> Result<Vec<u8>, JointCheckpointError> {
    use JointCheckpointError as E;
    validate_ordinal(program, count)?;
    let prefix = program.prefix(initial, count).map_err(E::Run)?;
    // Verify that the remaining authored schedule is actually deliverable
    // before exporting this particular complete program's prefix.
    program
        .span(prefix.final_state, count, program.phases())
        .map_err(E::Run)?;
    let raw = program.source();
    let mut out = Vec::with_capacity(HEADER + raw.len() + 2 * RECIPROCAL_CHECKPOINT_LEN);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    out.extend_from_slice(&(count as u16).to_le_bytes());
    out.extend_from_slice(raw);
    out.extend_from_slice(&initial.encode_checkpoint());
    out.extend_from_slice(&prefix.final_state.encode_checkpoint());
    Ok(out)
}

pub fn resume_joint_checkpoint(
    bytes: &[u8],
    program: &AuthoredJointPassive,
    expected_initial: ChestWallReciprocalPair,
) -> Result<JointRun, JointCheckpointError> {
    let (count, authoritative) = verified_joint_boundary(bytes, program, expected_initial)?;
    program
        .span(authoritative, count, program.phases())
        .map_err(JointCheckpointError::Run)
}

pub(crate) fn verified_joint_boundary(
    bytes: &[u8],
    program: &AuthoredJointPassive,
    expected_initial: ChestWallReciprocalPair,
) -> Result<(usize, ChestWallReciprocalPair), JointCheckpointError> {
    use JointCheckpointError as E;
    if !(HEADER + 1 + 2 * RECIPROCAL_CHECKPOINT_LEN..=JOINT_CHECKPOINT_LIMIT).contains(&bytes.len())
    {
        return Err(E::Shape);
    }
    let (magic, tail) = bytes.split_first_chunk::<8>().ok_or(E::Shape)?;
    if magic != MAGIC {
        return Err(E::WrongPolicy);
    }
    let (length, tail) = tail.split_first_chunk::<4>().ok_or(E::Shape)?;
    let (ordinal, tail) = tail.split_first_chunk::<2>().ok_or(E::Shape)?;
    let length = usize::try_from(u32::from_le_bytes(*length)).map_err(|_| E::Shape)?;
    if !(1..=MAX_AUTHORED_PROGRAM_BYTES).contains(&length)
        || tail.len() != length + 2 * RECIPROCAL_CHECKPOINT_LEN
    {
        return Err(E::Shape);
    }
    let (source, states) = tail.split_at(length);
    let (initial, enclosed) = states.split_at(RECIPROCAL_CHECKPOINT_LEN);
    if source != program.source() {
        return Err(E::SourceMismatch);
    }
    if initial != expected_initial.encode_checkpoint() {
        return Err(E::InitialMismatch);
    }
    let count = usize::from(u16::from_le_bytes(*ordinal));
    validate_ordinal(program, count)?;
    let authoritative = program
        .prefix(expected_initial, count)
        .map_err(E::Run)?
        .final_state;
    // Trust no recorded state, even when it would decode successfully and
    // exposes the expected clock. Use only the independently replayed state.
    if enclosed != authoritative.encode_checkpoint() {
        return Err(E::PrefixMismatch);
    }
    Ok((count, authoritative))
}

pub fn save_new_joint_checkpoint(
    path: &Path,
    program: &AuthoredJointPassive,
    initial: ChestWallReciprocalPair,
    count: usize,
) -> Result<(), JointCheckpointError> {
    let bytes = prepare_joint_checkpoint(program, initial, count)?;
    write_new_record(path, &bytes).map_err(JointCheckpointError::File)
}

pub fn resume_joint_checkpoint_file(
    path: &Path,
    program: &AuthoredJointPassive,
    expected_initial: ChestWallReciprocalPair,
) -> Result<JointRun, JointCheckpointError> {
    let bytes =
        read_bounded_regular(path, JOINT_CHECKPOINT_LIMIT).map_err(JointCheckpointError::File)?;
    resume_joint_checkpoint(&bytes, program, expected_initial)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_joint_passive::{demonstration_initial, tests::SOURCE},
        authored_reciprocal_checkpoint::AuthoredReciprocalCheckpoint,
    };

    #[test]
    fn exact_joint_checkpoints_recompute_every_interior_suffix() {
        let program = AuthoredJointPassive::parse(SOURCE).unwrap();
        let initial = demonstration_initial();
        let full = program.run(initial).unwrap();
        for n in 1..program.phases() {
            let bytes = prepare_joint_checkpoint(&program, initial, n).unwrap();
            let got = resume_joint_checkpoint(&bytes, &program, initial).unwrap();
            assert_eq!(got.rows, full.rows[n..]);
            assert_eq!(
                got.final_state.encode_checkpoint(),
                full.final_state.encode_checkpoint()
            );
        }
    }

    #[test]
    fn joint_recovery_rejects_wrong_policy_changed_input_and_plausible_wrong_prefix() {
        let program = AuthoredJointPassive::parse(SOURCE).unwrap();
        let initial = demonstration_initial();
        let mut bytes = prepare_joint_checkpoint(&program, initial, 1).unwrap();
        let alternate = AuthoredJointPassive::parse(
            &String::from_utf8_lossy(SOURCE)
                .replace("1000\t1\t", "1000\t1.0\t")
                .into_bytes(),
        )
        .unwrap();
        assert!(matches!(
            resume_joint_checkpoint(&bytes, &alternate, initial),
            Err(JointCheckpointError::SourceMismatch)
        ));
        let forged = alternate.prefix(initial, 1).unwrap().final_state;
        let old_policy = AuthoredReciprocalCheckpoint::new(SOURCE, 1, &forged)
            .unwrap()
            .encode();
        let mut wrong_policy = bytes.clone();
        wrong_policy[..8].copy_from_slice(&old_policy[..8]);
        assert!(matches!(
            resume_joint_checkpoint(&wrong_policy, &program, initial),
            Err(JointCheckpointError::WrongPolicy)
        ));
        let donor = AuthoredJointPassive::parse(
            &String::from_utf8_lossy(SOURCE)
                .replace("1000\t1\t", "1000\t0.8\t")
                .into_bytes(),
        )
        .unwrap()
        .prefix(initial, 1)
        .unwrap()
        .final_state;
        let last = bytes.len() - RECIPROCAL_CHECKPOINT_LEN;
        bytes[last..].copy_from_slice(&donor.encode_checkpoint());
        assert!(matches!(
            resume_joint_checkpoint(&bytes, &program, initial),
            Err(JointCheckpointError::PrefixMismatch)
        ));
    }
}
