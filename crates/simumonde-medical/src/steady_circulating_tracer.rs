//! Admit inert tracer mixing only for a verified steady artificial flow.
//! Transient storage and changing volumes are deliberately unsupported.
use crate::{
    closed_compliant_pair::{
        ClosedCompliantPair, ClosedCompliantPairError, ClosedCompliantReturnStep,
    },
    shared_gauge_pressure::GaugePressurePa,
    steady_inert_circulation::{
        SteadyInertCirculation, SteadyInertCirculationError, SteadyInertCirculationStep,
    },
    units::StepMs,
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteadyCirculatingTracerStep {
    pub liquid: ClosedCompliantReturnStep,
    pub tracer: SteadyInertCirculationStep,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteadyCirculatingTracerError {
    ClockMismatch,
    NotSteady,
    Liquid(ClosedCompliantPairError),
    Tracer(SteadyInertCirculationError),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteadyCirculatingTracer {
    liquid: ClosedCompliantPair,
    tracer: SteadyInertCirculation,
}

impl SteadyCirculatingTracer {
    pub fn new(
        liquid: ClosedCompliantPair,
        tracer: SteadyInertCirculation,
    ) -> Result<Self, SteadyCirculatingTracerError> {
        if liquid.elapsed_ms() != tracer.elapsed_ms() {
            return Err(SteadyCirculatingTracerError::ClockMismatch);
        }
        Ok(Self { liquid, tracer })
    }
    pub const fn elapsed_ms(&self) -> u64 {
        self.liquid.elapsed_ms()
    }

    /// Accept only a truly constant-storage step, with two matching flows.
    /// No near-steady tolerance substitutes for constant volume.
    pub fn advance(
        &mut self,
        step: StepMs,
        external_a: GaugePressurePa,
        external_b: GaugePressurePa,
        return_ml_per_s: f64,
    ) -> Result<SteadyCirculatingTracerStep, SteadyCirculatingTracerError> {
        use SteadyCirculatingTracerError as E;
        let initial = self.liquid.amounts_ml();
        let initial_bits = initial.map(f64::to_bits);
        let mut staged = *self;
        let liquid = staged
            .liquid
            .advance_with_return(step, external_a, external_b, return_ml_per_s)
            .map_err(E::Liquid)?;
        if initial_bits != staged.liquid.amounts_ml().map(f64::to_bits)
            || initial_bits != [liquid.state.a_ml, liquid.state.b_ml].map(f64::to_bits)
            || liquid.net_transferred_a_to_b_ml != 0.0
            || liquid.state.transferred_a_to_b_ml != liquid.returned_b_to_a_ml
            || liquid.state.terminal_flow_a_to_b_ml_per_s != return_ml_per_s
        {
            return Err(E::NotSteady);
        }
        let tracer = staged
            .tracer
            .advance(step, initial, return_ml_per_s)
            .map_err(E::Tracer)?;
        if staged.liquid.elapsed_ms() != staged.tracer.elapsed_ms()
            || liquid.state.elapsed_ms != staged.tracer.elapsed_ms()
            || tracer.elapsed_ms != liquid.state.elapsed_ms
        {
            return Err(E::ClockMismatch);
        }
        *self = staged;
        Ok(SteadyCirculatingTracerStep { liquid, tracer })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_opposing_flows_mix_and_changed_volume_is_rejected_atomically() {
        let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap();
        let tracer = SteadyInertCirculation::new(100.0, 0.0).unwrap();
        let mut system = SteadyCirculatingTracer::new(liquid, tracer).unwrap();
        let dt = StepMs::from_millis(1000).unwrap();
        let a = GaugePressurePa::from_pa(8.0).unwrap();
        let b = GaugePressurePa::from_pa(0.0).unwrap();
        let first = system.advance(dt, a, b, 4.0).unwrap();
        assert_eq!(first.liquid.net_transferred_a_to_b_ml, 0.0);
        assert!(first.tracer.transfer_a_to_b > 0.0);
        assert_eq!(first.tracer.a_amount + first.tracer.b_amount, 100.0);
        let mut old = system;
        assert_eq!(
            system.advance(dt, a, b, 5.0),
            Err(SteadyCirculatingTracerError::NotSteady)
        );
        assert_eq!(system, old);
        assert_eq!(system.advance(dt, a, b, 4.0), old.advance(dt, a, b, 4.0));
    }
    #[test]
    fn late_invalid_tracer_volume_and_skewed_clock_are_rejected() {
        let mut liquid = ClosedCompliantPair::new(0.0, 100.0, 1.0, 1.0, 0.5).unwrap();
        let tracer = SteadyInertCirculation::new(100.0, 0.0).unwrap();
        let dt = StepMs::from_millis(1000).unwrap();
        let a = GaugePressurePa::from_pa(100.0).unwrap();
        let b = GaugePressurePa::from_pa(0.0).unwrap();
        let mut joint = SteadyCirculatingTracer::new(liquid, tracer).unwrap();
        let prior = joint;
        assert!(matches!(
            joint.advance(dt, a, b, 0.0),
            Err(SteadyCirculatingTracerError::Tracer(_))
        ));
        assert_eq!(joint, prior);
        liquid.advance(dt, a, b).unwrap();
        assert_eq!(
            SteadyCirculatingTracer::new(liquid, tracer),
            Err(SteadyCirculatingTracerError::ClockMismatch)
        );
    }
}
