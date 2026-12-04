//! Strict state format for the fictional reciprocal model. Layout:
//! `SMRPCV01`, then one little-endian u64 clock and thirteen little-endian
//! IEEE-754 fields: seven wall fields, five liquid owner fields, one
//! reference liquid volume. No future inputs or history are stored.
//! A structurally valid record is not an authenticated or expected prefix.

use crate::{
    chest_wall_closed_system::ChestWallClosedError,
    chest_wall_mechanics::{ChestWallError, ChestWallMechanics},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    units::ElapsedMs,
};

const MAGIC: &[u8; 8] = b"SMRPCV01";
pub const RECIPROCAL_CHECKPOINT_LEN: usize = 120;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReciprocalCheckpointError {
    Length,
    MagicOrVersion,
    Noncanonical,
    Air(ChestWallError),
    Liquid(ClosedCompliantPairError),
    Assembly(ChestWallClosedError),
}

impl ChestWallReciprocalPair {
    /// Preserve the exact committed boundary and reconstructible machine
    /// configuration. This record never contains input data about a person.
    #[must_use]
    pub fn encode_checkpoint(&self) -> [u8; RECIPROCAL_CHECKPOINT_LEN] {
        let (air, liquid, reference) = self.checkpoint_parts();
        let data = [self.elapsed_ms()]
            .into_iter()
            .chain(air.checkpoint_values().into_iter().map(f64::to_bits))
            .chain(liquid.checkpoint_values().into_iter().map(f64::to_bits))
            .chain([reference.to_bits()]);
        let mut bytes = [0; RECIPROCAL_CHECKPOINT_LEN];
        bytes[..8].copy_from_slice(MAGIC);
        for (out, word) in bytes[8..].chunks_exact_mut(8).zip(data) {
            out.copy_from_slice(&word.to_le_bytes());
        }
        bytes
    }

    /// Validate the complete fixed-size record before exposing any new model.
    pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, ReciprocalCheckpointError> {
        use ReciprocalCheckpointError as Error;
        if bytes.len() != RECIPROCAL_CHECKPOINT_LEN {
            return Err(Error::Length);
        }
        let (magic, body) = bytes.split_first_chunk::<8>().ok_or(Error::Length)?;
        if magic != MAGIC {
            return Err(Error::MagicOrVersion);
        }
        let (clock, body) = body.split_first_chunk::<8>().ok_or(Error::Length)?;
        let elapsed = ElapsedMs::from_millis(u64::from_le_bytes(*clock));
        let (air, body) = body.split_at(56);
        let (liquid, reference) = body.split_at(40);
        let [reference] = float_values(reference);
        let air = ChestWallMechanics::from_checkpoint_values(elapsed, float_values(air))
            .map_err(Error::Air)?;
        let liquid = ClosedCompliantPair::from_checkpoint_values(elapsed, float_values(liquid))
            .map_err(Error::Liquid)?;
        let model =
            ChestWallReciprocalPair::new(air, liquid, reference).map_err(Error::Assembly)?;
        if model.encode_checkpoint() != bytes {
            return Err(Error::Noncanonical);
        }
        Ok(model)
    }
}

fn float_values<const N: usize>(bytes: &[u8]) -> [f64; N] {
    let mut values = [0.0; N];
    for (out, field) in values.iter_mut().zip(bytes.chunks_exact(8)) {
        let mut word = [0; 8];
        word.copy_from_slice(field);
        *out = f64::from_bits(u64::from_le_bytes(word));
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_closed_system::HeldChestWallPhase, respiratory_mechanics::HeldAirwayPressure,
        shared_gauge_pressure::GaugePressurePa, units::StepMs,
    };

    pub(super) fn model() -> ChestWallReciprocalPair {
        ChestWallReciprocalPair::new(
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [-0.0, 0.0]).unwrap(),
            ClosedCompliantPair::new(100.0, 100.0, 0.99, 1.01, 0.5).unwrap(),
            100.0,
        )
        .unwrap()
    }
    pub(super) fn phase() -> HeldChestWallPhase {
        HeldChestWallPhase {
            airway: HeldAirwayPressure::from_cmh2o(1.0).unwrap(),
            muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
            external_b: GaugePressurePa::from_pa(0.0).unwrap(),
        }
    }

    #[test]
    fn exact_checkpoint_preserves_signed_air_and_next_reciprocal_state() {
        let mut live = model();
        let start = live.encode_checkpoint();
        assert_eq!(&start[56..64], &(-0.0_f64).to_le_bytes());
        assert_eq!(
            ChestWallReciprocalPair::decode_checkpoint(&start)
                .unwrap()
                .encode_checkpoint(),
            start
        );
        let d = StepMs::from_millis(330).unwrap();
        live.advance(d, phase(), 4.0).unwrap();
        let raw = live.encode_checkpoint();
        let mut loaded = ChestWallReciprocalPair::decode_checkpoint(&raw).unwrap();
        assert_eq!(loaded.encode_checkpoint(), raw);
        assert!(
            live.advance(d, phase(), 2.0)
                .unwrap()
                .held_liquid_displacement_l
                != 0.0
        );
        loaded.advance(d, phase(), 2.0).unwrap();
        assert_eq!(loaded.encode_checkpoint(), live.encode_checkpoint());
    }

    #[test]
    fn rejects_bad_configuration_in_each_owner_and_wrong_record_shape() {
        use ReciprocalCheckpointError as E;
        let raw = model().encode_checkpoint();
        assert_eq!(
            ChestWallReciprocalPair::decode_checkpoint(&raw[..119]),
            Err(E::Length)
        );
        let mut bad = raw;
        bad[7] = b'2';
        assert_eq!(
            ChestWallReciprocalPair::decode_checkpoint(&bad),
            Err(E::MagicOrVersion)
        );
        bad = raw;
        bad[16..24].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(matches!(
            ChestWallReciprocalPair::decode_checkpoint(&bad),
            Err(E::Air(_))
        ));
        bad = raw;
        bad[80..88].copy_from_slice(&300_f64.to_le_bytes());
        assert!(matches!(
            ChestWallReciprocalPair::decode_checkpoint(&bad),
            Err(E::Liquid(_))
        ));
        bad = raw;
        bad[112..120].copy_from_slice(&(-1.0_f64).to_le_bytes());
        assert!(matches!(
            ChestWallReciprocalPair::decode_checkpoint(&bad),
            Err(E::Assembly(_))
        ));
    }
}
