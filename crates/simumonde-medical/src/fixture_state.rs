//! Versioned state for the fictional subject and its exact simulation clock.
//!
//! The binary record is a fixture clock snapshot, not a medical model or a
//! patient record. It contains no physiological state and is not authenticated.

use crate::{
    subject::{SyntheticAdult, SyntheticSubjectId},
    units::{ElapsedMs, StepMs},
};

const MAGIC: &[u8; 8] = b"SMP01FS1";
const HEADER_BYTES: usize = MAGIC.len() + 8 + 1;

/// Error returned when a fixture state is out of contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixtureStateError {
    Format,
    Subject,
    ElapsedOverflow,
}

/// Immutable fixture identity and elapsed time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixtureState {
    subject: SyntheticAdult,
    elapsed: ElapsedMs,
}

impl FixtureState {
    #[must_use]
    pub const fn new(subject: SyntheticAdult) -> Self {
        Self {
            subject,
            elapsed: ElapsedMs::ZERO,
        }
    }

    #[must_use]
    pub const fn subject(self) -> SyntheticAdult {
        self.subject
    }

    #[must_use]
    pub const fn elapsed(self) -> ElapsedMs {
        self.elapsed
    }

    pub const fn advance(self, step: StepMs) -> Result<Self, FixtureStateError> {
        match self.elapsed.checked_advance(step) {
            Some(elapsed) => Ok(Self { elapsed, ..self }),
            None => Err(FixtureStateError::ElapsedOverflow),
        }
    }

    /// Encode the magic, little-endian elapsed milliseconds and bounded ASCII ID.
    #[must_use]
    pub fn to_bytes(self) -> Vec<u8> {
        let subject_id = self.subject.id();
        let id = subject_id.as_str();
        let mut bytes = Vec::with_capacity(HEADER_BYTES + id.len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&self.elapsed.as_millis().to_le_bytes());
        bytes.push(id.len() as u8);
        bytes.extend_from_slice(id.as_bytes());
        bytes
    }

    /// Decode exactly one record, refusing tails and malformed identifiers.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FixtureStateError> {
        if bytes.len() < HEADER_BYTES || !bytes.starts_with(MAGIC) {
            return Err(FixtureStateError::Format);
        }
        let id_bytes = usize::from(bytes[HEADER_BYTES - 1]);
        if !(SyntheticSubjectId::MIN_LEN..=SyntheticSubjectId::MAX_LEN).contains(&id_bytes)
            || bytes.len() != HEADER_BYTES + id_bytes
        {
            return Err(FixtureStateError::Format);
        }
        let elapsed = u64::from_le_bytes(
            bytes[MAGIC.len()..HEADER_BYTES - 1]
                .try_into()
                .map_err(|_| FixtureStateError::Format)?,
        );
        let value =
            core::str::from_utf8(&bytes[HEADER_BYTES..]).map_err(|_| FixtureStateError::Subject)?;
        let id = SyntheticSubjectId::parse(value).map_err(|_| FixtureStateError::Subject)?;
        Ok(Self {
            subject: SyntheticAdult::new(id),
            elapsed: ElapsedMs::from_millis(elapsed),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::subject::BUILTIN_ADULT;

    use super::*;

    #[test]
    fn exact_bytes_and_restart_match_a_continuous_fixture_clock() {
        let step = StepMs::from_millis(513).unwrap();
        let original = FixtureState::new(BUILTIN_ADULT);
        let once = original.advance(step).unwrap();
        let bytes = once.to_bytes();
        assert_eq!(bytes, b"SMP01FS1\x01\x02\0\0\0\0\0\0\x11sim-adult-demo-01");
        let restored = FixtureState::from_bytes(&bytes).unwrap();
        assert_eq!(restored, once);
        assert_eq!(restored.subject(), BUILTIN_ADULT);
        assert_eq!(restored.elapsed().as_millis(), 513);
        assert_eq!(
            restored.advance(step).unwrap().to_bytes(),
            original
                .advance(step)
                .unwrap()
                .advance(step)
                .unwrap()
                .to_bytes()
        );
    }

    #[test]
    fn strict_codec_refuses_prefixes_tails_invalid_ids_and_wrong_version() {
        let valid = FixtureState::new(BUILTIN_ADULT).to_bytes();
        for end in 0..valid.len() {
            assert!(FixtureState::from_bytes(&valid[..end]).is_err());
        }
        let mut invalid = valid.clone();
        invalid.push(0);
        assert_eq!(
            FixtureState::from_bytes(&invalid),
            Err(FixtureStateError::Format)
        );
        let mut invalid = valid.clone();
        invalid[7] = b'2';
        assert_eq!(
            FixtureState::from_bytes(&invalid),
            Err(FixtureStateError::Format)
        );
        let mut invalid = valid;
        invalid[HEADER_BYTES + 4] = b'/';
        assert_eq!(
            FixtureState::from_bytes(&invalid),
            Err(FixtureStateError::Subject)
        );
    }

    #[test]
    fn maximum_clock_round_trips_and_does_not_wrap() {
        let complete = FixtureState::new(BUILTIN_ADULT)
            .advance(StepMs::from_millis(u64::MAX).unwrap())
            .unwrap();
        assert_eq!(FixtureState::from_bytes(&complete.to_bytes()), Ok(complete));
        assert_eq!(
            complete.advance(StepMs::from_millis(1).unwrap()),
            Err(FixtureStateError::ElapsedOverflow)
        );
    }
}
