//! Artificial sample-and-hold wall/pair assembly with an explicitly authored
//! internal return. It is not a pump, intervention or physiological model.

use crate::{
    chest_wall_closed_system::{ChestWallClosedError, HeldChestWallPhase},
    chest_wall_mechanics::{ChestWallMechanics, ChestWallStep},
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantReturnStep},
    shared_gauge_pressure::GaugePressurePa,
    units::StepMs,
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChestWallClosedReturnStep {
    pub air: ChestWallStep,
    pub liquid: ClosedCompliantReturnStep,
    pub applied_external_a: GaugePressurePa,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChestWallClosedReturnSystem {
    air: ChestWallMechanics,
    liquid: ClosedCompliantPair,
}
impl ChestWallClosedReturnSystem {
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
    /// A's held gauge uses only committed air volumes and this phase's
    /// explicit muscle command. Publish both transitions together.
    pub fn advance(
        &mut self,
        step: StepMs,
        held: HeldChestWallPhase,
        held_return_ml_per_s: f64,
    ) -> Result<ChestWallClosedReturnStep, ChestWallClosedError> {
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
            .advance_with_return(
                step,
                applied_external_a,
                held.external_b,
                held_return_ml_per_s,
            )
            .map_err(ChestWallClosedError::Liquid)?;
        if staged.air.elapsed_ms() != liquid.state.elapsed_ms
            || staged.liquid.elapsed_ms() != liquid.state.elapsed_ms
        {
            return Err(ChestWallClosedError::ClockMismatch);
        }
        *self = staged;
        Ok(ChestWallClosedReturnStep {
            air,
            liquid,
            applied_external_a,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_closed_system::ChestWallClosedSystem, respiratory_mechanics::HeldAirwayPressure,
    };
    fn models() -> (ChestWallMechanics, ClosedCompliantPair, HeldChestWallPhase) {
        (
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap(),
            ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap(),
            HeldChestWallPhase {
                airway: HeldAirwayPressure::from_cmh2o(1.0).unwrap(),
                muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
                external_b: GaugePressurePa::from_pa(0.0).unwrap(),
            },
        )
    }

    #[test]
    fn zero_return_matches_previous_model_and_only_moves_liquid_when_enabled() {
        let (air, liquid, phase) = models();
        let mut old = ChestWallClosedSystem::new(air, liquid).unwrap();
        let mut none = ChestWallClosedReturnSystem::new(air, liquid).unwrap();
        let mut with = none;
        let dt = StepMs::from_millis(1000).unwrap();
        let a = old.advance(dt, phase).unwrap();
        let b = none.advance(dt, phase, 0.0).unwrap();
        let c = with.advance(dt, phase, 8.0).unwrap();
        assert_eq!(a.air, b.air);
        assert_eq!(a.liquid, b.liquid.state);
        assert_eq!(a.applied_external_a, b.applied_external_a);
        assert_eq!(b.air, c.air);
        assert!(c.liquid.state.a_ml > b.liquid.state.a_ml);
        assert_eq!(c.liquid.returned_b_to_a_ml, 8.0);
        let b2 = none.advance(dt, phase, 0.0).unwrap();
        let c2 = with.advance(dt, phase, 8.0).unwrap();
        assert_eq!(b2.applied_external_a, c2.applied_external_a);
        assert_eq!(b2.air, c2.air);
    }

    #[test]
    fn out_of_domain_return_cannot_publish_the_staged_air_step() {
        let (air, liquid, phase) = models();
        let mut candidate = ChestWallClosedReturnSystem::new(air, liquid).unwrap();
        let dt = StepMs::from_millis(1000).unwrap();
        candidate.advance(dt, phase, 8.0).unwrap();
        let mut old = candidate;
        assert!(matches!(
            candidate.advance(dt, phase, f64::NAN),
            Err(ChestWallClosedError::Liquid(_))
        ));
        assert_eq!(candidate, old);
        assert_eq!(
            candidate.advance(dt, phase, 8.0),
            old.advance(dt, phase, 8.0)
        );
    }
}
