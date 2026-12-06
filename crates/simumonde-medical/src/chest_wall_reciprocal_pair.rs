//! Reciprocal artificial shared-cavity loading, sampled from committed state
//! and held for one interval. No continuous coupling or energy conservation claim.
use crate::{
    chest_wall_closed_system::{ChestWallClosedError, HeldChestWallPhase},
    chest_wall_energy::{HeldWallEnergy, WallEnergyError, advance_wall_audit},
    chest_wall_mechanics::{ChestWallMechanics, ChestWallStep, HeldLiquidOccupancy},
    closed_compliant_pair::{
        ClosedCompliantPair, ClosedCompliantReturnStep, DirectionalPassiveStep,
    },
    closed_passive_work::{PassiveLiquidWork, PassiveLiquidWorkError, advance_passive_liquid_work},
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

/// Reciprocal phase with distinct gross directional passive liquid volumes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalReciprocalStep {
    pub air: ChestWallStep,
    pub liquid: DirectionalPassiveStep,
    pub applied_external_a: GaugePressurePa,
    pub held_liquid_displacement_l: f64,
}

/// A diagnostic of the sampled interface, not the energy of a continuous
/// coupled model. All aggregated terms are in joules.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassiveReciprocalWork {
    pub air: HeldWallEnergy,
    pub liquid: PassiveLiquidWork,
    pub applied_external_a: GaugePressurePa,
    pub held_displacement_l: f64,
    pub next_displacement_l: f64,
    pub air_wall_rebase_j: f64,
    pub sampled_internal_liquid_work_j: f64,
    pub liquid_muscle_work_j: f64,
    pub sampled_interface_defect_j: f64,
    pub external_work_j: f64,
    pub stored_change_j: f64,
    pub dissipated_j: f64,
    pub residual_after_defect_j: f64,
    pub residual_bound_j: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PassiveReciprocalWorkError {
    Model(ChestWallClosedError),
    Air(WallEnergyError),
    Liquid(PassiveLiquidWorkError),
    UnresolvedAggregate,
}

// Pressure-volume products in this isolated mathematical ledger.
const AIR_TO_J: f64 = 98.0665 * 0.001;
const LIQUID_TO_J: f64 = 1e-6;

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

    /// Change artificial air coefficients without moving either store or clock.
    pub fn reconfigure_air(
        &mut self,
        resistance: [f64; 2],
        compliance: [f64; 2],
        chestwall_compliance: f64,
    ) -> Result<(), ChestWallClosedError> {
        let frontier = self.elapsed_ms();
        let mut staged = *self;
        staged
            .air
            .reconfigure(resistance, compliance, chestwall_compliance)
            .map_err(ChestWallClosedError::Air)?;
        if [staged.air.elapsed_ms(), staged.liquid.elapsed_ms()] != [frontier; 2] {
            return Err(ChestWallClosedError::ClockMismatch);
        }
        *self = staged;
        Ok(())
    }

    pub(crate) const fn checkpoint_parts(
        &self,
    ) -> (&ChestWallMechanics, &ClosedCompliantPair, f64) {
        (&self.air, &self.liquid, self.reference_a_ml)
    }

    /// Current committed liquid chamber amounts [A, B], in mL.
    #[must_use]
    pub fn liquid_amounts_ml(&self) -> [f64; 2] {
        self.liquid.amounts_ml()
    }

    fn held_occupancy_and_gauge(
        &self,
        held: HeldChestWallPhase,
    ) -> Result<(HeldLiquidOccupancy, GaugePressurePa), ChestWallClosedError> {
        let occupancy = HeldLiquidOccupancy::new(self.liquid.amounts_ml()[0], self.reference_a_ml)
            .map_err(ChestWallClosedError::Air)?;
        let reference = self
            .air
            .pleural_airway_reference_with_occupancy(held.muscle, occupancy)
            .map_err(ChestWallClosedError::Air)?;
        let applied_external_a =
            GaugePressurePa::from_cmh2o(reference.get()).map_err(ChestWallClosedError::Gauge)?;
        Ok((occupancy, applied_external_a))
    }

    pub fn advance(
        &mut self,
        step: StepMs,
        held: HeldChestWallPhase,
        return_flow_ml_per_s: f64,
    ) -> Result<ChestWallReciprocalStep, ChestWallClosedError> {
        let (occupancy, applied_external_a) = self.held_occupancy_and_gauge(held)?;
        let held_liquid_displacement_l = occupancy.displacement_l();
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

    /// Advance the current reciprocal owner with an audit of **only the
    /// passive** held step. The ordinary coupled model advances the same
    /// states. An artificial start-held interface can introduce a signed
    /// work mismatch; it is reported, not silently counted as conservation.
    pub fn advance_passive_work(
        &mut self,
        step: StepMs,
        held: HeldChestWallPhase,
    ) -> Result<PassiveReciprocalWork, PassiveReciprocalWorkError> {
        use PassiveReciprocalWorkError as E;
        let (occupancy, applied_external_a) =
            self.held_occupancy_and_gauge(held).map_err(E::Model)?;
        let mut staged = *self;
        let air = advance_wall_audit(&mut staged.air, step, held.airway, held.muscle, occupancy)
            .map_err(E::Air)?;
        let liquid = advance_passive_liquid_work(
            &mut staged.liquid,
            step,
            applied_external_a,
            held.external_b,
        )
        .map_err(E::Liquid)?;
        if air.step.elapsed_ms != liquid.step.elapsed_ms
            || staged.air.elapsed_ms() != staged.liquid.elapsed_ms()
        {
            return Err(E::Model(ChestWallClosedError::ClockMismatch));
        }
        let held_displacement_l = occupancy.displacement_l();
        let next_displacement_l = HeldLiquidOccupancy::new(liquid.step.a_ml, self.reference_a_ml)
            .map_err(|error| E::Model(ChestWallClosedError::Air(error)))?
            .displacement_l();
        let [_, _, _, _, cw, _, _] = staged.air.checkpoint_values();
        let air_sum = air.step.volumes_l.iter().sum::<f64>();
        // Change just the held displacement at the boundary, with end-air
        // volume unchanged. Keep this reset separate from phase dissipation.
        let air_wall_rebase_j = 0.5
            * (next_displacement_l - held_displacement_l)
            * (2.0 * air_sum + held_displacement_l + next_displacement_l)
            / cw
            * AIR_TO_J;
        // A's imposed gauge includes both an elastic interface action and a
        // separately prescribed muscle gauge. Only the elastic part is
        // internal and should be compared to the wall's occupancy reset.
        let muscle_a = GaugePressurePa::from_cmh2o(held.muscle.get())
            .map_err(|error| E::Model(ChestWallClosedError::Gauge(error)))?;
        let amount = self.liquid.amounts_ml()[0] - liquid.step.a_ml;
        let liquid_muscle_work_j = muscle_a.pascals() * amount * LIQUID_TO_J;
        let sampled_internal_liquid_work_j =
            liquid.exterior_work[0] * LIQUID_TO_J - liquid_muscle_work_j;
        let sampled_interface_defect_j = sampled_internal_liquid_work_j + air_wall_rebase_j;
        let external_work_j = air.energy.held_drive_work * AIR_TO_J
            + liquid.exterior_work[1] * LIQUID_TO_J
            + liquid_muscle_work_j;
        let stored_change_j = air.energy.stored_change * AIR_TO_J
            + liquid.stored_change * LIQUID_TO_J
            + air_wall_rebase_j;
        let dissipated_j = (air.energy.resistance_loss + air.energy.implicit_step_loss) * AIR_TO_J
            + liquid.resistance_loss * LIQUID_TO_J;
        let residual_after_defect_j =
            external_work_j + sampled_interface_defect_j - stored_change_j - dissipated_j;
        let magnitudes = [
            air_wall_rebase_j,
            sampled_internal_liquid_work_j,
            liquid_muscle_work_j,
            sampled_interface_defect_j,
            external_work_j,
            stored_change_j,
            dissipated_j,
            air.energy.held_drive_work * AIR_TO_J,
            liquid.exterior_work[1] * LIQUID_TO_J,
            air.energy.stored_change * AIR_TO_J,
            liquid.stored_change * LIQUID_TO_J,
        ];
        let scale = magnitudes.iter().map(|x| x.abs()).sum::<f64>();
        let residual_bound_j = air.energy.residual_bound * AIR_TO_J
            + liquid.residue_bound * LIQUID_TO_J
            + 1024.0 * f64::EPSILON * scale;
        if !scale.is_finite()
            || !residual_bound_j.is_finite()
            || !residual_after_defect_j.is_finite()
            || residual_after_defect_j.abs() > residual_bound_j
        {
            return Err(E::UnresolvedAggregate);
        }
        *self = staged;
        Ok(PassiveReciprocalWork {
            air: air.energy,
            liquid,
            applied_external_a,
            held_displacement_l,
            next_displacement_l,
            air_wall_rebase_j,
            sampled_internal_liquid_work_j,
            liquid_muscle_work_j,
            sampled_interface_defect_j,
            external_work_j,
            stored_change_j,
            dissipated_j,
            residual_after_defect_j,
            residual_bound_j,
        })
    }

    /// Advance the same sampled coupling with gross passive flow accounting.
    ///
    /// Both held cross-boundary inputs are obtained from the preceding
    /// committed state; computing directional volumes does not change it.
    /// No state is committed if either staged branch or the split fails.
    pub fn advance_directional(
        &mut self,
        step: StepMs,
        held: HeldChestWallPhase,
        return_flow_ml_per_s: f64,
    ) -> Result<DirectionalReciprocalStep, ChestWallClosedError> {
        let (occupancy, applied_external_a) = self.held_occupancy_and_gauge(held)?;
        let mut staged = *self;
        let air = staged
            .air
            .advance_with_occupancy(step, held.airway, held.muscle, occupancy)
            .map_err(ChestWallClosedError::Air)?;
        let liquid = staged
            .liquid
            .advance_with_directional_passive(
                step,
                applied_external_a,
                held.external_b,
                return_flow_ml_per_s,
            )
            .map_err(ChestWallClosedError::Liquid)?;
        let frontier = liquid.liquid.state.elapsed_ms;
        if staged.air.elapsed_ms() != frontier || staged.liquid.elapsed_ms() != frontier {
            return Err(ChestWallClosedError::ClockMismatch);
        }
        *self = staged;
        Ok(DirectionalReciprocalStep {
            air,
            liquid,
            applied_external_a,
            held_liquid_displacement_l: occupancy.displacement_l(),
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
    fn passive_sampled_work_exposes_nonzero_interface_defect_without_changing_state() {
        let (air, _, mut held) = models();
        let liquid = ClosedCompliantPair::new(120.0, 80.0, 2.0, 2.0, 0.5).unwrap();
        let mut audited = ChestWallReciprocalPair::new(air, liquid, 120.0).unwrap();
        let mut plain = audited;
        let dt = StepMs::from_millis(1000).unwrap();
        let first = audited.advance_passive_work(dt, held).unwrap();
        let state = plain.advance(dt, held, 0.0).unwrap();
        assert_eq!(audited, plain);
        assert_eq!(first.liquid.step, state.liquid.state);
        assert_eq!(first.sampled_internal_liquid_work_j, 0.0);
        assert!(first.air_wall_rebase_j < 0.0);
        assert!(first.sampled_interface_defect_j < 0.0);
        held.external_b = GaugePressurePa::from_pa(1.0).unwrap();
        held.muscle = HeldAirwayPressure::from_cmh2o(0.25).unwrap();
        let prior_a = audited.liquid_amounts_ml()[0];
        let second = audited.advance_passive_work(dt, held).unwrap();
        plain.advance(dt, held, 0.0).unwrap();
        assert_eq!(audited, plain);
        assert_eq!(first.next_displacement_l, second.held_displacement_l);
        let expected = 0.25 * 98.0665 * (prior_a - second.liquid.step.a_ml) * 1e-6;
        assert!((second.liquid_muscle_work_j - expected).abs() <= 1e-18);
        assert!(expected.abs() > 0.0 && second.external_work_j.is_finite());
        assert!(second.residual_after_defect_j.abs() <= second.residual_bound_j);
    }

    #[test]
    fn passive_work_audit_failure_rolls_back_both_owners_and_shared_time() {
        let (air, _, held) = models();
        let liquid = ClosedCompliantPair::new(75.0, 25.0, 1e12, 1e12, 1e-12).unwrap();
        let mut model = ChestWallReciprocalPair::new(air, liquid, 75.0).unwrap();
        let before = model;
        assert!(matches!(
            model.advance_passive_work(StepMs::from_millis(1).unwrap(), held),
            Err(PassiveReciprocalWorkError::Liquid(
                PassiveLiquidWorkError::UnresolvedTransfer
            ))
        ));
        assert_eq!(model, before);
        assert_eq!(model.elapsed_ms(), 0);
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

    #[test]
    fn directional_passive_reversal_matches_the_exact_signed_branch() {
        use core::f64::consts::LN_2;
        let (air, _, mut held) = models();
        held.airway = HeldAirwayPressure::from_cmh2o(0.0).unwrap();
        let liquid = ClosedCompliantPair::new(99.0, 101.0, 1.0, 1.0, 0.5).unwrap();
        let mut directional = ChestWallReciprocalPair::new(air, liquid, 99.0).unwrap();
        let mut signed = directional;
        assert_eq!(directional.liquid_amounts_ml(), [99.0, 101.0]);
        let dt = StepMs::from_millis(1000).unwrap();
        let split = directional.advance_directional(dt, held, 1.0).unwrap();
        let plain = signed.advance(dt, held, 1.0).unwrap();
        assert_eq!(directional, signed);
        assert_eq!(split.air, plain.air);
        assert_eq!(split.liquid.liquid, plain.liquid);
        assert_eq!(split.applied_external_a, plain.applied_external_a);
        assert_eq!(split.held_liquid_displacement_l.to_bits(), 0);
        assert_eq!(split.applied_external_a.pascals().to_bits(), 0);
        assert!((split.liquid.forward_a_to_b_ml - (2.0 * (-1.0_f64).exp() - LN_2)).abs() <= 1e-14);
        assert!((split.liquid.reverse_b_to_a_ml - (1.0 - LN_2)).abs() <= 1e-14);
        assert_eq!(
            directional.liquid_amounts_ml(),
            [plain.liquid.state.a_ml, plain.liquid.state.b_ml]
        );
    }

    #[test]
    fn directional_liquid_rejection_does_not_publish_staged_air_or_clock() {
        let (air, liquid, mut held) = models();
        let mut model = ChestWallReciprocalPair::new(air, liquid, 100.0).unwrap();
        let dt = StepMs::from_millis(100).unwrap();
        let before = model;
        held.external_b = GaugePressurePa::from_pa(2e12).unwrap();
        assert!(matches!(
            model.advance_directional(dt, held, 1.0),
            Err(ChestWallClosedError::Liquid(_))
        ));
        assert_eq!(model, before);
        assert_eq!(model.elapsed_ms(), 0);
    }
}
