//! Wrap an authored checkpoint with the exact fictional trigger threshold.
//!
//! V1 consists of eight magic/version bytes (`SMTRGV01`), the little-endian
//! `u64` representation of a strictly positive finite threshold, then exactly
//! one encoded authored checkpoint. The nested codec owns all source and
//! model state encoding; there is no duplicate state or separate checksum.
//! This is an in-memory structure, not authentication or proof of a valid
//! trajectory. Callers must still validate or reproduce the causal prefix
//! before continuing. The threshold is part of a fictional demonstration.

use crate::{
    authored_checkpoint::{self, AuthoredCheckpointError, MAX_AUTHORED_CHECKPOINT_BYTES},
    coupled_passive::CoupledPassive,
};

const MAGIC: &[u8; 8] = b"SMTRGV01";
const HEADER_BYTES: usize = MAGIC.len() + 8;
pub const MAX_TRIGGER_CHECKPOINT_BYTES: usize = HEADER_BYTES + MAX_AUTHORED_CHECKPOINT_BYTES;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TriggerCheckpointError {
    Length,
    MagicOrVersion,
    Threshold,
    Authored(AuthoredCheckpointError),
}

/// Structurally validated wrapper with a zero-copy view of the raw program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriggerCheckpoint<'a> {
    pub source: &'a [u8],
    pub threshold: f64,
    pub completed: usize,
    pub state: CoupledPassive,
}

fn threshold_bits(threshold: f64) -> Result<u64, TriggerCheckpointError> {
    if !threshold.is_finite() || threshold <= 0.0 {
        return Err(TriggerCheckpointError::Threshold);
    }
    Ok(threshold.to_bits())
}

pub fn encode(
    source: &[u8],
    threshold: f64,
    completed: usize,
    state: &CoupledPassive,
) -> Result<Vec<u8>, TriggerCheckpointError> {
    let threshold = threshold_bits(threshold)?;
    let nested = authored_checkpoint::encode(source, completed, state)
        .map_err(TriggerCheckpointError::Authored)?;
    let mut output = Vec::with_capacity(HEADER_BYTES + nested.len());
    output.extend_from_slice(MAGIC);
    output.extend_from_slice(&threshold.to_le_bytes());
    output.extend_from_slice(&nested);
    Ok(output)
}

pub fn decode(bytes: &[u8]) -> Result<TriggerCheckpoint<'_>, TriggerCheckpointError> {
    use TriggerCheckpointError as Error;

    if !(HEADER_BYTES..=MAX_TRIGGER_CHECKPOINT_BYTES).contains(&bytes.len()) {
        return Err(Error::Length);
    }
    let (magic, tail) = bytes.split_first_chunk::<8>().ok_or(Error::Length)?;
    if magic != MAGIC {
        return Err(Error::MagicOrVersion);
    }
    let (threshold, nested) = tail.split_first_chunk::<8>().ok_or(Error::Length)?;
    let threshold = f64::from_bits(u64::from_le_bytes(*threshold));
    threshold_bits(threshold)?;
    let decoded = authored_checkpoint::decode(nested).map_err(Error::Authored)?;
    Ok(TriggerCheckpoint {
        source: decoded.program,
        threshold,
        completed: decoded.completed,
        state: decoded.state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        arterial_reservoir::FlowMlPerS,
        authored_program::MAX_AUTHORED_PROGRAM_BYTES,
        authored_runner::{BoundaryStep, run_authored_prefix},
        respiratory_mechanics::HeldAirwayPressure,
        units::StepMs,
    };
    use TriggerCheckpointError as Error;

    const PROGRAM: &[u8] = b"p01-boundary-program-v1\r\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\r\n100\t1\t0\r\n50\t-0\t1\r\n";

    fn state() -> CoupledPassive {
        let steps =
            [(100, 1.0, 0.0), (50, -0.0, 1.0)].map(|(duration, airway, inflow)| BoundaryStep {
                duration: StepMs::from_millis(duration).unwrap(),
                airway: HeldAirwayPressure::from_cmh2o(airway).unwrap(),
                hydraulic_inflow: FlowMlPerS::new(inflow).unwrap(),
            });
        run_authored_prefix(&steps, 1).unwrap().1
    }

    #[test]
    fn exact_threshold_source_and_model_bytes_reuse_nested_codec() {
        let state = state();
        let authored = authored_checkpoint::encode(PROGRAM, 1, &state).unwrap();
        for threshold in [f64::from_bits(1), 0.375, f64::MAX] {
            let bytes = encode(PROGRAM, threshold, 1, &state).unwrap();
            assert_eq!(&bytes[..8], MAGIC);
            assert_eq!(&bytes[8..16], &threshold.to_bits().to_le_bytes());
            assert_eq!(&bytes[HEADER_BYTES..], authored);
            let restored = decode(&bytes).unwrap();
            assert_eq!(restored.source, PROGRAM);
            assert_eq!(restored.threshold.to_bits(), threshold.to_bits());
            assert_eq!(restored.completed, 1);
            assert_eq!(
                restored.state.encode_checkpoint(),
                state.encode_checkpoint()
            );
            assert_eq!(
                encode(
                    restored.source,
                    restored.threshold,
                    restored.completed,
                    &restored.state
                )
                .unwrap(),
                bytes
            );
        }
        let max_source = vec![b'x'; MAX_AUTHORED_PROGRAM_BYTES];
        let largest = encode(&max_source, 1.0, 1, &state).unwrap();
        assert_eq!(largest.len(), MAX_TRIGGER_CHECKPOINT_BYTES);
        assert_eq!(decode(&largest).unwrap().source, max_source);
    }

    #[test]
    fn refuses_bad_threshold_bits_in_both_paths() {
        let state = state();
        let valid = encode(PROGRAM, 1.0, 1, &state).unwrap();
        for bad in [
            0.0_f64,
            -0.0,
            -0.1,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ] {
            assert_eq!(encode(PROGRAM, bad, 1, &state), Err(Error::Threshold));
            let mut mutated = valid.clone();
            mutated[8..16].copy_from_slice(&bad.to_bits().to_le_bytes());
            assert_eq!(decode(&mutated), Err(Error::Threshold));
        }
    }

    #[test]
    fn rejects_wrong_versions_truncation_trailing_nested_and_out_of_bound_data() {
        let state = state();
        let valid = encode(PROGRAM, 0.375, 1, &state).unwrap();
        for prefix in 0..valid.len() {
            assert!(decode(&valid[..prefix]).is_err());
        }
        let mut mutant = valid.clone();
        mutant.push(0);
        assert_eq!(
            decode(&mutant),
            Err(Error::Authored(AuthoredCheckpointError::Length))
        );
        mutant = valid.clone();
        mutant[7] = b'2';
        assert_eq!(decode(&mutant), Err(Error::MagicOrVersion));
        mutant = valid.clone();
        mutant[HEADER_BYTES + 7] = b'2';
        assert_eq!(
            decode(&mutant),
            Err(Error::Authored(AuthoredCheckpointError::MagicOrVersion))
        );
        mutant = valid;
        mutant[HEADER_BYTES + 12..HEADER_BYTES + 14].fill(0);
        assert_eq!(
            decode(&mutant),
            Err(Error::Authored(AuthoredCheckpointError::CompletedIndex))
        );
        assert_eq!(
            encode(PROGRAM, 1.0, 0, &state),
            Err(Error::Authored(AuthoredCheckpointError::CompletedIndex))
        );
        assert_eq!(
            encode(&[], 1.0, 1, &state),
            Err(Error::Authored(AuthoredCheckpointError::ProgramLength))
        );
        assert_eq!(
            decode(&vec![0; MAX_TRIGGER_CHECKPOINT_BYTES + 1]),
            Err(Error::Length)
        );
    }
}
