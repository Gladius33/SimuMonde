//! Two arbitrary held pressures exercise unequal relaxation and opposition.
//!
//! The model can produce a near-zero net flow while each branch's final
//! flow is nonzero. These are simultaneous model observations, not verified
//! physiological measurements or gas transport.

use std::{f64::consts::LN_2, fmt};

use crate::{
    parallel_respiration::{
        ParallelRespiration, ParallelRespirationError, ParallelRespirationStep,
    },
    respiratory_flow_balance::{RespiratoryFlowBalance, RespiratoryFlowBalanceError, flow_balance},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError, PassiveCompartment, PassiveRc},
    units::StepMs,
};

#[derive(Debug)]
pub enum ParallelFixtureError {
    Duration,
    Parameters(MechanicsError),
    Model(ParallelRespirationError),
    Balance(RespiratoryFlowBalanceError),
}

impl From<MechanicsError> for ParallelFixtureError {
    fn from(error: MechanicsError) -> Self {
        Self::Parameters(error)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ParallelRespirationFixture {
    phases: [(ParallelRespirationStep, RespiratoryFlowBalance); 2],
}

pub fn run_parallel_respiration_fixture() -> Result<ParallelRespirationFixture, ParallelFixtureError>
{
    let fast = PassiveCompartment::new(PassiveRc::new(0.5 / LN_2, 1.0)?, 0.0)?;
    let slow = PassiveCompartment::new(PassiveRc::new(1.0 / LN_2, 1.0)?, 0.0)?;
    let mut model = ParallelRespiration::new([fast, slow]);
    let duration = StepMs::from_millis(1000).ok_or(ParallelFixtureError::Duration)?;
    let mut phase = |pressure| {
        let step = model
            .advance(duration, HeldAirwayPressure::from_cmh2o(pressure)?)
            .map_err(ParallelFixtureError::Model)?;
        let flow = flow_balance(step.regions.map(|region| region.final_flow_l_per_s))
            .map_err(ParallelFixtureError::Balance)?;
        Ok::<_, ParallelFixtureError>((step, flow))
    };
    Ok(ParallelRespirationFixture {
        phases: [phase(2.0)?, phase(1.25)?],
    })
}

impl fmt::Display for ParallelRespirationFixture {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            out,
            "schema=1\nmodel=parallel-respiration\nintended_use=fictional-simulation\nclinical_use=unsupported\nflow_observation=instantaneous-phase-end"
        )?;
        writeln!(
            out,
            "elapsed_ms\tfast_volume_l\tslow_volume_l\ttotal_displacement_l\tfast_flow_l_per_s\tslow_flow_l_per_s\tnet_l_per_s\topposed_l_per_s"
        )?;
        for (frame, balance) in &self.phases {
            let [fast, slow] = frame.regions;
            writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                frame.elapsed_ms,
                fast.volume_excursion_l,
                slow.volume_excursion_l,
                frame.total_displacement_l,
                fast.final_flow_l_per_s,
                slow.final_flow_l_per_s,
                balance.net_l_per_s,
                balance.opposed_l_per_s,
            )?;
        }
        Ok(())
    }
}
