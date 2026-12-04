//! Reciprocal artificial shared-cavity loading, sampled from committed state
//! and held for one interval. No continuous coupling or energy conservation claim.
use crate::{
    chest_wall_closed_system::{ChestWallClosedError, HeldChestWallPhase},
    chest_wall_mechanics::{ChestWallMechanics, ChestWallStep, HeldLiquidOccupancy},
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantReturnStep},
    shared_gauge_pressure::GaugePressurePa,
    units::StepMs,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChestWallReciprocalStep {
    pub air: ChestWallStep,
    pub liquid: ClosedCompliantReturnStep,
    pub applied_external_a: GaugePressurePa,
    pub held_liquid_displacement_l: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChestWallReciprocalPair {
    air: ChestWallMechanics,
    liquid: ClosedCompliantPair,
    reference_a_ml: f64,
}

impl ChestWallReciprocalPair {
    pub fn new(
        air: ChestWallMechanics,
        liquid: ClosedCompliantPair,
        reference_a_ml: f64,
    ) -> Result<Self, ChestWallClosedError> {
        if air.elapsed_ms() != liquid.elapsed_ms() {
            return Err(ChestWallClosedError::ClockMismatch);
        }
        HeldLiquidOccupancy::new(liquid.amounts_ml()[0], reference_a_ml)
            .map_err(ChestWallClosedError::Air)?;
        Ok(Self {
            air,
            liquid,
            reference_a_ml,
        })
    }
    pub const fn elapsed_ms(&self) -> u64 {
        self.air.elapsed_ms()
    }

    pub(crate) const fn checkpoint_parts(
        &self,
    ) -> (&ChestWallMechanics, &ClosedCompliantPair, f64) {
        (&self.air, &self.liquid, self.reference_a_ml)
    }

    pub fn advance(
        &mut self,
        step: StepMs,
        held: HeldChestWallPhase,
        return_flow_ml_per_s: f64,
    ) -> Result<ChestWallReciprocalStep, ChestWallClosedError> {
        let occupancy = HeldLiquidOccupancy::new(self.liquid.amounts_ml()[0], self.reference_a_ml)
            .map_err(ChestWallClosedError::Air)?;
        let held_liquid_displacement_l = occupancy.displacement_l();
        let reference = self
            .air
            .pleural_airway_reference_with_occupancy(held.muscle, occupancy)
            .map_err(ChestWallClosedError::Air)?;
        let applied_external_a =
            GaugePressurePa::from_cmh2o(reference.get()).map_err(ChestWallClosedError::Gauge)?;
        let mut staged = *self;
        let air = staged
            .air
            .advance_with_occupancy(step, held.airway, held.muscle, occupancy)
            .map_err(ChestWallClosedError::Air)?;
        let liquid = staged
            .liquid
            .advance_with_return(
                step,
                applied_external_a,
                held.external_b,
                return_flow_ml_per_s,
            )
            .map_err(ChestWallClosedError::Liquid)?;
        if staged.air.elapsed_ms() != liquid.state.elapsed_ms
            || staged.liquid.elapsed_ms() != liquid.state.elapsed_ms
        {
            return Err(ChestWallClosedError::ClockMismatch);
        }
        *self = staged;
        Ok(ChestWallReciprocalStep {
            air,
            liquid,
            applied_external_a,
            held_liquid_displacement_l,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_closed_return::ChestWallClosedReturnSystem,
        respiratory_mechanics::HeldAirwayPressure,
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
    fn only_a_committed_liquid_shift_is_seen_by_the_air_next() {
        let (air, liquid, held) = models();
        let mut reference = ChestWallClosedReturnSystem::new(air, liquid).unwrap();
        let mut updated = ChestWallReciprocalPair::new(air, liquid, 100.0).unwrap();
        let dt = StepMs::from_millis(1000).unwrap();
        let a = reference.advance(dt, held, 8.0).unwrap();
        let b = updated.advance(dt, held, 8.0).unwrap();
        assert_eq!(b.held_liquid_displacement_l, 0.0);
        assert_eq!(a.air, b.air);
        assert_eq!(a.liquid, b.liquid);
        assert_eq!(a.applied_external_a, b.applied_external_a);
        let a2 = reference.advance(dt, held, 8.0).unwrap();
        let b2 = updated.advance(dt, held, 8.0).unwrap();
        assert!(b2.held_liquid_displacement_l > 0.0);
        assert_eq!(
            b2.held_liquid_displacement_l,
            (b.liquid.state.a_ml - 100.0) / 1000.0
        );
        assert!(b2.air.volumes_l[0] < a2.air.volumes_l[0]);
        assert!(b2.applied_external_a.pascals() > a2.applied_external_a.pascals());
    }

    #[test]
    fn invalid_reference_and_a_late_liquid_failure_publish_nothing() {
        let (air, liquid, held) = models();
        assert!(matches!(
            ChestWallReciprocalPair::new(air, liquid, f64::NAN),
            Err(ChestWallClosedError::Air(_))
        ));
        let mut a = ChestWallReciprocalPair::new(air, liquid, 100.0).unwrap();
        let dt = StepMs::from_millis(1000).unwrap();
        a.advance(dt, held, 8.0).unwrap();
        let mut b = a;
        assert!(matches!(
            a.advance(dt, held, f64::NAN),
            Err(ChestWallClosedError::Liquid(_))
        ));
        assert_eq!(a, b);
        assert_eq!(a.advance(dt, held, 8.0), b.advance(dt, held, 8.0));
    }
}
