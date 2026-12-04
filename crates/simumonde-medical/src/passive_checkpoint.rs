//! Fixed-size checkpoint for the fictional coupled passive demonstration.
//!
//! V1 begins with eight ASCII magic/version bytes, then ten little-endian
//! 64-bit words: elapsed milliseconds; hydraulic downstream pressure,
//! compliance, resistance and excess stored volume; respiratory resistance,
//! compliance and volume excursion; and air and fluid inventories.
//! Float words preserve IEEE-754 bits in all accepted states, including
//! signed zero in the respiratory volume. Derived pressure and flow are
//! revalidated on decode, not independently restorable. The next held
//! input is external and must be supplied again by the caller.
//! No authenticity, file I/O, or clinical interpretation is provided.

use crate::arterial_reservoir::{
    ArterialReservoir, ComplianceMlPerMmhg, PressureMmhg, ReservoirError, ResistanceMmhgSPerMl,
    VolumeMl,
};
use crate::coupled_passive::CoupledPassive;
use crate::exchange_contract::{ExchangeStores, Nanomoles};
use crate::respiratory_mechanics::{MechanicsError, PassiveCompartment, PassiveRc};
use crate::units::ElapsedMs;

const MAGIC: &[u8; 8] = b"SMPASV01";
/// Exact byte count for a V1 coupled-passive checkpoint.
pub const PASSIVE_CHECKPOINT_LEN: usize = MAGIC.len() + 10 * 8;

/// Invalid or unsupported checkpoint.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassiveCheckpointError {
    Length,
    MagicOrVersion,
    Hydraulic(ReservoirError),
    Respiratory(MechanicsError),
    NonCanonical,
}

impl CoupledPassive {
    /// Capture the current validated state without changing the model.
    #[must_use]
    pub fn encode_checkpoint(&self) -> [u8; PASSIVE_CHECKPOINT_LEN] {
        let (reservoir, respiratory, exchange) = self.checkpoint_parts();
        let hydraulic_state = reservoir.state();
        let (downstream, hydraulic_compliance, hydraulic_resistance) =
            reservoir.checkpoint_configuration();
        let (respiratory_resistance, respiratory_compliance) =
            respiratory.checkpoint_configuration();
        let values = [
            hydraulic_state.elapsed.as_millis(),
            downstream.get().to_bits(),
            hydraulic_compliance.get().to_bits(),
            hydraulic_resistance.get().to_bits(),
            hydraulic_state.excess_volume.get().to_bits(),
            respiratory_resistance.to_bits(),
            respiratory_compliance.to_bits(),
            respiratory.volume_excursion_l().to_bits(),
            exchange.air().get(),
            exchange.fluid().get(),
        ];

        let mut bytes = [0; PASSIVE_CHECKPOINT_LEN];
        bytes[..MAGIC.len()].copy_from_slice(MAGIC);
        for (out, value) in bytes[MAGIC.len()..].chunks_exact_mut(8).zip(values) {
            out.copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    /// Restore a fresh model only from an exact, validated V1 checkpoint.
    pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, PassiveCheckpointError> {
        use PassiveCheckpointError::{Hydraulic, Respiratory};

        let (magic, fields) = bytes
            .split_first_chunk::<8>()
            .ok_or(PassiveCheckpointError::Length)?;
        if bytes.len() != PASSIVE_CHECKPOINT_LEN {
            return Err(PassiveCheckpointError::Length);
        }
        if magic != MAGIC {
            return Err(PassiveCheckpointError::MagicOrVersion);
        }

        let mut words = [0; 10];
        for (word, field) in words.iter_mut().zip(fields.chunks_exact(8)) {
            let raw = <[u8; 8]>::try_from(field).map_err(|_| PassiveCheckpointError::Length)?;
            *word = u64::from_le_bytes(raw);
        }
        let [
            elapsed,
            downstream,
            compliance,
            resistance,
            volume,
            airway_r,
            airway_c,
            excursion,
            air,
            fluid,
        ] = words;
        let reservoir = ArterialReservoir::new(
            PressureMmhg::new(f64::from_bits(downstream)).map_err(Hydraulic)?,
            ComplianceMlPerMmhg::new(f64::from_bits(compliance)).map_err(Hydraulic)?,
            ResistanceMmhgSPerMl::new(f64::from_bits(resistance)).map_err(Hydraulic)?,
            VolumeMl::new(f64::from_bits(volume)).map_err(Hydraulic)?,
        )
        .map_err(Hydraulic)?
        .with_checkpoint_elapsed(ElapsedMs::from_millis(elapsed));
        let respiratory_parameters =
            PassiveRc::new(f64::from_bits(airway_r), f64::from_bits(airway_c))
                .map_err(Respiratory)?;
        let respiratory =
            PassiveCompartment::new(respiratory_parameters, f64::from_bits(excursion))
                .map_err(Respiratory)?;
        let model = Self::from_checkpoint_parts(
            reservoir,
            respiratory,
            ExchangeStores::new(Nanomoles::new(air), Nanomoles::new(fluid)),
        );
        // Model constructors canonicalize hydraulic negative zero and
        // preserve signed respiratory excursion. Reject noncanonical input
        // instead of silently rewriting a decoded bit pattern.
        if model.encode_checkpoint() != bytes {
            return Err(PassiveCheckpointError::NonCanonical);
        }
        Ok(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arterial_reservoir::FlowMlPerS;
    use crate::coupled_passive::PassiveInput;
    use crate::exchange_contract::ExchangeDirection;
    use crate::respiratory_mechanics::HeldAirwayPressure;
    use crate::units::StepMs;

    fn start(excursion: f64) -> CoupledPassive {
        let reservoir = ArterialReservoir::new(
            PressureMmhg::new(1.0).unwrap(),
            ComplianceMlPerMmhg::new(2.0).unwrap(),
            ResistanceMmhgSPerMl::new(3.0).unwrap(),
            VolumeMl::new(0.0).unwrap(),
        )
        .unwrap();
        let respiration =
            PassiveCompartment::new(PassiveRc::new(2.0, 3.0).unwrap(), excursion).unwrap();
        let stores = ExchangeStores::new(Nanomoles::new(10), Nanomoles::new(3));
        CoupledPassive::new(Some(reservoir), Some(respiration), Some(stores)).unwrap()
    }

    fn input(ms: u64) -> PassiveInput {
        PassiveInput {
            duration: StepMs::from_millis(ms).unwrap(),
            airway: HeldAirwayPressure::from_cmh2o(2.0).unwrap(),
            hydraulic_inflow: FlowMlPerS::new(1.0).unwrap(),
            transfer_direction: ExchangeDirection::AirToFluid,
            transfer_amount: Nanomoles::new(1),
        }
    }

    #[test]
    fn exact_bytes_round_trip_both_respiratory_zero_signs() {
        for zero in [0.0, -0.0] {
            let start = start(zero);
            let bytes = start.encode_checkpoint();
            let recovered = CoupledPassive::decode_checkpoint(&bytes).unwrap();
            assert_eq!(start, recovered);
            assert_eq!(
                recovered.respiratory_volume_excursion_l().to_bits(),
                zero.to_bits()
            );
            assert_eq!(recovered.encode_checkpoint(), bytes);
        }
    }

    #[test]
    fn resumed_matches_uninterrupted_at_nonzero_frontier() {
        let mut continuous = start(-1.0);
        continuous.advance(input(123)).unwrap();
        let mut resumed =
            CoupledPassive::decode_checkpoint(&continuous.encode_checkpoint()).unwrap();
        assert_eq!(resumed, continuous);
        assert_eq!(resumed.hydraulic_state().elapsed.as_millis(), 123);
        assert_eq!(continuous.advance(input(456)), resumed.advance(input(456)));
        assert_eq!(resumed.encode_checkpoint(), continuous.encode_checkpoint());
    }

    #[test]
    fn rejects_wrong_size_version_and_invalid_words() {
        let good = start(0.0).encode_checkpoint();
        for length in 0..good.len() {
            assert_eq!(
                CoupledPassive::decode_checkpoint(&good[..length]),
                Err(PassiveCheckpointError::Length)
            );
        }
        let mut trailing = good.to_vec();
        trailing.push(0);
        assert_eq!(
            CoupledPassive::decode_checkpoint(&trailing),
            Err(PassiveCheckpointError::Length)
        );
        let mut wrong = good;
        wrong[7] = b'2';
        assert_eq!(
            CoupledPassive::decode_checkpoint(&wrong),
            Err(PassiveCheckpointError::MagicOrVersion)
        );
        wrong = good;
        wrong[..8].copy_from_slice(b"UNKNOWNA");
        assert_eq!(
            CoupledPassive::decode_checkpoint(&wrong),
            Err(PassiveCheckpointError::MagicOrVersion)
        );

        for (word, value, error) in [
            (1, -0.0, PassiveCheckpointError::NonCanonical),
            (
                2,
                0.0,
                PassiveCheckpointError::Hydraulic(ReservoirError::InvalidQuantity),
            ),
            (
                4,
                f64::NAN,
                PassiveCheckpointError::Hydraulic(ReservoirError::InvalidQuantity),
            ),
            (
                7,
                f64::INFINITY,
                PassiveCheckpointError::Respiratory(MechanicsError::InitialVolume),
            ),
        ] {
            let mut bad = good;
            let at = 8 + word * 8;
            bad[at..at + 8].copy_from_slice(&value.to_bits().to_le_bytes());
            assert_eq!(CoupledPassive::decode_checkpoint(&bad), Err(error));
        }
    }
}
