//! Compact exact record for the fictional integrated mechanical/inert owner.
//!
//! V1 begins with `SMRITV01`, then the exact 120-byte reciprocal model
//! record, then little-endian IEEE-754 words for inert total and A amount.
//! B and the tracer clock are derived from that authoritative state.
//! This is not authentication; the caller must verify any expected prefix.

use crate::{
    chest_wall_reciprocal_checkpoint::{RECIPROCAL_CHECKPOINT_LEN, ReciprocalCheckpointError},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    reciprocal_inert_trial::{ReciprocalInertTrial, ReciprocalInertTrialError},
    steady_inert_circulation::{SteadyInertCirculation, SteadyInertCirculationError},
    units::ElapsedMs,
};

const MAGIC: &[u8; 8] = b"SMRITV01";
const TRACER_START: usize = MAGIC.len() + RECIPROCAL_CHECKPOINT_LEN;

/// Exact number of bytes occupied by a V1 integrated trial checkpoint.
pub const RECIPROCAL_INERT_CHECKPOINT_LEN: usize = 144;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReciprocalInertCheckpointError {
    Length,
    MagicOrVersion,
    Mechanics(ReciprocalCheckpointError),
    Tracer(SteadyInertCirculationError),
    Assembly(ReciprocalInertTrialError),
    NonCanonical,
}

impl ReciprocalInertTrial {
    /// Capture the validated native state without changing the owner.
    #[must_use]
    pub fn encode_checkpoint(&self) -> [u8; RECIPROCAL_INERT_CHECKPOINT_LEN] {
        let (pair, tracer) = self.checkpoint_parts();
        let mut bytes = [0; RECIPROCAL_INERT_CHECKPOINT_LEN];
        bytes[..MAGIC.len()].copy_from_slice(MAGIC);
        bytes[MAGIC.len()..TRACER_START].copy_from_slice(&pair.encode_checkpoint());
        bytes[TRACER_START..TRACER_START + 8]
            .copy_from_slice(&tracer.total_amount().to_bits().to_le_bytes());
        bytes[TRACER_START + 8..].copy_from_slice(&tracer.amounts()[0].to_bits().to_le_bytes());
        bytes
    }

    /// Restore a fresh integrated owner from exactly one canonical record.
    pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, ReciprocalInertCheckpointError> {
        use ReciprocalInertCheckpointError as Error;

        if bytes.len() != RECIPROCAL_INERT_CHECKPOINT_LEN {
            return Err(Error::Length);
        }
        if &bytes[..MAGIC.len()] != MAGIC {
            return Err(Error::MagicOrVersion);
        }
        let pair = ChestWallReciprocalPair::decode_checkpoint(&bytes[MAGIC.len()..TRACER_START])
            .map_err(Error::Mechanics)?;
        let (total, a) = bytes[TRACER_START..]
            .split_first_chunk::<8>()
            .ok_or(Error::Length)?;
        let a = <[u8; 8]>::try_from(a).map_err(|_| Error::Length)?;
        let tracer = SteadyInertCirculation::from_checkpoint_values(
            f64::from_bits(u64::from_le_bytes(*total)),
            f64::from_bits(u64::from_le_bytes(a)),
            ElapsedMs::from_millis(pair.elapsed_ms()),
        )
        .map_err(Error::Tracer)?;
        let owner = Self::new(pair, tracer).map_err(Error::Assembly)?;
        if owner.encode_checkpoint() != bytes {
            return Err(Error::NonCanonical);
        }
        Ok(owner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_closed_system::HeldChestWallPhase, chest_wall_mechanics::ChestWallMechanics,
        closed_compliant_pair::ClosedCompliantPair, respiratory_mechanics::HeldAirwayPressure,
        shared_gauge_pressure::GaugePressurePa, units::StepMs,
    };
    use ReciprocalInertCheckpointError as Error;

    fn start() -> ReciprocalInertTrial {
        let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let liquid = ClosedCompliantPair::new(120.0, 80.0, 1.0, 1.0, 0.5).unwrap();
        let pair = ChestWallReciprocalPair::new(air, liquid, 120.0).unwrap();
        ReciprocalInertTrial::new(pair, SteadyInertCirculation::new(100.0, 0.0).unwrap()).unwrap()
    }

    fn advance(trial: &mut ReciprocalInertTrial, ms: u64, pressure: f64, returned: f64) {
        trial
            .advance(
                StepMs::from_millis(ms).unwrap(),
                HeldChestWallPhase {
                    airway: HeldAirwayPressure::from_cmh2o(pressure).unwrap(),
                    muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
                    external_b: GaugePressurePa::from_pa(0.0).unwrap(),
                },
                returned,
            )
            .unwrap();
    }

    #[test]
    fn exact_record_preserves_one_total_and_actual_split_continuation() {
        let phases = [(100, 1.0, 20.0), (450, 0.5, 20.0), (150, -0.25, 4.0)];
        let mut continuous = start();
        for (ms, pressure, flow) in phases {
            advance(&mut continuous, ms, pressure, flow);
        }
        for split in [1, 2] {
            let mut prefix = start();
            for &(ms, pressure, flow) in &phases[..split] {
                advance(&mut prefix, ms, pressure, flow);
            }
            let bytes = prefix.encode_checkpoint();
            assert_eq!(bytes.len(), RECIPROCAL_INERT_CHECKPOINT_LEN);
            assert_eq!(&bytes[..8], MAGIC);
            assert_eq!(
                &bytes[TRACER_START..TRACER_START + 8],
                &100_f64.to_bits().to_le_bytes()
            );
            let mut resumed = ReciprocalInertTrial::decode_checkpoint(&bytes).unwrap();
            assert_eq!(resumed, prefix);
            assert_eq!(resumed.encode_checkpoint(), bytes);
            for &(ms, pressure, flow) in &phases[split..] {
                advance(&mut resumed, ms, pressure, flow);
            }
            assert_eq!(resumed.encode_checkpoint(), continuous.encode_checkpoint());
        }
    }

    #[test]
    fn exact_shape_and_noncanonical_or_out_of_range_tracer_are_refused() {
        let valid = start().encode_checkpoint();
        for size in 0..valid.len() {
            assert_eq!(
                ReciprocalInertTrial::decode_checkpoint(&valid[..size]),
                Err(Error::Length)
            );
        }
        let mut trailing = valid.to_vec();
        trailing.push(0);
        assert_eq!(
            ReciprocalInertTrial::decode_checkpoint(&trailing),
            Err(Error::Length)
        );
        let mut version = valid;
        version[7] = b'2';
        assert_eq!(
            ReciprocalInertTrial::decode_checkpoint(&version),
            Err(Error::MagicOrVersion)
        );
        version = valid;
        version[8] ^= 1;
        assert_eq!(
            ReciprocalInertTrial::decode_checkpoint(&version),
            Err(Error::Mechanics(ReciprocalCheckpointError::MagicOrVersion))
        );
        for (offset, value, error) in [
            (
                TRACER_START,
                f64::NAN,
                Error::Tracer(SteadyInertCirculationError::Total),
            ),
            (
                TRACER_START + 8,
                101.0,
                Error::Tracer(SteadyInertCirculationError::Amount { index: 0 }),
            ),
            (TRACER_START + 8, -0.0, Error::NonCanonical),
        ] {
            let mut bytes = valid;
            bytes[offset..offset + 8].copy_from_slice(&value.to_bits().to_le_bytes());
            assert_eq!(ReciprocalInertTrial::decode_checkpoint(&bytes), Err(error));
        }
    }
}
