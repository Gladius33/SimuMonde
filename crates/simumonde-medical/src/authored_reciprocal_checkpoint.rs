//! Strict envelope for a partially completed fictional reciprocal trial.
//!
//! V1 begins with `SMARPV01`, then a little-endian u32 source byte
//! length and u16 completed phase count, the exact source bytes in their
//! original encoding, and the 120-byte engine record. The phase count is
//! a proper nonempty prefix and the stored frontier must match its exact
//! duration from time zero. No bytes are normalized or reserialized.
//!
//! This checks shape and time, not authenticity or the expected state.
//! Consumers must compare the exact expected source and reconstruct the
//! named prefix before using the enclosed model.

use crate::{
    authored_program::MAX_AUTHORED_PROGRAM_BYTES,
    authored_reciprocal_program::{AuthoredReciprocalProgram, AuthoredReciprocalProgramError},
    chest_wall_reciprocal_checkpoint::{RECIPROCAL_CHECKPOINT_LEN, ReciprocalCheckpointError},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
};

const MAGIC: &[u8; 8] = b"SMARPV01";
const HEADER_LEN: usize = MAGIC.len() + 4 + 2;

/// Maximum encoded byte size, including a full authored source.
pub const AUTHORED_RECIPROCAL_CHECKPOINT_MAX_LEN: usize =
    HEADER_LEN + MAX_AUTHORED_PROGRAM_BYTES + RECIPROCAL_CHECKPOINT_LEN;

/// Wrong format, authored program, phase boundary, or enclosed model.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthoredReciprocalCheckpointError {
    Length,
    MagicOrVersion,
    Program(AuthoredReciprocalProgramError),
    CompletedOrdinal,
    FrontierMismatch,
    Model(ReciprocalCheckpointError),
}

/// Owns the exact authored source and the validated engine checkpoint.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthoredReciprocalCheckpoint {
    source: Vec<u8>,
    completed: u16,
    model: ChestWallReciprocalPair,
}

impl AuthoredReciprocalCheckpoint {
    /// Bind an exact parsed source and a proper interior boundary to a model.
    pub fn new(
        source: &[u8],
        completed: usize,
        model: &ChestWallReciprocalPair,
    ) -> Result<Self, AuthoredReciprocalCheckpointError> {
        use AuthoredReciprocalCheckpointError as Error;

        let program = AuthoredReciprocalProgram::parse(source).map_err(Error::Program)?;
        if !(1..program.steps().len()).contains(&completed) {
            return Err(Error::CompletedOrdinal);
        }
        let completed_word = u16::try_from(completed).map_err(|_| Error::CompletedOrdinal)?;
        let elapsed_ms: u64 = program.steps()[..completed]
            .iter()
            .map(|phase| phase.duration.as_millis())
            .sum();
        if elapsed_ms != model.elapsed_ms() {
            return Err(Error::FrontierMismatch);
        }
        Ok(Self {
            source: source.to_vec(),
            completed: completed_word,
            model: *model,
        })
    }

    /// The original source bytes, including lexical choices and line endings.
    #[must_use]
    pub fn source(&self) -> &[u8] {
        &self.source
    }

    /// Number of already completed phases; always a proper prefix.
    #[must_use]
    pub fn completed(&self) -> usize {
        usize::from(self.completed)
    }

    /// A copy of the validated engine at the recorded frontier.
    #[must_use]
    pub const fn model(&self) -> ChestWallReciprocalPair {
        self.model
    }

    /// Encode the bounded canonical outer record.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes =
            Vec::with_capacity(HEADER_LEN + self.source.len() + RECIPROCAL_CHECKPOINT_LEN);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&(self.source.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&self.completed.to_le_bytes());
        bytes.extend_from_slice(&self.source);
        bytes.extend_from_slice(&self.model.encode_checkpoint());
        bytes
    }

    /// Decode exactly one record and validate its clock against untouched input.
    pub fn decode(bytes: &[u8]) -> Result<Self, AuthoredReciprocalCheckpointError> {
        use AuthoredReciprocalCheckpointError as Error;

        if !(HEADER_LEN + 1 + RECIPROCAL_CHECKPOINT_LEN..=AUTHORED_RECIPROCAL_CHECKPOINT_MAX_LEN)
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
        let length = usize::try_from(u32::from_le_bytes(*length)).map_err(|_| Error::Length)?;
        if !(1..=MAX_AUTHORED_PROGRAM_BYTES).contains(&length)
            || tail.len() != length + RECIPROCAL_CHECKPOINT_LEN
        {
            return Err(Error::Length);
        }
        let (source, inner) = tail.split_at(length);
        let model = ChestWallReciprocalPair::decode_checkpoint(inner).map_err(Error::Model)?;
        Self::new(source, usize::from(u16::from_le_bytes(*completed)), &model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_mechanics::ChestWallMechanics, closed_compliant_pair::ClosedCompliantPair,
    };
    use AuthoredReciprocalCheckpointError as Error;

    const SOURCE: &[u8] = b"p01-reciprocal-program-v1\r\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\r\n100\t1.0\t-0\t0\t0\r\n250\t0\t1\t1\t2e0\r\n40\t1\t0\t0\t0";

    fn branch(completed: usize) -> ChestWallReciprocalPair {
        let mut model = ChestWallReciprocalPair::new(
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap(),
            ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap(),
            100.0,
        )
        .unwrap();
        let program = AuthoredReciprocalProgram::parse(SOURCE).unwrap();
        for phase in &program.steps()[..completed] {
            model
                .advance(phase.duration, phase.held, phase.return_ml_per_s)
                .unwrap();
        }
        model
    }

    #[test]
    fn exact_raw_bytes_and_native_state_round_trip_at_each_interior_frontier() {
        for (completed, elapsed_ms) in [(1, 100), (2, 350)] {
            let model = branch(completed);
            let record = AuthoredReciprocalCheckpoint::new(SOURCE, completed, &model).unwrap();
            let encoded = record.encode();
            assert_eq!(
                encoded.len(),
                SOURCE.len() + HEADER_LEN + RECIPROCAL_CHECKPOINT_LEN
            );
            assert_eq!(&encoded[..8], MAGIC);
            let decoded = AuthoredReciprocalCheckpoint::decode(&encoded).unwrap();
            assert_eq!(decoded.source(), SOURCE);
            assert_eq!(decoded.completed(), completed);
            assert_eq!(decoded.model().elapsed_ms(), elapsed_ms);
            assert_eq!(
                decoded.model().encode_checkpoint(),
                model.encode_checkpoint()
            );
            assert_eq!(decoded.encode(), encoded);
        }
    }

    #[test]
    fn requires_exact_clock_and_nonempty_interior_ordinal() {
        for ordinal in [0, 3, 4, usize::MAX] {
            assert_eq!(
                AuthoredReciprocalCheckpoint::new(SOURCE, ordinal, &branch(1)),
                Err(Error::CompletedOrdinal)
            );
        }
        assert_eq!(
            AuthoredReciprocalCheckpoint::new(SOURCE, 1, &branch(2)),
            Err(Error::FrontierMismatch)
        );
        assert_eq!(
            AuthoredReciprocalCheckpoint::new(SOURCE, 2, &branch(0)),
            Err(Error::FrontierMismatch)
        );
        assert!(matches!(
            AuthoredReciprocalCheckpoint::new(b"wrong", 1, &branch(1)),
            Err(Error::Program(_))
        ));
        let mut bytes = AuthoredReciprocalCheckpoint::new(SOURCE, 1, &branch(1))
            .unwrap()
            .encode();
        bytes[12..14].copy_from_slice(&2_u16.to_le_bytes());
        assert_eq!(
            AuthoredReciprocalCheckpoint::decode(&bytes),
            Err(Error::FrontierMismatch)
        );
        bytes[12..14].copy_from_slice(&3_u16.to_le_bytes());
        assert_eq!(
            AuthoredReciprocalCheckpoint::decode(&bytes),
            Err(Error::CompletedOrdinal)
        );
    }

    #[test]
    fn rejects_all_truncations_trailing_bounds_and_corrupt_components() {
        let valid = AuthoredReciprocalCheckpoint::new(SOURCE, 2, &branch(2))
            .unwrap()
            .encode();
        for end in 0..valid.len() {
            assert_eq!(
                AuthoredReciprocalCheckpoint::decode(&valid[..end]),
                Err(Error::Length)
            );
        }
        let mut bytes = valid.clone();
        bytes.push(0);
        assert_eq!(
            AuthoredReciprocalCheckpoint::decode(&bytes),
            Err(Error::Length)
        );
        bytes = valid.clone();
        bytes[7] = b'2';
        assert_eq!(
            AuthoredReciprocalCheckpoint::decode(&bytes),
            Err(Error::MagicOrVersion)
        );
        bytes = valid.clone();
        bytes[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(
            AuthoredReciprocalCheckpoint::decode(&bytes),
            Err(Error::Length)
        );
        bytes = valid.clone();
        bytes[HEADER_LEN] = b'X';
        assert!(matches!(
            AuthoredReciprocalCheckpoint::decode(&bytes),
            Err(Error::Program(_))
        ));
        bytes = valid;
        bytes[HEADER_LEN + SOURCE.len()] = b'X';
        assert_eq!(
            AuthoredReciprocalCheckpoint::decode(&bytes),
            Err(Error::Model(ReciprocalCheckpointError::MagicOrVersion))
        );
        let oversized = vec![0; AUTHORED_RECIPROCAL_CHECKPOINT_MAX_LEN + 1];
        assert_eq!(
            AuthoredReciprocalCheckpoint::decode(&oversized),
            Err(Error::Length)
        );
    }
}
