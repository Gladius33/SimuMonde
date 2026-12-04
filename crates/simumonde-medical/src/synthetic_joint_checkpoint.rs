//! Strict V1 joint checkpoint: magic, elapsed milliseconds, two ordered
//! (resistance, compliance, excursion) triples and one arterial
//! (downstream, compliance, resistance, volume, proximal impedance) tuple.
//! Unsigned integers and IEEE-754 fields use little-endian bytes. The single
//! saved clock restores both components to an equal committed frontier,
//! and the restored excursions drive the next fictional coupling decision.
//! The caller still supplies the future phase inputs and coupling law.
//! This is an exact state record, not authentication or proof of its history.

use std::path::Path;

use crate::{
    arterial_rcr::{ArterialRcr, ArterialRcrError},
    checkpoint_file::{CheckpointFileError, read_bounded_regular, write_new_record},
    parallel_respiration::ParallelRespiration,
    respiratory_mechanics::MechanicsError,
    synthetic_cardiorespiratory::{SyntheticCardiorespiratory, SyntheticCardiorespiratoryError},
    units::ElapsedMs,
};

const MAGIC: &[u8; 8] = b"SMJCPV01";
pub const JOINT_CHECKPOINT_LEN: usize = MAGIC.len() + 12 * 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JointCheckpointError {
    Length,
    MagicOrVersion,
    Noncanonical,
    Respiratory(MechanicsError),
    Arterial(ArterialRcrError),
    Joint(SyntheticCardiorespiratoryError),
}

#[derive(Debug)]
pub enum JointCheckpointFileError {
    File(CheckpointFileError),
    Record(JointCheckpointError),
}

impl SyntheticCardiorespiratory {
    #[must_use]
    pub fn encode_checkpoint(&self) -> [u8; JOINT_CHECKPOINT_LEN] {
        let (resp, art) = self.checkpoint_parts();
        let fields = [self.elapsed_ms()]
            .into_iter()
            .chain(resp.checkpoint_values().into_iter().map(f64::to_bits))
            .chain(art.checkpoint_values().into_iter().map(f64::to_bits));
        let mut bytes = [0; JOINT_CHECKPOINT_LEN];
        bytes[..MAGIC.len()].copy_from_slice(MAGIC);
        for (out, field) in bytes[MAGIC.len()..].chunks_exact_mut(8).zip(fields) {
            out.copy_from_slice(&field.to_le_bytes());
        }
        bytes
    }

    pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, JointCheckpointError> {
        use JointCheckpointError as Error;

        if bytes.len() != JOINT_CHECKPOINT_LEN {
            return Err(Error::Length);
        }
        let (magic, fields) = bytes.split_first_chunk::<8>().ok_or(Error::Length)?;
        if magic != MAGIC {
            return Err(Error::MagicOrVersion);
        }
        let (frontier, fields) = fields.split_first_chunk::<8>().ok_or(Error::Length)?;
        let elapsed = ElapsedMs::from_millis(u64::from_le_bytes(*frontier));
        let (resp, art) = fields.split_at(6 * 8);
        let respiration = ParallelRespiration::from_checkpoint_values(elapsed, float_values(resp))
            .map_err(Error::Respiratory)?;
        let arterial = ArterialRcr::from_checkpoint_values(elapsed, float_values(art))
            .map_err(Error::Arterial)?;
        let model = Self::new(respiration, arterial).map_err(Error::Joint)?;
        // Some typed constructors canonicalize nonnegative zero. Reject a
        // raw representation that would not survive an exact round trip.
        if model.encode_checkpoint() != bytes {
            return Err(Error::Noncanonical);
        }
        Ok(model)
    }

    /// Publish at a new path only. Same-directory hard links must be
    /// supported. This does not claim power-loss durability.
    pub fn save_new_checkpoint(&self, path: &Path) -> Result<(), JointCheckpointFileError> {
        write_new_record(path, &self.encode_checkpoint()).map_err(JointCheckpointFileError::File)
    }

    /// Restore one bounded fixed-size record without altering its file.
    pub fn load_checkpoint(path: &Path) -> Result<Self, JointCheckpointFileError> {
        let raw = read_bounded_regular(path, JOINT_CHECKPOINT_LEN)
            .map_err(JointCheckpointFileError::File)?;
        Self::decode_checkpoint(&raw).map_err(JointCheckpointFileError::Record)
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
        arterial_reservoir::FlowMlPerS, respiratory_mechanics::HeldAirwayPressure,
        synthetic_air_liquid_coupling::SyntheticCouplingLaw, units::StepMs,
    };

    fn initial() -> SyntheticCardiorespiratory {
        let elapsed = ElapsedMs::ZERO;
        let resp =
            ParallelRespiration::from_checkpoint_values(elapsed, [1.0, 2.0, -0.0, 2.0, 1.0, 0.0])
                .unwrap();
        let art = ArterialRcr::from_checkpoint_values(elapsed, [1.0, 2.0, 1.0, 8.0, 0.5]).unwrap();
        SyntheticCardiorespiratory::new(resp, art).unwrap()
    }

    #[test]
    fn restored_storage_and_committed_excursions_reproduce_actual_next_phase() {
        let mut live = initial();
        let initial_bytes = live.encode_checkpoint();
        assert_eq!(initial_bytes[32..40], (-0.0_f64).to_le_bytes());
        assert_eq!(
            SyntheticCardiorespiratory::decode_checkpoint(&initial_bytes)
                .unwrap()
                .encode_checkpoint(),
            initial_bytes
        );
        let duration = StepMs::from_millis(222).unwrap();
        let pressure = HeldAirwayPressure::from_cmh2o(2.0).unwrap();
        let flow = FlowMlPerS::new(4.0).unwrap();
        let law = SyntheticCouplingLaw::new(1.0, flow).unwrap();
        live.advance(duration, pressure, flow, law).unwrap();
        let raw = live.encode_checkpoint();
        let mut restored = SyntheticCardiorespiratory::decode_checkpoint(&raw).unwrap();
        assert_eq!(restored.encode_checkpoint(), raw);
        let expected = live.advance(duration, pressure, flow, law).unwrap();
        assert!(expected.coupling.prior_total_excursion_l > 0.0);
        assert!(expected.coupling.reduction.get() > 0.0);
        assert_eq!(
            restored.advance(duration, pressure, flow, law).unwrap(),
            expected
        );
        assert_eq!(restored.encode_checkpoint(), live.encode_checkpoint());
    }

    #[test]
    fn record_shape_and_model_validation_is_strict() {
        let valid = initial().encode_checkpoint();
        assert_eq!(
            SyntheticCardiorespiratory::decode_checkpoint(&valid[..valid.len() - 1]),
            Err(JointCheckpointError::Length)
        );
        assert_eq!(
            SyntheticCardiorespiratory::decode_checkpoint(&[valid.as_slice(), &[0]].concat()),
            Err(JointCheckpointError::Length)
        );
        let mut wrong_magic = valid;
        wrong_magic[7] = b'2';
        assert_eq!(
            SyntheticCardiorespiratory::decode_checkpoint(&wrong_magic),
            Err(JointCheckpointError::MagicOrVersion)
        );
        let mut noncanonical = valid;
        noncanonical[64..72].copy_from_slice(&(-0.0_f64).to_le_bytes());
        assert_eq!(
            SyntheticCardiorespiratory::decode_checkpoint(&noncanonical),
            Err(JointCheckpointError::Noncanonical),
        );
        let mut bad_parameters = valid;
        bad_parameters[16..24].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(matches!(
            SyntheticCardiorespiratory::decode_checkpoint(&bad_parameters),
            Err(JointCheckpointError::Respiratory(_))
        ));
        bad_parameters = valid;
        bad_parameters[96..104].copy_from_slice(&(-1.0_f64).to_le_bytes());
        assert_eq!(
            SyntheticCardiorespiratory::decode_checkpoint(&bad_parameters),
            Err(JointCheckpointError::Arterial(
                ArterialRcrError::InvalidImpedance
            ))
        );
    }

    #[test]
    fn file_api_preserves_existing_destination_and_rejects_trailing_data() {
        let p =
            std::env::temp_dir().join(format!("simumonde-joint-record-{}.bin", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let model = initial();
        model.save_new_checkpoint(&p).unwrap();
        assert_eq!(
            SyntheticCardiorespiratory::load_checkpoint(&p)
                .unwrap()
                .encode_checkpoint(),
            model.encode_checkpoint()
        );
        assert!(model.save_new_checkpoint(&p).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), model.encode_checkpoint());
        std::fs::write(&p, [model.encode_checkpoint().as_slice(), &[0]].concat()).unwrap();
        assert!(matches!(
            SyntheticCardiorespiratory::load_checkpoint(&p),
            Err(JointCheckpointFileError::Record(
                JointCheckpointError::Length
            ))
        ));
        std::fs::remove_file(&p).unwrap();
    }
}
