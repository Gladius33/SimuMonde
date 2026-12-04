//! Inert material transported along one artificial liquid link. No imposed
//! return path, biological state, or physiological interpretation.
use crate::{
    closed_compliant_pair::{
        ClosedCompliantPair, ClosedCompliantPairError, ClosedCompliantPairStep,
    },
    shared_gauge_pressure::GaugePressurePa,
    steady_inert_circulation::{
        SteadyInertCirculation, SteadyInertCirculationError, SteadyInertCirculationStep,
    },
    units::StepMs,
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransientAdvectiveTracerStep {
    pub liquid: ClosedCompliantPairStep,
    pub tracer: SteadyInertCirculationStep,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransientAdvectiveTracerError {
    ClockMismatch,
    BalanceMismatch,
    Liquid(ClosedCompliantPairError),
    Tracer(SteadyInertCirculationError),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransientAdvectiveTracer {
    liquid: ClosedCompliantPair,
    tracer: SteadyInertCirculation,
}

impl TransientAdvectiveTracer {
    pub fn new(
        liquid: ClosedCompliantPair,
        tracer: SteadyInertCirculation,
    ) -> Result<Self, TransientAdvectiveTracerError> {
        if liquid.elapsed_ms() != tracer.elapsed_ms() {
            return Err(TransientAdvectiveTracerError::ClockMismatch);
        }
        Ok(Self { liquid, tracer })
    }
    pub const fn elapsed_ms(&self) -> u64 {
        self.liquid.elapsed_ms()
    }

    /// Update both live states only after checking signed storage and transport.
    pub fn advance(
        &mut self,
        step: StepMs,
        external_a: GaugePressurePa,
        external_b: GaugePressurePa,
    ) -> Result<TransientAdvectiveTracerStep, TransientAdvectiveTracerError> {
        use TransientAdvectiveTracerError as E;
        let before = self.liquid.amounts_ml();
        let mut staged = *self;
        let liquid = staged
            .liquid
            .advance(step, external_a, external_b)
            .map_err(E::Liquid)?;
        let transfer = liquid.transferred_a_to_b_ml;
        let expected = before[0] - liquid.a_ml;
        let scale = before[0].abs().max(liquid.a_ml.abs()).max(transfer.abs());
        // B is derived from the same authoritative total, not a second balance.
        let tolerance = 8.0 * f64::EPSILON * scale + 8.0 * f64::from_bits(1);
        if ![
            before[0],
            before[1],
            liquid.a_ml,
            liquid.b_ml,
            transfer,
            expected,
        ]
        .into_iter()
        .all(f64::is_finite)
            || (transfer - expected).abs() > tolerance
        {
            return Err(E::BalanceMismatch);
        }
        let tracer = staged
            .tracer
            .advance_single_path(step, before, transfer)
            .map_err(E::Tracer)?;
        if [
            staged.liquid.elapsed_ms(),
            staged.tracer.elapsed_ms(),
            tracer.elapsed_ms,
        ] != [liquid.elapsed_ms; 3]
        {
            return Err(E::ClockMismatch);
        }
        *self = staged;
        Ok(TransientAdvectiveTracerStep { liquid, tracer })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::LN_2;
    fn p(value: f64) -> GaugePressurePa {
        GaugePressurePa::from_pa(value).unwrap()
    }
    #[test]
    fn actual_liquid_reversal_uses_the_second_donors_inert_concentration() {
        let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, LN_2 / 2.0).unwrap();
        let tracer = SteadyInertCirculation::new(100.0, 0.0).unwrap();
        let mut system = TransientAdvectiveTracer::new(liquid, tracer).unwrap();
        let step = StepMs::from_millis(1000).unwrap();
        let a = system.advance(step, p(8.0), p(0.0)).unwrap();
        assert_eq!(
            (
                a.liquid.a_ml,
                a.liquid.b_ml,
                a.tracer.a_amount,
                a.tracer.b_amount
            ),
            (98.0, 102.0, 98.0, 2.0)
        );
        let b = system.advance(step, p(-8.0), p(0.0)).unwrap();
        assert_eq!((b.liquid.a_ml, b.liquid.b_ml), (101.0, 99.0));
        assert!((b.tracer.transfer_a_to_b + 1.0 / 17.0).abs() <= 1e-14);
        assert_eq!(b.tracer.a_amount + b.tracer.b_amount, 100.0);
    }
    #[test]
    fn a_late_inconsistent_donor_state_does_not_publish_liquid() {
        let liquid = ClosedCompliantPair::new(0.0, 100.0, 1.0, 1.0, 0.5).unwrap();
        let tracer = SteadyInertCirculation::new(1.0, 0.0).unwrap();
        let mut system = TransientAdvectiveTracer::new(liquid, tracer).unwrap();
        let prior = system;
        let step = StepMs::from_millis(1000).unwrap();
        assert!(matches!(
            system.advance(step, p(0.0), p(0.0)),
            Err(TransientAdvectiveTracerError::Tracer(_))
        ));
        assert_eq!(system, prior);
    }
}
