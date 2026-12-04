//! An explicitly imposed pressure boundary, not a physiological pressure
//! estimate. Inputs can be expressed in one gauge reference without
//! treating the pressure inside a liquid or airway as a transmural one.
//!
//! Conversion factors: [NIST SP 811, App. B.9](
//! https://www.nist.gov/pml/special-publication-811/nist-guide-si-appendix-b-conversion-factors/nist-guide-si-appendix-b9).
//! The liquid column factor uses NIST's displayed precision.

use crate::respiratory_mechanics::{HeldAirwayPressure, MechanicsError};

const PA_PER_CMH2O: f64 = 98.0665;
const PA_PER_MMHG: f64 = 133.3224;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GaugeError {
    NonFinite,
    Airway(MechanicsError),
}

/// Signed gauge pressure in pascals. All compared values must share a
/// reference; no atmospheric offset is implicitly applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GaugePressurePa(f64);

impl GaugePressurePa {
    pub fn from_pa(pa: f64) -> Result<Self, GaugeError> {
        pa.is_finite()
            .then_some(Self(pa))
            .ok_or(GaugeError::NonFinite)
    }

    pub fn from_mmhg(value: f64) -> Result<Self, GaugeError> {
        Self::from_pa(value * PA_PER_MMHG)
    }

    pub fn from_cmh2o(value: f64) -> Result<Self, GaugeError> {
        Self::from_pa(value * PA_PER_CMH2O)
    }

    pub const fn pascals(self) -> f64 {
        self.0
    }

    pub fn inside_minus_outside(self, outside: Self) -> Result<Self, GaugeError> {
        Self::from_pa(self.0 - outside.0)
    }

    pub fn airway_relative_to(self, outside: Self) -> Result<HeldAirwayPressure, GaugeError> {
        HeldAirwayPressure::from_cmh2o(self.inside_minus_outside(outside)?.0 / PA_PER_CMH2O)
            .map_err(GaugeError::Airway)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_gauges_cancel_after_explicit_unit_conversions() {
        let c = GaugePressurePa::from_cmh2o(1.0).unwrap();
        let m = GaugePressurePa::from_mmhg(98.0665 / 133.3224).unwrap();
        assert_eq!(c.pascals(), 98.0665);
        assert!(c.airway_relative_to(m).unwrap().get().abs() < 1e-14);
        assert_eq!(GaugePressurePa::from_mmhg(1.0).unwrap().pascals(), 133.3224);
    }

    #[test]
    fn negative_transmural_difference_and_overflow_have_distinct_results() {
        let inside = GaugePressurePa::from_cmh2o(1.0).unwrap();
        let outside = GaugePressurePa::from_cmh2o(2.0).unwrap();
        assert_eq!(inside.airway_relative_to(outside).unwrap().get(), -1.0);
        let max = GaugePressurePa::from_pa(f64::MAX).unwrap();
        let min = GaugePressurePa::from_pa(-f64::MAX).unwrap();
        assert_eq!(max.inside_minus_outside(min), Err(GaugeError::NonFinite));
        assert_eq!(
            GaugePressurePa::from_mmhg(f64::MAX),
            Err(GaugeError::NonFinite)
        );
    }
}
