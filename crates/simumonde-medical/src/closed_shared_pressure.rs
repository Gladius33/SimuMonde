//! Two artificial mechanical branches share the explicitly held external A
//! gauge. The relative airway drive is airway minus A; the closed liquid
//! pair sees external A and B separately. No inferred feedback or physiology.

use crate::{
    closed_compliant_pair::{
        ClosedCompliantPair, ClosedCompliantPairError, ClosedCompliantPairStep,
    },
    parallel_respiration::{
        ParallelRespiration, ParallelRespirationError, ParallelRespirationStep,
    },
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    units::StepMs,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldClosedPressure {
    pub airway: GaugePressurePa,
    pub external_a: GaugePressurePa,
    pub external_b: GaugePressurePa,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosedSharedPressureStep {
    pub respiratory: ParallelRespirationStep,
    pub liquid: ClosedCompliantPairStep,
    pub drive_cmh2o: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClosedSharedPressureError {
    ClockMismatch,
    Gauge(GaugeError),
    Respiratory(ParallelRespirationError),
    Liquid(ClosedCompliantPairError),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosedSharedPressure {
    respiratory: ParallelRespiration,
    pair: ClosedCompliantPair,
}

impl ClosedSharedPressure {
    pub fn new(
        respiratory: ParallelRespiration,
        pair: ClosedCompliantPair,
    ) -> Result<Self, ClosedSharedPressureError> {
        if respiratory.elapsed_ms() != pair.elapsed_ms() {
            return Err(ClosedSharedPressureError::ClockMismatch);
        }
        Ok(Self { respiratory, pair })
    }

    pub const fn elapsed_ms(&self) -> u64 {
        self.respiratory.elapsed_ms()
    }

    /// Both branches publish together once the relative drive, transitions,
    /// and exact agreement of their commit times have been checked.
    pub fn advance(
        &mut self,
        step: StepMs,
        held: HeldClosedPressure,
    ) -> Result<ClosedSharedPressureStep, ClosedSharedPressureError> {
        let drive = held
            .airway
            .airway_relative_to(held.external_a)
            .map_err(ClosedSharedPressureError::Gauge)?;
        let mut staged = *self;
        let respiratory = staged
            .respiratory
            .advance(step, drive)
            .map_err(ClosedSharedPressureError::Respiratory)?;
        let liquid = staged
            .pair
            .advance(step, held.external_a, held.external_b)
            .map_err(ClosedSharedPressureError::Liquid)?;
        if respiratory.elapsed_ms != staged.pair.elapsed_ms() {
            return Err(ClosedSharedPressureError::ClockMismatch);
        }
        *self = staged;
        Ok(ClosedSharedPressureStep {
            respiratory,
            liquid,
            drive_cmh2o: drive.get(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::respiratory_mechanics::{PassiveCompartment, PassiveRc};

    fn model() -> (ParallelRespiration, ClosedCompliantPair) {
        let region = PassiveCompartment::new(PassiveRc::new(1.0, 1.0).unwrap(), 1.0).unwrap();
        let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap();
        (ParallelRespiration::new([region; 2]), liquid)
    }

    fn held(shift: f64, a: f64, b: f64) -> HeldClosedPressure {
        HeldClosedPressure {
            airway: GaugePressurePa::from_pa(128.0 + shift).unwrap(),
            external_a: GaugePressurePa::from_pa(a + shift).unwrap(),
            external_b: GaugePressurePa::from_pa(b + shift).unwrap(),
        }
    }

    #[test]
    fn common_datum_shift_keeps_actual_dynamics_and_transfer() {
        let (resp, pair) = model();
        let mut one = ClosedSharedPressure::new(resp, pair).unwrap();
        let mut other = one;
        let step = StepMs::from_millis(1000).unwrap();
        let a = one.advance(step, held(0.0, 64.0, 0.0)).unwrap();
        let b = other.advance(step, held(1024.0, 64.0, 0.0)).unwrap();
        assert_eq!(a.respiratory, b.respiratory);
        assert!(a.liquid.transferred_a_to_b_ml > 0.0);
        assert_eq!(
            a.liquid.transferred_a_to_b_ml,
            b.liquid.transferred_a_to_b_ml
        );
        assert_eq!(
            (a.liquid.a_ml, a.liquid.b_ml),
            (b.liquid.a_ml, b.liquid.b_ml)
        );
        assert_eq!(a.liquid.elapsed_ms, one.elapsed_ms());
    }

    #[test]
    fn late_pair_error_rolls_back_both_models_and_a_skewed_clock_is_refused() {
        let (resp, pair) = model();
        let mut joint = ClosedSharedPressure::new(resp, pair).unwrap();
        let before = joint;
        let step = StepMs::from_millis(1000).unwrap();
        assert!(matches!(
            joint.advance(step, held(0.0, 1000.0, 0.0)),
            Err(ClosedSharedPressureError::Liquid(_))
        ));
        assert_eq!(joint, before);
        let mut shifted = pair;
        let p = GaugePressurePa::from_pa(0.0).unwrap();
        shifted.advance(step, p, p).unwrap();
        assert_eq!(
            ClosedSharedPressure::new(resp, shifted),
            Err(ClosedSharedPressureError::ClockMismatch)
        );
    }
}
