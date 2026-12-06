//! Versioned caller-controlled setup for the optional passive numerical
//! reference, with explicit unit groups and no person-related fields.
use crate::{
    checkpoint_file::{CheckpointFileError, read_bounded_regular},
    chest_wall_closed_system::ChestWallClosedError,
    chest_wall_mechanics::{ChestWallError, ChestWallMechanics},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
};
use std::path::Path;

pub const JOINT_SETUP_SCHEMA: &str = "simumonde-joint-setup-v1";
pub const MAX_JOINT_SETUP_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JointSetupError {
    Source,
    Header,
    Row { line: usize },
    Air(ChestWallError),
    Liquid(ClosedCompliantPairError),
    Joint(ChestWallClosedError),
}

#[derive(Debug)]
pub enum JointSetupFileError {
    Read(CheckpointFileError),
    Setup(JointSetupError),
}

fn row<const N: usize>(
    text: Option<&str>,
    label: &str,
    line: usize,
) -> Result<[f64; N], JointSetupError> {
    let bad = JointSetupError::Row { line };
    let mut fields = text.ok_or(bad)?.split('\t');
    if fields.next() != Some(label) {
        return Err(bad);
    }
    let mut values = [0.0; N];
    for out in &mut values {
        let v = fields
            .next()
            .filter(|x| !x.is_empty() && x.len() <= 64)
            .ok_or(bad)?;
        let value: f64 = v.parse().map_err(|_| bad)?;
        if !value.is_finite() {
            return Err(bad);
        }
        *out = value;
    }
    if fields.next().is_some() {
        return Err(bad);
    }
    Ok(values)
}

/// Decode exactly one validated zero-time initial state. This accepts the
/// published artificial model coefficients, not a medical profile or dose.
pub fn parse_joint_setup(bytes: &[u8]) -> Result<ChestWallReciprocalPair, JointSetupError> {
    use JointSetupError as E;
    if !bytes.is_ascii() || bytes.len() > MAX_JOINT_SETUP_BYTES {
        return Err(E::Source);
    }
    let mut lines = core::str::from_utf8(bytes).map_err(|_| E::Source)?.lines();
    if lines.next() != Some(JOINT_SETUP_SCHEMA) {
        return Err(E::Header);
    }
    let [r0, r1, c0, c1, cw, v0, v1] = row(lines.next(), "wall-cmH2O-L", 2)?;
    let [a, b, ca, cb, g, reference] = row(lines.next(), "liquid-Pa-mL", 3)?;
    if lines.next().is_some() {
        return Err(E::Source);
    }
    let air = ChestWallMechanics::new([r0, r1], [c0, c1], cw, [v0, v1]).map_err(E::Air)?;
    let liquid = ClosedCompliantPair::new(a, b, ca, cb, g).map_err(E::Liquid)?;
    ChestWallReciprocalPair::new(air, liquid, reference).map_err(E::Joint)
}

/// Read a bounded regular setup file without modifying it.
pub fn read_joint_setup(path: &Path) -> Result<ChestWallReciprocalPair, JointSetupFileError> {
    let bytes =
        read_bounded_regular(path, MAX_JOINT_SETUP_BYTES).map_err(JointSetupFileError::Read)?;
    parse_joint_setup(&bytes).map_err(JointSetupFileError::Setup)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &[u8] = b"simumonde-joint-setup-v1\nwall-cmH2O-L\t1\t2\t3\t4\t2\t-0\t0.25\nliquid-Pa-mL\t600\t400\t3\t4\t0.5\t650\n";

    #[test]
    fn caller_setup_preserves_a_valid_asymmetric_zero_time_state() {
        let setup = parse_joint_setup(SOURCE).unwrap();
        let cover = ChestWallReciprocalPair::new(
            ChestWallMechanics::new([1.0, 2.0], [3.0, 4.0], 2.0, [-0.0, 0.25]).unwrap(),
            ClosedCompliantPair::new(600.0, 400.0, 3.0, 4.0, 0.5).unwrap(),
            650.0,
        )
        .unwrap();
        assert_eq!(setup.elapsed_ms(), 0);
        assert_eq!(setup.encode_checkpoint(), cover.encode_checkpoint());
    }

    #[test]
    fn setup_refuses_wrong_unit_group_extra_fields_and_non_finite_values() {
        let s = String::from_utf8_lossy(SOURCE);
        for malformed in [
            s.replace("wall-cmH2O-L", "wall-Pa-L"),
            s.replace("650\n", "650\tnull\n"),
            s.replace("0.25", "NaN"),
            s.replace("\t600", "\t-60"),
            format!("{s}user-tag\t1\n"),
            format!("{s}{}", " ".repeat(MAX_JOINT_SETUP_BYTES)),
        ] {
            assert!(parse_joint_setup(malformed.as_bytes()).is_err());
        }
    }
}
