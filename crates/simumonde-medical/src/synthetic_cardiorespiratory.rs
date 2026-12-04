//! Atomic, explicitly one-way joint evolution of two fictional models.
//!
//! The conversion is an input policy for software testing, not physiology.
//! It reads only already committed displacement at the preceding frontier.
//! Both advances use the same positive held interval; neither model, time,
//! nor partial output is published if either advance fails.

use crate::{
    arterial_rcr::{ArterialRcr, ArterialRcrError, ArterialRcrStep},
    arterial_reservoir::FlowMlPerS,
    parallel_respiration::{
        ParallelRespiration, ParallelRespirationError, ParallelRespirationStep,
    },
    respiratory_mechanics::HeldAirwayPressure,
    synthetic_air_liquid_coupling::{
        CouplingDecision, SyntheticCouplingError, SyntheticCouplingLaw,
    },
    units::StepMs,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyntheticCardiorespiratoryError {
    ClockMismatch,
    Coupling(SyntheticCouplingError),
    Respiratory(ParallelRespirationError),
    Arterial(ArterialRcrError),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntheticCardiorespiratoryStep {
    pub respiratory: ParallelRespirationStep,
    pub arterial: ArterialRcrStep,
    pub coupling: CouplingDecision,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntheticCardiorespiratory {
    respiration: ParallelRespiration,
    arterial: ArterialRcr,
}

impl SyntheticCardiorespiratory {
    pub fn new(
        respiration: ParallelRespiration,
        arterial: ArterialRcr,
    ) -> Result<Self, SyntheticCardiorespiratoryError> {
        if respiration.elapsed_ms() != arterial.reservoir_state().elapsed.as_millis() {
            return Err(SyntheticCardiorespiratoryError::ClockMismatch);
        }
        Ok(Self {
            respiration,
            arterial,
        })
    }

    pub const fn elapsed_ms(&self) -> u64 {
        self.respiration.elapsed_ms()
    }

    pub(crate) const fn checkpoint_parts(&self) -> (&ParallelRespiration, &ArterialRcr) {
        (&self.respiration, &self.arterial)
    }

    pub fn advance(
        &mut self,
        step: StepMs,
        airway: HeldAirwayPressure,
        inflow: FlowMlPerS,
        law: SyntheticCouplingLaw,
    ) -> Result<SyntheticCardiorespiratoryStep, SyntheticCardiorespiratoryError> {
        let coupling = law
            .apply(self.respiration.volume_excursions_l(), inflow)
            .map_err(SyntheticCardiorespiratoryError::Coupling)?;
        let mut staged = *self;
        let respiratory = staged
            .respiration
            .advance(step, airway)
            .map_err(SyntheticCardiorespiratoryError::Respiratory)?;
        let arterial = staged
            .arterial
            .advance(step, coupling.effective)
            .map_err(SyntheticCardiorespiratoryError::Arterial)?;
        if respiratory.elapsed_ms != arterial.reservoir.end.elapsed.as_millis() {
            return Err(SyntheticCardiorespiratoryError::ClockMismatch);
        }
        *self = staged;
        Ok(SyntheticCardiorespiratoryStep {
            respiratory,
            arterial,
            coupling,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        arterial_reservoir::{
            ArterialReservoir, ComplianceMlPerMmhg, PressureMmhg, ResistanceMmhgSPerMl, VolumeMl,
        },
        respiratory_mechanics::{PassiveCompartment, PassiveRc},
    };

    fn models(impedance: f64) -> (ParallelRespiration, ArterialRcr) {
        let branch = PassiveCompartment::new(PassiveRc::new(1.0, 1.0).unwrap(), 0.0).unwrap();
        let arterial = ArterialReservoir::new(
            PressureMmhg::new(1.0).unwrap(),
            ComplianceMlPerMmhg::new(1.0).unwrap(),
            ResistanceMmhgSPerMl::new(1.0).unwrap(),
            VolumeMl::new(1.0).unwrap(),
        )
        .unwrap();
        (
            ParallelRespiration::new([branch, branch]),
            ArterialRcr::new(arterial, impedance).unwrap(),
        )
    }

    fn duration() -> StepMs {
        StepMs::from_millis(1000).unwrap()
    }

    #[test]
    fn one_step_delay_controls_the_actual_arterial_state() {
        let (resp, arterial) = models(0.5);
        let mut coupled = SyntheticCardiorespiratory::new(resp, arterial).unwrap();
        let mut open = coupled;
        let flow = FlowMlPerS::new(1.0).unwrap();
        let pressure = HeldAirwayPressure::from_cmh2o(1.0).unwrap();
        let active = SyntheticCouplingLaw::new(1.0, flow).unwrap();
        let disabled = SyntheticCouplingLaw::new(0.0, flow).unwrap();
        let a = coupled.advance(duration(), pressure, flow, active).unwrap();
        assert_eq!(
            a,
            open.advance(duration(), pressure, flow, disabled).unwrap()
        );
        assert_eq!(a.coupling.prior_total_excursion_l, 0.0);
        let b = coupled.advance(duration(), pressure, flow, active).unwrap();
        let baseline = open.advance(duration(), pressure, flow, disabled).unwrap();
        let prior: f64 = a
            .respiratory
            .regions
            .iter()
            .map(|r| r.volume_excursion_l)
            .sum();
        assert_eq!(b.coupling.prior_total_excursion_l, prior);
        assert!(
            b.arterial.reservoir.end.excess_volume.get()
                < baseline.arterial.reservoir.end.excess_volume.get()
        );
        assert_eq!(b.respiratory, baseline.respiratory);
        assert_eq!(coupled.elapsed_ms(), 2000);
    }

    #[test]
    fn late_arterial_failure_leaves_both_models_and_time_unchanged() {
        let (resp, arterial) = models(f64::MAX);
        let mut joint = SyntheticCardiorespiratory::new(resp, arterial).unwrap();
        let before = joint;
        let flow = FlowMlPerS::new(2.0).unwrap();
        let law = SyntheticCouplingLaw::new(0.0, flow).unwrap();
        let pressure = HeldAirwayPressure::from_cmh2o(1.0).unwrap();
        assert!(matches!(
            joint.advance(duration(), pressure, flow, law),
            Err(SyntheticCardiorespiratoryError::Arterial(_))
        ));
        assert_eq!(joint, before);
    }

    #[test]
    fn initially_misaligned_clocks_cannot_be_joined() {
        let (mut resp, arterial) = models(0.0);
        resp.advance(duration(), HeldAirwayPressure::from_cmh2o(0.0).unwrap())
            .unwrap();
        assert!(matches!(
            SyntheticCardiorespiratory::new(resp, arterial),
            Err(SyntheticCardiorespiratoryError::ClockMismatch)
        ));
    }
}
