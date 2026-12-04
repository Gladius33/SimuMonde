//! Combine directed liquid volumes with an explicit old-donor update.
//! This is an inert mechanical approximation, not an organism, medical
//! device, or exact solution of simultaneous concentration dynamics.

use crate::{
    closed_compliant_pair::{
        ClosedCompliantPair, ClosedCompliantPairError, DirectionalPassiveStep,
    },
    shared_gauge_pressure::GaugePressurePa,
    steady_inert_circulation::{
        GrossInertTransportStep, SteadyInertCirculation, SteadyInertCirculationError,
    },
    units::StepMs,
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalAdvectiveTracerStep {
    pub liquid: DirectionalPassiveStep,
    pub tracer: GrossInertTransportStep,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectionalAdvectiveTracerError {
    ClockMismatch,
    BalanceMismatch,
    Liquid(ClosedCompliantPairError),
    Tracer(SteadyInertCirculationError),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalAdvectiveTracer {
    liquid: ClosedCompliantPair,
    tracer: SteadyInertCirculation,
}

impl DirectionalAdvectiveTracer {
    pub fn new(
        liquid: ClosedCompliantPair,
        tracer: SteadyInertCirculation,
    ) -> Result<Self, DirectionalAdvectiveTracerError> {
        if liquid.elapsed_ms() != tracer.elapsed_ms() {
            return Err(DirectionalAdvectiveTracerError::ClockMismatch);
        }
        Ok(Self { liquid, tracer })
    }
    pub const fn elapsed_ms(&self) -> u64 {
        self.liquid.elapsed_ms()
    }

    /// Apply both validated gross directions to the old donors. Fail
    /// closed if the interval withdraws more than the donor held at start.
    pub fn advance(
        &mut self,
        step: StepMs,
        external_a: GaugePressurePa,
        external_b: GaugePressurePa,
        return_ml_per_s: f64,
    ) -> Result<DirectionalAdvectiveTracerStep, DirectionalAdvectiveTracerError> {
        use DirectionalAdvectiveTracerError as E;
        let before = self.liquid.amounts_ml();
        let mut staged = *self;
        let liquid = staged
            .liquid
            .advance_with_directional_passive(step, external_a, external_b, return_ml_per_s)
            .map_err(E::Liquid)?;
        let ab = liquid.forward_a_to_b_ml;
        let ba = liquid.reverse_b_to_a_ml + liquid.liquid.returned_b_to_a_ml;
        let expected = before[0] - liquid.liquid.state.a_ml;
        let net = liquid.liquid.net_transferred_a_to_b_ml;
        let scale = before[0]
            .abs()
            .max(liquid.liquid.state.a_ml.abs())
            .max(ab)
            .max(ba);
        let tolerance = 16.0 * f64::EPSILON * scale + 16.0 * f64::from_bits(1);
        // Verify both the independently split direction sum and the
        // rounded state delta. Never replace the actual net transfer.
        if ![ab, ba, expected, net].into_iter().all(f64::is_finite)
            || (ab - ba - net).abs() > tolerance
            || (expected - net).abs() > tolerance
        {
            return Err(E::BalanceMismatch);
        }
        let tracer = staged
            .tracer
            .advance_directed_gross(step, before, [ab, ba])
            .map_err(E::Tracer)?;
        let end = liquid.liquid.state.elapsed_ms;
        if [
            staged.tracer.elapsed_ms(),
            staged.liquid.elapsed_ms(),
            tracer.state.elapsed_ms,
        ] != [end; 3]
        {
            return Err(E::ClockMismatch);
        }
        *self = staged;
        Ok(DirectionalAdvectiveTracerStep { liquid, tracer })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(value: f64) -> GaugePressurePa {
        GaugePressurePa::from_pa(value).unwrap()
    }

    #[test]
    fn gross_withdrawal_can_exceed_a_donor_even_when_net_storage_is_unchanged() {
        let liquid = ClosedCompliantPair::new(120.0, 80.0, 1.0, 1.0, 0.5).unwrap();
        let tracer = SteadyInertCirculation::new(100.0, 0.0).unwrap();
        let mut model = DirectionalAdvectiveTracer::new(liquid, tracer).unwrap();
        let old = model;
        let long = StepMs::from_millis(10000).unwrap();
        assert!(matches!(
            model.advance(long, p(0.0), p(0.0), 20.0),
            Err(DirectionalAdvectiveTracerError::Tracer(_))
        ));
        assert_eq!(model, old);
        let shorter = StepMs::from_millis(1000).unwrap();
        let out = model.advance(shorter, p(0.0), p(0.0), 20.0).unwrap();
        assert_eq!(out.liquid.liquid.net_transferred_a_to_b_ml, 0.0);
        assert!(out.tracer.moved_a_to_b_amount > 0.0);
        assert_eq!(out.tracer.moved_b_to_a_amount, 0.0);
    }
}
