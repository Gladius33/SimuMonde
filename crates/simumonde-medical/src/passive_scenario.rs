//! An explicitly programmed fictional scenario across three passive modules.
//!
//! The held mechanical inputs and signed inventory commands are scripted, not
//! derived from one another. Model coefficients give a one-second half-life
//! for arithmetic checking only. No person, device, quantitative
//! physiological claim, calibration, or diagnostic/treatment meaning is
//! represented. The versioned trace is not a clinical format.

use core::{f64::consts::LN_2, fmt};

use crate::{
    arterial_reservoir::{
        ArterialReservoir, ComplianceMlPerMmhg, FlowMlPerS, PressureMmhg, ReservoirError,
        ResistanceMmhgSPerMl, VolumeMl,
    },
    coupled_passive::{
        CoupledError, CoupledPassive, CoupledPassiveStep, PassiveBatchError, PassiveInput,
    },
    exchange_contract::{ExchangeDirection, ExchangeStores, Nanomoles},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError, PassiveCompartment, PassiveRc},
    subject::{BUILTIN_ADULT, SyntheticSubjectId},
    units::StepMs,
};

pub const PASSIVE_SCENARIO_SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassiveScenarioError {
    InvalidScript,
    Reservoir(ReservoirError),
    Mechanics(MechanicsError),
    Coupling(CoupledError),
    Batch(PassiveBatchError),
}

impl From<ReservoirError> for PassiveScenarioError {
    fn from(error: ReservoirError) -> Self {
        Self::Reservoir(error)
    }
}

impl From<MechanicsError> for PassiveScenarioError {
    fn from(error: MechanicsError) -> Self {
        Self::Mechanics(error)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScenarioEvent {
    Equilibrium,
    TransferForward,
    TransferReverse,
}

impl ScenarioEvent {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Equilibrium => "equilibrium",
            Self::TransferForward => "transfer-forward",
            Self::TransferReverse => "transfer-reverse",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScenarioObservation {
    pub event: ScenarioEvent,
    pub step_ms: u64,
    pub held_airway_cmh2o: f64,
    pub held_inflow_ml_per_s: f64,
    /// Positive is air-to-fluid, negative fluid-to-air.
    pub air_to_fluid_nmol: i64,
    pub result: CoupledPassiveStep,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassiveScenario {
    pub schema: u32,
    pub subject: SyntheticSubjectId,
    pub observations: [ScenarioObservation; 3],
}

#[derive(Clone, Copy)]
pub(crate) struct ScriptedStep {
    event: ScenarioEvent,
    ms: u64,
    airway: f64,
    inflow: f64,
    transfer: i64,
}

impl ScriptedStep {
    pub(crate) fn input(self) -> Result<PassiveInput, PassiveScenarioError> {
        Ok(PassiveInput {
            duration: StepMs::from_millis(self.ms).ok_or(PassiveScenarioError::InvalidScript)?,
            airway: HeldAirwayPressure::from_cmh2o(self.airway)?,
            hydraulic_inflow: FlowMlPerS::new(self.inflow)?,
            transfer_direction: if self.transfer < 0 {
                ExchangeDirection::FluidToAir
            } else {
                ExchangeDirection::AirToFluid
            },
            transfer_amount: Nanomoles::new(self.transfer.unsigned_abs()),
        })
    }

    pub(crate) fn observe(self, result: CoupledPassiveStep) -> ScenarioObservation {
        ScenarioObservation {
            event: self.event,
            step_ms: self.ms,
            held_airway_cmh2o: self.airway,
            held_inflow_ml_per_s: self.inflow,
            air_to_fluid_nmol: self.transfer,
            result,
        }
    }
}

pub(crate) fn scenario_start_and_steps()
-> Result<(CoupledPassive, [ScriptedStep; 3]), PassiveScenarioError> {
    let resistance = 1.0 / (2.0 * LN_2);
    let at_equilibrium = 8.0 * LN_2;
    let reservoir = ArterialReservoir::new(
        PressureMmhg::new(1.0)?,
        ComplianceMlPerMmhg::new(2.0)?,
        ResistanceMmhgSPerMl::new(resistance)?,
        VolumeMl::new(8.0)?,
    )?;
    let respiratory = PassiveCompartment::new(PassiveRc::new(resistance, 2.0)?, 8.0)?;
    let inventory = ExchangeStores::new(Nanomoles::new(12), Nanomoles::new(8));
    let system = CoupledPassive::new(Some(reservoir), Some(respiratory), Some(inventory))
        .map_err(PassiveScenarioError::Coupling)?;

    let steps = [
        ScriptedStep {
            event: ScenarioEvent::Equilibrium,
            ms: 500,
            airway: 4.0,
            inflow: at_equilibrium,
            transfer: 0,
        },
        ScriptedStep {
            event: ScenarioEvent::TransferForward,
            ms: 1000,
            airway: 0.0,
            inflow: 0.0,
            transfer: 7,
        },
        ScriptedStep {
            event: ScenarioEvent::TransferReverse,
            ms: 2000,
            airway: 4.0,
            inflow: at_equilibrium,
            transfer: -3,
        },
    ];
    Ok((system, steps))
}

/// Run the fixed script in one atomic batch and return only committed rows.
pub fn passive_scenario() -> Result<PassiveScenario, PassiveScenarioError> {
    let (mut system, [a, b, c]) = scenario_start_and_steps()?;
    let frames = system
        .advance_batch(&[a.input()?, b.input()?, c.input()?])
        .map_err(PassiveScenarioError::Batch)?;
    let [first, second, third]: [_; 3] = frames
        .try_into()
        .map_err(|_| PassiveScenarioError::InvalidScript)?;

    Ok(PassiveScenario {
        schema: PASSIVE_SCENARIO_SCHEMA,
        subject: BUILTIN_ADULT.id(),
        observations: [a.observe(first), b.observe(second), c.observe(third)],
    })
}

impl fmt::Display for PassiveScenario {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_scenario(out, self.schema, self.subject, &self.observations)
    }
}

pub(crate) fn fmt_scenario(
    out: &mut fmt::Formatter<'_>,
    schema: u32,
    subject: SyntheticSubjectId,
    rows: &[ScenarioObservation],
) -> fmt::Result {
    writeln!(out, "schema={schema}")?;
    writeln!(out, "fixture=passive-scenario")?;
    writeln!(out, "intended_use=fictional-simulation")?;
    writeln!(out, "subject={}", subject)?;
    writeln!(
        out,
        concat!(
            "event\tstep_ms\telapsed_ms\theld_airway_cmh2o\theld_inflow_ml_per_s\t",
            "air_to_fluid_nmol\tair_nmol\tfluid_nmol\ttotal_nmol\t",
            "excursion_l\talveolar_cmh2o\tdisplacement_l\tmean_air_flow_l_per_s\tfinal_air_flow_l_per_s\t",
            "excess_storage_ml\tupstream_mmhg\toutflow_ml_per_s\tentered_ml\texited_ml"
        )
    )?;
    for row in rows {
        let frame = row.result;
        let r = frame.respiratory;
        let h = frame.hydraulic;
        writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.event.label(),
            row.step_ms,
            frame.elapsed.as_millis(),
            row.held_airway_cmh2o,
            row.held_inflow_ml_per_s,
            row.air_to_fluid_nmol,
            frame.exchange.air().get(),
            frame.exchange.fluid().get(),
            frame.exchange.total_nanomoles(),
            r.volume_excursion_l,
            r.alveolar_pressure_cmh2o,
            r.displacement_l,
            r.average_flow_l_per_s,
            r.final_flow_l_per_s,
            h.end.excess_volume.get(),
            h.end.upstream_pressure.get(),
            h.end.outflow.get(),
            h.entered.get(),
            h.exited.get(),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() <= 1e-12, "{actual} != {expected}");
    }

    #[test]
    fn exact_timeline_inventory_reversal_and_analytic_held_pressure_flow() {
        let scenario = passive_scenario().unwrap();
        assert_eq!(scenario.subject.as_str(), "sim-adult-demo-01");
        assert_eq!(scenario.schema, 1);
        let mut previous_store = 8.0;
        for (index, row) in scenario.observations.into_iter().enumerate() {
            let f = row.result;
            assert_eq!(
                row.event,
                [
                    ScenarioEvent::Equilibrium,
                    ScenarioEvent::TransferForward,
                    ScenarioEvent::TransferReverse
                ][index]
            );
            assert_eq!(row.step_ms, [500, 1000, 2000][index]);
            assert_eq!(f.elapsed.as_millis(), [500, 1500, 3500][index]);
            assert_eq!(f.elapsed, f.hydraulic.end.elapsed);
            assert_eq!(row.air_to_fluid_nmol, [0, 7, -3][index]);
            assert_eq!(
                [f.exchange.air().get(), f.exchange.fluid().get()],
                [[12, 8], [5, 15], [8, 12]][index]
            );
            assert_eq!(f.exchange.total_nanomoles(), 20);
            let volume = [8.0, 4.0, 7.0][index];
            close(f.respiratory.volume_excursion_l, volume);
            close(f.respiratory.alveolar_pressure_cmh2o, volume / 2.0);
            close(f.respiratory.displacement_l, [0.0, -4.0, 3.0][index]);
            close(f.respiratory.average_flow_l_per_s, [0.0, -4.0, 1.5][index]);
            close(
                f.respiratory.final_flow_l_per_s,
                [0.0, -4.0 * LN_2, LN_2][index],
            );
            close(f.hydraulic.end.excess_volume.get(), volume);
            close(f.hydraulic.end.upstream_pressure.get(), 1.0 + volume / 2.0);
            close(f.hydraulic.end.outflow.get(), volume * LN_2);
            close(
                previous_store + f.hydraulic.entered.get() - f.hydraulic.exited.get(),
                volume,
            );
            previous_store = volume;
        }
    }

    #[test]
    fn versioned_tsv_has_three_ordered_observations_with_explicit_units() {
        let text = passive_scenario().unwrap().to_string();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(
            &lines[..4],
            [
                "schema=1",
                "fixture=passive-scenario",
                "intended_use=fictional-simulation",
                "subject=sim-adult-demo-01"
            ]
        );
        assert!(lines[4].contains("air_to_fluid_nmol"));
        assert!(lines[4].contains("alveolar_cmh2o"));
        assert_eq!(lines.len(), 8);
        let columns = lines[4].split('\t').count();
        for (line, event) in
            lines[5..]
                .iter()
                .zip(["equilibrium", "transfer-forward", "transfer-reverse"])
        {
            assert_eq!(line.split('\t').next(), Some(event));
            assert_eq!(line.split('\t').count(), columns);
        }
    }
}
