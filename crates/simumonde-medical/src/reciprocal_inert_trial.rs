//! Atomic artificial mechanics and two-direction inert transport.
//! Each tracer direction uses the corresponding pre-step donor as a held
//! concentration approximation, not an exact continuous exchange model.

use crate::{
    chest_wall_closed_system::{ChestWallClosedError, HeldChestWallPhase},
    chest_wall_reciprocal_pair::{ChestWallReciprocalPair, DirectionalReciprocalStep},
    steady_inert_circulation::{
        GrossInertTransportStep, SteadyInertCirculation, SteadyInertCirculationError,
    },
    units::StepMs,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReciprocalInertTrialStep {
    pub mechanics: DirectionalReciprocalStep,
    pub tracer: GrossInertTransportStep,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReciprocalInertTrialError {
    ClockMismatch,
    BalanceMismatch,
    Mechanics(ChestWallClosedError),
    Tracer(SteadyInertCirculationError),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReciprocalInertTrial {
    pair: ChestWallReciprocalPair,
    tracer: SteadyInertCirculation,
}

impl ReciprocalInertTrial {
    pub fn new(
        pair: ChestWallReciprocalPair,
        tracer: SteadyInertCirculation,
    ) -> Result<Self, ReciprocalInertTrialError> {
        if pair.elapsed_ms() != tracer.elapsed_ms() {
            return Err(ReciprocalInertTrialError::ClockMismatch);
        }
        Ok(Self { pair, tracer })
    }

    pub(crate) const fn checkpoint_parts(
        &self,
    ) -> (&ChestWallReciprocalPair, SteadyInertCirculation) {
        (&self.pair, self.tracer)
    }

    pub const fn elapsed_ms(&self) -> u64 {
        self.pair.elapsed_ms()
    }

    /// Reconfigure only the artificial air branch at the committed frontier.
    pub fn reconfigure_air(
        &mut self,
        resistance: [f64; 2],
        compliance: [f64; 2],
        chestwall_compliance: f64,
    ) -> Result<(), ReciprocalInertTrialError> {
        let frontier = self.elapsed_ms();
        let mut staged = *self;
        staged
            .pair
            .reconfigure_air(resistance, compliance, chestwall_compliance)
            .map_err(ReciprocalInertTrialError::Mechanics)?;
        if [staged.pair.elapsed_ms(), staged.tracer.elapsed_ms()] != [frontier; 2] {
            return Err(ReciprocalInertTrialError::ClockMismatch);
        }
        *self = staged;
        Ok(())
    }

    pub fn advance(
        &mut self,
        step: StepMs,
        held: HeldChestWallPhase,
        return_flow_ml_per_s: f64,
    ) -> Result<ReciprocalInertTrialStep, ReciprocalInertTrialError> {
        use ReciprocalInertTrialError as Error;
        let before = self.pair.liquid_amounts_ml();
        let mut staged = *self;
        let mechanics = staged
            .pair
            .advance_directional(step, held, return_flow_ml_per_s)
            .map_err(Error::Mechanics)?;
        let directed = mechanics.liquid;
        let ab = directed.forward_a_to_b_ml;
        let reverse = directed.reverse_b_to_a_ml;
        let returned = directed.liquid.returned_b_to_a_ml;
        let ba = reverse + returned;
        let after_a = directed.liquid.state.a_ml;
        let expected = before[0] - after_a;
        let net = directed.liquid.net_transferred_a_to_b_ml;
        let scale = before[0].abs().max(after_a.abs()).max(ab).max(ba);
        let tolerance = 16.0 * f64::EPSILON * scale + 16.0 * f64::from_bits(1);
        // B is derived from the same authoritative total, not a second
        // conservation law. Match the isolated directional budget check.
        if ![ab, reverse, returned, ba]
            .into_iter()
            .all(|v| v.is_finite() && v >= 0.0)
            || ![expected, net].into_iter().all(f64::is_finite)
            || ((ab - ba) - net).abs() > tolerance
            || (expected - net).abs() > tolerance
        {
            return Err(Error::BalanceMismatch);
        }
        let tracer = staged
            .tracer
            .advance_directed_gross(step, before, [ab, ba])
            .map_err(Error::Tracer)?;
        let end = directed.liquid.state.elapsed_ms;
        if [
            staged.pair.elapsed_ms(),
            mechanics.air.elapsed_ms,
            staged.tracer.elapsed_ms(),
            tracer.state.elapsed_ms,
        ] != [end; 4]
        {
            return Err(Error::ClockMismatch);
        }
        *self = staged;
        Ok(ReciprocalInertTrialStep { mechanics, tracer })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_mechanics::ChestWallMechanics, closed_compliant_pair::ClosedCompliantPair,
        respiratory_mechanics::HeldAirwayPressure, shared_gauge_pressure::GaugePressurePa,
    };

    #[test]
    fn retune_preserves_all_other_checkpoint_words_and_changes_following_air_behavior() {
        let dt = StepMs::from_millis(1000).unwrap();
        let held = HeldChestWallPhase {
            airway: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
            muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
            external_b: GaugePressurePa::from_pa(0.0).unwrap(),
        };
        let mut trial =
            crate::reciprocal_inert_fixture::new_reciprocal_inert_fixture_trial().unwrap();
        trial.advance(dt, held, 1.0).unwrap();
        let mut control = trial;
        let before = trial.encode_checkpoint();
        assert!(
            trial
                .reconfigure_air([2.0, 1.0], [1.0, f64::NAN], 2.0)
                .is_err()
        );
        assert_eq!(trial.encode_checkpoint(), before);
        trial.reconfigure_air([2.0, 1.0], [1.0; 2], 2.0).unwrap();
        let after = trial.encode_checkpoint();
        assert_ne!(before, after);
        // 8-byte joint magic and 16-byte nested magic/clock precede the
        // five coefficient words; every other stored word stays exact.
        assert_eq!(before[..24], after[..24]);
        assert_eq!(before[64..], after[64..]);
        assert_eq!(trial.elapsed_ms(), 1000);
        let mut next = held;
        next.airway = HeldAirwayPressure::from_cmh2o(1.0).unwrap();
        let altered = trial.advance(dt, next, 0.0).unwrap();
        let baseline = control.advance(dt, next, 0.0).unwrap();
        assert_ne!(
            altered.mechanics.air.volumes_l,
            baseline.mechanics.air.volumes_l
        );
        assert_eq!(altered.mechanics.liquid, baseline.mechanics.liquid);
        assert_eq!(altered.tracer, baseline.tracer);
    }

    #[test]
    fn late_old_donor_failure_does_not_commit_even_air_motion() {
        let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let liquid = ClosedCompliantPair::new(120.0, 80.0, 1.0, 1.0, 0.5).unwrap();
        let pair = ChestWallReciprocalPair::new(air, liquid, 120.0).unwrap();
        let tracer = SteadyInertCirculation::new(100.0, 0.0).unwrap();
        let held = HeldChestWallPhase {
            airway: HeldAirwayPressure::from_cmh2o(1.0).unwrap(),
            muscle: HeldAirwayPressure::from_cmh2o(0.0).unwrap(),
            external_b: GaugePressurePa::from_pa(0.0).unwrap(),
        };
        let mut trial = ReciprocalInertTrial::new(pair, tracer).unwrap();
        let mut untouched = trial;
        let long = StepMs::from_millis(10000).unwrap();
        assert!(matches!(
            trial.advance(long, held, 20.0),
            Err(ReciprocalInertTrialError::Tracer(_))
        ));
        assert_eq!(trial, untouched);
        let short = StepMs::from_millis(1000).unwrap();
        let out = trial.advance(short, held, 20.0).unwrap();
        assert_eq!(out, untouched.advance(short, held, 20.0).unwrap());
        assert_eq!(trial.elapsed_ms(), 1000);
        assert!(out.mechanics.air.volumes_l[0] > 0.0);
        assert_eq!(out.mechanics.liquid.liquid.net_transferred_a_to_b_ml, 0.0);
        assert!((out.tracer.moved_a_to_b_amount - 100.0 / 6.0).abs() <= 1e-12);
        assert_eq!(out.tracer.moved_b_to_a_amount, 0.0);
    }
}
