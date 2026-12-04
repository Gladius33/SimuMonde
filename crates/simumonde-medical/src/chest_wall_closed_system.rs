//! A fictional mechanical wall coupled to a closed liquid pair by holding
//! chamber A's external gauge at the pre-step wall reference. Chamber B's
//! gauge is explicit. No iteration, feedback to the wall, or physiology.
use crate::{
    chest_wall_mechanics::{ChestWallError, ChestWallMechanics, ChestWallStep},
    closed_compliant_pair::{
        ClosedCompliantPair, ClosedCompliantPairError, ClosedCompliantPairStep,
    },
    respiratory_mechanics::HeldAirwayPressure,
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    units::StepMs,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldChestWallPhase {
    pub airway: HeldAirwayPressure,
    pub muscle: HeldAirwayPressure,
    pub external_b: GaugePressurePa,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChestWallClosedStep {
    pub air: ChestWallStep,
    pub liquid: ClosedCompliantPairStep,
    pub applied_external_a: GaugePressurePa,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChestWallClosedError {
    ClockMismatch,
    Air(ChestWallError),
    Gauge(GaugeError),
    Liquid(ClosedCompliantPairError),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChestWallClosedSystem {
    air: ChestWallMechanics,
    liquid: ClosedCompliantPair,
}

impl ChestWallClosedSystem {
    pub fn new(
        air: ChestWallMechanics,
        liquid: ClosedCompliantPair,
    ) -> Result<Self, ChestWallClosedError> {
        if air.elapsed_ms() != liquid.elapsed_ms() {
            return Err(ChestWallClosedError::ClockMismatch);
        }
        Ok(Self { air, liquid })
    }

    pub const fn elapsed_ms(&self) -> u64 {
        self.air.elapsed_ms()
    }

    /// The current muscle command and only already committed air volumes
    /// determine A's held exposure. A late failure changes neither branch.
    pub fn advance(
        &mut self,
        step: StepMs,
        held: HeldChestWallPhase,
    ) -> Result<ChestWallClosedStep, ChestWallClosedError> {
        let reference = self
            .air
            .pleural_airway_reference(held.muscle)
            .map_err(ChestWallClosedError::Air)?;
        let applied_external_a =
            GaugePressurePa::from_cmh2o(reference.get()).map_err(ChestWallClosedError::Gauge)?;
        let mut staged = *self;
        let air = staged
            .air
            .advance(step, held.airway, held.muscle)
            .map_err(ChestWallClosedError::Air)?;
        let liquid = staged
            .liquid
            .advance(step, applied_external_a, held.external_b)
            .map_err(ChestWallClosedError::Liquid)?;
        if staged.air.elapsed_ms() != staged.liquid.elapsed_ms() {
            return Err(ChestWallClosedError::ClockMismatch);
        }
        *self = staged;
        Ok(ChestWallClosedStep {
            air,
            liquid,
            applied_external_a,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn models() -> (ChestWallMechanics, ClosedCompliantPair) {
        (
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap(),
            ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap(),
        )
    }
    fn phase() -> HeldChestWallPhase {
        HeldChestWallPhase {
            airway: HeldAirwayPressure::from_cmh2o(1.0).unwrap(),
            muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
            external_b: GaugePressurePa::from_pa(0.0).unwrap(),
        }
    }

    #[test]
    fn current_terminal_boundary_only_becomes_next_phase_input() {
        let (air, liquid) = models();
        let mut assembly = ChestWallClosedSystem::new(air, liquid).unwrap();
        let d = StepMs::from_millis(1000).unwrap();
        let first = assembly.advance(d, phase()).unwrap();
        assert_eq!(first.applied_external_a.pascals(), 0.0);
        assert!(first.air.pleural_end_cmh2o > 0.0);
        assert_eq!(first.liquid.transferred_a_to_b_ml, 0.0);
        let second = assembly.advance(d, phase()).unwrap();
        assert_eq!(
            second.applied_external_a,
            GaugePressurePa::from_cmh2o(first.air.pleural_end_cmh2o).unwrap()
        );
        assert!(second.liquid.transferred_a_to_b_ml > 0.0);
        assert_eq!(
            (second.air.elapsed_ms, second.liquid.elapsed_ms),
            (2000, 2000)
        );
    }

    #[test]
    fn liquid_rejection_leaves_joint_retry_and_time_exact() {
        let (air, mut liquid) = models();
        let mut assembly = ChestWallClosedSystem::new(air, liquid).unwrap();
        let mut untouched = assembly;
        let d = StepMs::from_millis(1000).unwrap();
        let mut bad = phase();
        bad.external_b = GaugePressurePa::from_pa(2e12).unwrap();
        assert!(matches!(
            assembly.advance(d, bad),
            Err(ChestWallClosedError::Liquid(_))
        ));
        assert_eq!(assembly, untouched);
        assert_eq!(assembly.advance(d, phase()), untouched.advance(d, phase()));
        let z = GaugePressurePa::from_pa(0.0).unwrap();
        liquid.advance(d, z, z).unwrap();
        assert_eq!(
            ChestWallClosedSystem::new(air, liquid),
            Err(ChestWallClosedError::ClockMismatch)
        );
    }
}
