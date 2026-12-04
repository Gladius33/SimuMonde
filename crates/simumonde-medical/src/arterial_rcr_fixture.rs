//! Reproducible case for the mathematical RCR model, not patient simulation.
//!
//! Two held, invented inflows have a one-second storage half-life each.
//! Initialize at their exact phase boundary, then render the upstream
//! pressure discontinuity and continuous reservoir state separately.

use std::{f64::consts::LN_2, fmt};

use crate::{
    arterial_rcr::{ArterialRcr, ArterialRcrError, ArterialRcrStep},
    arterial_rcr_periodic::{HeldFlowPhase, PeriodicError, periodic_initial_volume},
    arterial_reservoir::{
        ArterialReservoir, ComplianceMlPerMmhg, FlowMlPerS, PressureMmhg, ReservoirError,
        ResistanceMmhgSPerMl,
    },
    units::StepMs,
};

#[derive(Debug)]
pub enum RcrFixtureError {
    Duration,
    Parameters(ReservoirError),
    Periodic(PeriodicError),
    Model(ArterialRcrError),
}

impl From<ReservoirError> for RcrFixtureError {
    fn from(error: ReservoirError) -> Self {
        Self::Parameters(error)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RcrCycleFixture {
    pub initial_volume_ml: f64,
    pub phases: [ArterialRcrStep; 2],
}

pub fn run_periodic_rcr_fixture() -> Result<RcrCycleFixture, RcrFixtureError> {
    let compliance = ComplianceMlPerMmhg::new(2.0)?;
    let resistance = ResistanceMmhgSPerMl::new(0.5 / LN_2)?;
    let duration = StepMs::from_millis(1000).ok_or(RcrFixtureError::Duration)?;
    let phases = [
        HeldFlowPhase {
            duration,
            inflow: FlowMlPerS::new(8.0 * LN_2)?,
        },
        HeldFlowPhase {
            duration,
            inflow: FlowMlPerS::new(0.0)?,
        },
    ];
    let initial = periodic_initial_volume(compliance, resistance, phases)
        .map_err(RcrFixtureError::Periodic)?;
    let reservoir =
        ArterialReservoir::new(PressureMmhg::new(1.0)?, compliance, resistance, initial)?;
    let mut model = ArterialRcr::new(reservoir, 0.5).map_err(RcrFixtureError::Model)?;
    let [a, b] = phases;
    let a = model
        .advance(a.duration, a.inflow)
        .map_err(RcrFixtureError::Model)?;
    let b = model
        .advance(b.duration, b.inflow)
        .map_err(RcrFixtureError::Model)?;
    Ok(RcrCycleFixture {
        initial_volume_ml: initial.get(),
        phases: [a, b],
    })
}

impl fmt::Display for RcrCycleFixture {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            out,
            "schema=1\nmodel=arterial-rcr-cycle\nintended_use=fictional-simulation\nclinical_use=unsupported\ninitial_volume_ml={}",
            self.initial_volume_ml
        )?;
        writeln!(
            out,
            "elapsed_ms\tend_storage_ml\tentered_ml\texited_ml\tinlet_begin_mmhg\tinlet_end_mmhg\treservoir_end_mmhg"
        )?;
        for phase in &self.phases {
            writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                phase.reservoir.end.elapsed.as_millis(),
                phase.reservoir.end.excess_volume.get(),
                phase.reservoir.entered.get(),
                phase.reservoir.exited.get(),
                phase.inlet_begin.get(),
                phase.inlet_end.get(),
                phase.reservoir.end.upstream_pressure.get(),
            )?;
        }
        Ok(())
    }
}
