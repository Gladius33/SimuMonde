//! An in-memory envelope for a partially completed fictional program.
//!
//! V1 layout, with all integers little-endian: eight magic/version bytes
//! (`SMAUTV01`), a u32 program byte count, a u16 **completed row count**,
//! the exact original program bytes, and one fixed-size passive checkpoint.
//! The completed row count is nonzero and strictly below the program format's
//! maximum row count so a continuation is possible. No normalizing or
//! parsing the supplied bytes is done here.
//!
//! This format is neither authentication nor proof of a legitimate run.
//! Callers must validate the program, require a remaining row, compare any
//! expected raw program, and verify that the state matches the reconstructed
//! prefix before using it. No file I/O or clinical claims.

use crate::{
    authored_program::{MAX_AUTHORED_PROGRAM_BYTES, MAX_AUTHORED_PROGRAM_ROWS},
    coupled_passive::CoupledPassive,
    passive_checkpoint::{PASSIVE_CHECKPOINT_LEN, PassiveCheckpointError},
};

const MAGIC: &[u8; 8] = b"SMAUTV01";
const HEADER_BYTES: usize = MAGIC.len() + 4 + 2;
/// Greatest possible size of a V1 envelope.
pub const MAX_AUTHORED_CHECKPOINT_BYTES: usize =
    HEADER_BYTES + MAX_AUTHORED_PROGRAM_BYTES + PASSIVE_CHECKPOINT_LEN;

/// Structurally invalid authored checkpoint envelope.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthoredCheckpointError {
    Length,
    MagicOrVersion,
    ProgramLength,
    CompletedIndex,
    State(PassiveCheckpointError),
}

/// Validated envelope with a zero-copy view of the exact program bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuthoredCheckpoint<'a> {
    pub program: &'a [u8],
    pub completed: usize,
    pub state: CoupledPassive,
}

fn validate_program_size(length: usize) -> Result<(), AuthoredCheckpointError> {
    if (1..=MAX_AUTHORED_PROGRAM_BYTES).contains(&length) {
        Ok(())
    } else {
        Err(AuthoredCheckpointError::ProgramLength)
    }
}

fn validate_completed(completed: usize) -> Result<(), AuthoredCheckpointError> {
    if (1..MAX_AUTHORED_PROGRAM_ROWS).contains(&completed) {
        Ok(())
    } else {
        Err(AuthoredCheckpointError::CompletedIndex)
    }
}

/// Encode the provided program bytes, completed count, and validated model.
pub fn encode(
    program: &[u8],
    completed: usize,
    state: &CoupledPassive,
) -> Result<Vec<u8>, AuthoredCheckpointError> {
    validate_program_size(program.len())?;
    validate_completed(completed)?;
    let length =
        u32::try_from(program.len()).map_err(|_| AuthoredCheckpointError::ProgramLength)?;
    let count = u16::try_from(completed).map_err(|_| AuthoredCheckpointError::CompletedIndex)?;
    let mut output = Vec::with_capacity(HEADER_BYTES + program.len() + PASSIVE_CHECKPOINT_LEN);
    output.extend_from_slice(MAGIC);
    output.extend_from_slice(&length.to_le_bytes());
    output.extend_from_slice(&count.to_le_bytes());
    output.extend_from_slice(program);
    output.extend_from_slice(&state.encode_checkpoint());
    Ok(output)
}

/// Decode one exact envelope; trailing bytes or invalid models are errors.
pub fn decode(bytes: &[u8]) -> Result<AuthoredCheckpoint<'_>, AuthoredCheckpointError> {
    use AuthoredCheckpointError as Error;

    if !(HEADER_BYTES + PASSIVE_CHECKPOINT_LEN..=MAX_AUTHORED_CHECKPOINT_BYTES)
        .contains(&bytes.len())
    {
        return Err(Error::Length);
    }
    let (magic, tail) = bytes.split_first_chunk::<8>().ok_or(Error::Length)?;
    if magic != MAGIC {
        return Err(Error::MagicOrVersion);
    }
    let (length, tail) = tail.split_first_chunk::<4>().ok_or(Error::Length)?;
    let (completed, tail) = tail.split_first_chunk::<2>().ok_or(Error::Length)?;
    let program_length =
        usize::try_from(u32::from_le_bytes(*length)).map_err(|_| Error::ProgramLength)?;
    let completed = usize::from(u16::from_le_bytes(*completed));
    validate_program_size(program_length)?;
    validate_completed(completed)?;
    if tail.len() != program_length + PASSIVE_CHECKPOINT_LEN {
        return Err(Error::Length);
    }
    let (program, payload) = tail.split_at(program_length);
    let state = CoupledPassive::decode_checkpoint(payload).map_err(Error::State)?;
    Ok(AuthoredCheckpoint {
        program,
        completed,
        state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        arterial_reservoir::{
            ArterialReservoir, ComplianceMlPerMmhg, PressureMmhg, ResistanceMmhgSPerMl, VolumeMl,
        },
        exchange_contract::{ExchangeStores, Nanomoles},
        respiratory_mechanics::{PassiveCompartment, PassiveRc},
    };
    use AuthoredCheckpointError as Error;

    const PROGRAM: &[u8] = b"p01-boundary-program-v1\r\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\r\n100\t1\t0\r\n50\t-0\t1\r\n";

    fn state() -> CoupledPassive {
        let reservoir = ArterialReservoir::new(
            PressureMmhg::new(1.0).unwrap(),
            ComplianceMlPerMmhg::new(2.0).unwrap(),
            ResistanceMmhgSPerMl::new(3.0).unwrap(),
            VolumeMl::new(4.0).unwrap(),
        )
        .unwrap();
        let respiratory = PassiveCompartment::new(PassiveRc::new(1.0, 2.0).unwrap(), -0.0).unwrap();
        let stores = ExchangeStores::new(Nanomoles::new(u64::MAX), Nanomoles::new(3));
        CoupledPassive::new(Some(reservoir), Some(respiratory), Some(stores)).unwrap()
    }

    #[test]
    fn exact_program_and_nested_state_round_trip_without_normalizing() {
        let state = state();
        let bytes = encode(PROGRAM, 1, &state).unwrap();
        assert_eq!(&bytes[..8], MAGIC);
        assert_eq!(&bytes[8..12], &(PROGRAM.len() as u32).to_le_bytes());
        assert_eq!(&bytes[12..14], &1_u16.to_le_bytes());
        let restored = decode(&bytes).unwrap();
        assert_eq!(restored.program, PROGRAM);
        assert_eq!(restored.completed, 1);
        assert_eq!(
            restored.state.encode_checkpoint(),
            state.encode_checkpoint()
        );
        assert_eq!(
            restored.state.respiratory_volume_excursion_l().to_bits(),
            (-0.0_f64).to_bits()
        );
        assert_eq!(
            encode(restored.program, restored.completed, &restored.state).unwrap(),
            bytes
        );
        // Changed raw program remains visible to the caller; this is not authentication.
        let mut alternative = bytes;
        alternative[HEADER_BYTES] ^= 1;
        assert_ne!(decode(&alternative).unwrap().program, PROGRAM);
    }

    #[test]
    fn rejects_truncation_trailing_and_tampered_structure_or_nested_state() {
        let valid = encode(PROGRAM, 1, &state()).unwrap();
        for end in 0..valid.len() {
            assert_eq!(decode(&valid[..end]), Err(Error::Length));
        }
        let mut bytes = valid.clone();
        bytes.push(0);
        assert_eq!(decode(&bytes), Err(Error::Length));
        bytes = valid.clone();
        bytes[7] = b'2';
        assert_eq!(decode(&bytes), Err(Error::MagicOrVersion));
        bytes = valid.clone();
        bytes[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(decode(&bytes), Err(Error::ProgramLength));
        bytes = valid.clone();
        let state_start = HEADER_BYTES + PROGRAM.len();
        bytes[state_start] ^= 1;
        assert_eq!(
            decode(&bytes),
            Err(Error::State(PassiveCheckpointError::MagicOrVersion))
        );
        bytes = valid;
        let compliance = state_start + 24;
        bytes[compliance..compliance + 8].copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
        assert!(matches!(
            decode(&bytes),
            Err(Error::State(PassiveCheckpointError::Hydraulic(_)))
        ));
    }

    #[test]
    fn exact_byte_and_completed_limits() {
        let state = state();
        let large = vec![b'x'; MAX_AUTHORED_PROGRAM_BYTES];
        let largest_index = MAX_AUTHORED_PROGRAM_ROWS - 1;
        let valid = encode(&large, largest_index, &state).unwrap();
        assert_eq!(valid.len(), MAX_AUTHORED_CHECKPOINT_BYTES);
        assert_eq!(decode(&valid).unwrap().completed, largest_index);
        assert_eq!(encode(&[], 1, &state), Err(Error::ProgramLength));
        assert_eq!(
            encode(&vec![0; MAX_AUTHORED_PROGRAM_BYTES + 1], 1, &state),
            Err(Error::ProgramLength)
        );
        for index in [0, MAX_AUTHORED_PROGRAM_ROWS, usize::MAX] {
            assert_eq!(encode(PROGRAM, index, &state), Err(Error::CompletedIndex));
        }
        for index in [0, MAX_AUTHORED_PROGRAM_ROWS as u16, u16::MAX] {
            let mut bad = valid.clone();
            bad[12..14].copy_from_slice(&index.to_le_bytes());
            assert_eq!(decode(&bad), Err(Error::CompletedIndex));
        }
    }
}
