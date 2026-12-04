//! Strict envelope for a partially completed regulated fictional program.
//!
//! V1 begins with `SMRGPV01`, then three little-endian IEEE-754 words
//! (lower threshold, upper threshold, correction), one state byte
//! (0 idle, 1 engaged), and the unchanged authored reciprocal record.
//! The record checks structure, bounds, and timing, not authentication
//! or whether the recorded model and gate state result from replay. The
//! consumer must replay and verify the authoritative prefix.

use crate::{
    authored_reciprocal_checkpoint::{
        AUTHORED_RECIPROCAL_CHECKPOINT_MAX_LEN, AuthoredReciprocalCheckpoint,
        AuthoredReciprocalCheckpointError,
    },
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    reciprocal_volume_gate::{GateState, ReciprocalVolumeGate, ReciprocalVolumeGateError},
};

const MAGIC: &[u8; 8] = b"SMRGPV01";
const HEADER_LEN: usize = MAGIC.len() + 3 * 8 + 1;

/// Maximum encoded byte size, including a full authored source.
pub const REGULATED_RECIPROCAL_CHECKPOINT_MAX_LEN: usize =
    HEADER_LEN + AUTHORED_RECIPROCAL_CHECKPOINT_MAX_LEN;

/// Malformed format, invalid policy/state or invalid nested checkpoint.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegulatedReciprocalCheckpointError {
    Length,
    MagicOrVersion,
    Gate(ReciprocalVolumeGateError),
    NonCanonicalGate,
    GateState,
    Nested(AuthoredReciprocalCheckpointError),
}

/// Owns the exact nested checkpoint and separately validated gate data.
#[derive(Clone, Debug, PartialEq)]
pub struct RegulatedReciprocalCheckpoint {
    authored: AuthoredReciprocalCheckpoint,
    gate: ReciprocalVolumeGate,
    state: GateState,
}

impl RegulatedReciprocalCheckpoint {
    /// Bind source, interior frontier and model to a validated gate and state.
    pub fn new(
        source: &[u8],
        completed: usize,
        model: &ChestWallReciprocalPair,
        gate: ReciprocalVolumeGate,
        state: GateState,
    ) -> Result<Self, RegulatedReciprocalCheckpointError> {
        let authored = AuthoredReciprocalCheckpoint::new(source, completed, model)
            .map_err(RegulatedReciprocalCheckpointError::Nested)?;
        Ok(Self {
            authored,
            gate,
            state,
        })
    }

    /// The original source bytes, including lexical choices and delimiters.
    #[must_use]
    pub fn source(&self) -> &[u8] {
        self.authored.source()
    }

    /// Number of already completed phases, always a proper prefix.
    #[must_use]
    pub fn completed(&self) -> usize {
        self.authored.completed()
    }

    /// A copy of the validated model at the recorded frontier.
    #[must_use]
    pub const fn model(&self) -> ChestWallReciprocalPair {
        self.authored.model()
    }

    /// The validated policy, with its exact parameter bits.
    #[must_use]
    pub const fn gate(&self) -> ReciprocalVolumeGate {
        self.gate
    }

    /// The selected gate state at the recorded frontier.
    #[must_use]
    pub const fn state(&self) -> GateState {
        self.state
    }

    /// Encode the bounded canonical outer record.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let inner = self.authored.encode();
        let mut bytes = Vec::with_capacity(HEADER_LEN + inner.len());
        bytes.extend_from_slice(MAGIC);
        for value in self.gate.parameters() {
            bytes.extend_from_slice(&value.to_bits().to_le_bytes());
        }
        bytes.push(match self.state {
            GateState::Idle => 0,
            GateState::Engaged => 1,
        });
        bytes.extend_from_slice(&inner);
        bytes
    }

    /// Decode exactly one record and reject noncanonical gate encodings.
    pub fn decode(bytes: &[u8]) -> Result<Self, RegulatedReciprocalCheckpointError> {
        use RegulatedReciprocalCheckpointError as Error;

        if !(HEADER_LEN + 1..=REGULATED_RECIPROCAL_CHECKPOINT_MAX_LEN).contains(&bytes.len()) {
            return Err(Error::Length);
        }
        let (magic, tail) = bytes.split_first_chunk::<8>().ok_or(Error::Length)?;
        if magic != MAGIC {
            return Err(Error::MagicOrVersion);
        }
        let (params, tail) = tail.split_first_chunk::<24>().ok_or(Error::Length)?;
        let (&state_byte, inner) = tail.split_first().ok_or(Error::Length)?;
        let state = match state_byte {
            0 => GateState::Idle,
            1 => GateState::Engaged,
            _ => return Err(Error::GateState),
        };

        let mut bits = [0; 3];
        for (word, field) in bits.iter_mut().zip(params.chunks_exact(8)) {
            let raw = <[u8; 8]>::try_from(field).map_err(|_| Error::Length)?;
            *word = u64::from_le_bytes(raw);
        }
        let [lower, upper, correction] = bits.map(f64::from_bits);
        let gate = ReciprocalVolumeGate::new(lower, upper, correction).map_err(Error::Gate)?;
        if gate.parameters().map(f64::to_bits) != bits {
            return Err(Error::NonCanonicalGate);
        }
        let authored = AuthoredReciprocalCheckpoint::decode(inner).map_err(Error::Nested)?;
        Ok(Self {
            authored,
            gate,
            state,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_reciprocal_program::AuthoredReciprocalProgram,
        chest_wall_mechanics::ChestWallMechanics, closed_compliant_pair::ClosedCompliantPair,
    };
    use RegulatedReciprocalCheckpointError as Error;

    const SOURCE: &[u8] = b"p01-reciprocal-program-v1\r\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\r\n100\t1.0\t-0\t0\t0\r\n250\t0\t1\t1\t2e0";

    fn branch() -> ChestWallReciprocalPair {
        let mut model = ChestWallReciprocalPair::new(
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap(),
            ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap(),
            100.0,
        )
        .unwrap();
        let first = AuthoredReciprocalProgram::parse(SOURCE).unwrap().steps()[0];
        model
            .advance(first.duration, first.held, first.return_ml_per_s)
            .unwrap();
        model
    }

    #[test]
    fn exact_gate_and_nested_source_state_round_trip_for_both_labels() {
        let model = branch();
        for (state_byte, state, gate) in [
            (
                0,
                GateState::Idle,
                ReciprocalVolumeGate::new(-0.0, 0.5, 0.0).unwrap(),
            ),
            (
                1,
                GateState::Engaged,
                ReciprocalVolumeGate::new(-1.0, -0.0, 0.2).unwrap(),
            ),
        ] {
            let expected =
                RegulatedReciprocalCheckpoint::new(SOURCE, 1, &model, gate, state).unwrap();
            let bytes = expected.encode();
            assert_eq!(bytes[32], state_byte);
            let restored = RegulatedReciprocalCheckpoint::decode(&bytes).unwrap();
            assert_eq!(restored.source(), SOURCE);
            assert_eq!(restored.completed(), 1);
            assert_eq!(restored.state(), state);
            assert_eq!(
                restored.gate().parameters().map(f64::to_bits),
                gate.parameters().map(f64::to_bits)
            );
            assert_eq!(
                restored.model().encode_checkpoint(),
                model.encode_checkpoint()
            );
            assert_eq!(restored.encode(), bytes);
        }
    }

    #[test]
    fn refuses_bad_state_noncanonical_correction_and_invalid_threshold() {
        let gate = ReciprocalVolumeGate::new(-0.0, 0.5, 0.0).unwrap();
        let valid = RegulatedReciprocalCheckpoint::new(SOURCE, 1, &branch(), gate, GateState::Idle)
            .unwrap()
            .encode();
        let mut bytes = valid.clone();
        bytes[32] = 2;
        assert_eq!(
            RegulatedReciprocalCheckpoint::decode(&bytes),
            Err(Error::GateState)
        );
        bytes = valid.clone();
        bytes[24..32].copy_from_slice(&(-0.0_f64).to_bits().to_le_bytes());
        assert_eq!(
            RegulatedReciprocalCheckpoint::decode(&bytes),
            Err(Error::NonCanonicalGate)
        );
        bytes = valid;
        bytes[8..16].copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
        assert_eq!(
            RegulatedReciprocalCheckpoint::decode(&bytes),
            Err(Error::Gate(ReciprocalVolumeGateError::Thresholds))
        );
    }

    #[test]
    fn refuses_truncation_trailing_unknown_version_and_corrupt_nested_shape() {
        let gate = ReciprocalVolumeGate::new(-0.5, 0.5, 0.1).unwrap();
        let valid =
            RegulatedReciprocalCheckpoint::new(SOURCE, 1, &branch(), gate, GateState::Engaged)
                .unwrap()
                .encode();
        for end in 0..valid.len() {
            assert!(RegulatedReciprocalCheckpoint::decode(&valid[..end]).is_err());
        }
        let mut bytes = valid.clone();
        bytes.push(0);
        assert!(matches!(
            RegulatedReciprocalCheckpoint::decode(&bytes),
            Err(Error::Nested(_))
        ));
        bytes = valid.clone();
        bytes[7] = b'2';
        assert_eq!(
            RegulatedReciprocalCheckpoint::decode(&bytes),
            Err(Error::MagicOrVersion)
        );
        bytes = valid;
        bytes[HEADER_LEN] = b'X';
        assert!(matches!(
            RegulatedReciprocalCheckpoint::decode(&bytes),
            Err(Error::Nested(_))
        ));
        let oversized = vec![0; REGULATED_RECIPROCAL_CHECKPOINT_MAX_LEN + 1];
        assert_eq!(
            RegulatedReciprocalCheckpoint::decode(&oversized),
            Err(Error::Length)
        );
    }
}
