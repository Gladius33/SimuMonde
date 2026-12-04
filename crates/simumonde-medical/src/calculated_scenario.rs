//! A fixed fictional comparison of concentration-driven inventory transfers.
//!
//! The three held inputs represent arithmetic: start with equal concentrations,
//! decrease the first store's effective volume, then raise it. No inventory
//! amount or direction is prescribed: the passive law uses the mechanical
//! end-step volumes and the inventory preceding that transfer. The signed
//! concentration difference can therefore be compared with the committed
//! proposal. Fixtures are not calibrated and have no clinical meaning.

use core::{f64::consts::LN_2, fmt};

use crate::{
    arterial_reservoir::{
        ArterialReservoir, ComplianceMlPerMmhg, FlowMlPerS, PressureMmhg, ReservoirError,
        ResistanceMmhgSPerMl, VolumeMl,
    },
    coupled_passive::{
        CalculatedCoupledError, CalculatedPassiveInput, CalculatedPassiveStep, CoupledError,
        CoupledPassive,
    },
    exchange_contract::{ExchangeDirection, ExchangeStores, Nanomoles},
    passive_transfer::{PassiveTransferLaw, TransferLawError},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError, PassiveCompartment, PassiveRc},
    subject::{BUILTIN_ADULT, SyntheticSubjectId},
    units::StepMs,
};

pub const CALCULATED_SCENARIO_SCHEMA: u32 = 1;
pub(crate) const BASELINE_AIR_L: f64 = 1.0;
pub(crate) const BASELINE_FLUID_L: f64 = 0.992;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalculatedScenarioError {
    InvalidScript,
    Reservoir(ReservoirError),
    Mechanics(MechanicsError),
    Coupling(CoupledError),
    Law(TransferLawError),
    Step(CalculatedCoupledError),
}

impl From<ReservoirError> for CalculatedScenarioError {
    fn from(error: ReservoirError) -> Self {
        Self::Reservoir(error)
    }
}

impl From<MechanicsError> for CalculatedScenarioError {
    fn from(error: MechanicsError) -> Self {
        Self::Mechanics(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalculatedObservation {
    pub event: &'static str,
    pub held_airway_cmh2o: f64,
    pub held_inflow_ml_per_s: f64,
    pub air_volume_l: f64,
    pub fluid_volume_l: f64,
    pub before_air_nmol: u64,
    pub before_fluid_nmol: u64,
    pub step: CalculatedPassiveStep,
}

impl CalculatedObservation {
    /// Pre-transfer air minus fluid concentration, at the end-step volumes.
    pub fn concentration_difference_nmol_per_l(self) -> f64 {
        self.before_air_nmol as f64 / self.air_volume_l
            - self.before_fluid_nmol as f64 / self.fluid_volume_l
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalculatedScenario {
    pub schema: u32,
    pub subject: SyntheticSubjectId,
    pub observations: [CalculatedObservation; 3],
}

pub fn calculated_scenario() -> Result<CalculatedScenario, CalculatedScenarioError> {
    run([0.0, -0.5, 0.5])
}

pub(crate) fn start_calculated_fixture()
-> Result<(CoupledPassive, PassiveTransferLaw), CalculatedScenarioError> {
    let reservoir = ArterialReservoir::new(
        PressureMmhg::new(1.0)?,
        ComplianceMlPerMmhg::new(2.0)?,
        ResistanceMmhgSPerMl::new(1.0 / (2.0 * LN_2))?,
        VolumeMl::new(8.0)?,
    )?;
    let respiratory = PassiveCompartment::new(PassiveRc::new(1.0 / LN_2, 1.0)?, 0.0)?;
    let stores = ExchangeStores::new(Nanomoles::new(50), Nanomoles::new(50));
    let system = CoupledPassive::new(Some(reservoir), Some(respiratory), Some(stores))
        .map_err(CalculatedScenarioError::Coupling)?;
    let law = PassiveTransferLaw::from_conductance(0.5).map_err(CalculatedScenarioError::Law)?;
    Ok((system, law))
}

fn run(airway: [f64; 3]) -> Result<CalculatedScenario, CalculatedScenarioError> {
    let duration = StepMs::from_millis(1000).ok_or(CalculatedScenarioError::InvalidScript)?;
    let held_inflow = 8.0 * LN_2;
    let (mut system, law) = start_calculated_fixture()?;
    let mut advance = |event, pressure| {
        let before = system.exchange_stores();
        let step = system
            .advance_with_transfer_law(
                CalculatedPassiveInput {
                    duration,
                    airway: HeldAirwayPressure::from_cmh2o(pressure)?,
                    hydraulic_inflow: FlowMlPerS::new(held_inflow)?,
                    baseline_air_volume_l: BASELINE_AIR_L,
                    baseline_fluid_volume_l: BASELINE_FLUID_L,
                },
                law,
            )
            .map_err(CalculatedScenarioError::Step)?;
        Ok::<_, CalculatedScenarioError>(CalculatedObservation {
            event,
            held_airway_cmh2o: pressure,
            held_inflow_ml_per_s: held_inflow,
            air_volume_l: BASELINE_AIR_L + step.committed.respiratory.volume_excursion_l,
            fluid_volume_l: BASELINE_FLUID_L
                + step.committed.hydraulic.end.excess_volume.get() / 1000.0,
            before_air_nmol: before.air().get(),
            before_fluid_nmol: before.fluid().get(),
            step,
        })
    };
    Ok(CalculatedScenario {
        schema: CALCULATED_SCENARIO_SCHEMA,
        subject: BUILTIN_ADULT.id(),
        observations: [
            advance("equal-concentration", airway[0])?,
            advance("compressed-air-store", airway[1])?,
            advance("expanded-air-store", airway[2])?,
        ],
    })
}

impl fmt::Display for CalculatedScenario {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(out, "schema={}", self.schema)?;
        writeln!(out, "fixture=calculated-scenario")?;
        writeln!(out, "intended_use=fictional-simulation")?;
        writeln!(out, "subject={}", self.subject)?;
        writeln!(
            out,
            concat!(
                "event\telapsed_ms\theld_airway_cmh2o\theld_inflow_ml_per_s\t",
                "air_volume_l\tfluid_volume_l\tdelta_concentration_nmol_per_l\t",
                "transfer_direction\ttransfer_nmol\tbefore_air_nmol\tbefore_fluid_nmol\t",
                "after_air_nmol\tafter_fluid_nmol\ttotal_nmol"
            )
        )?;
        for row in self.observations {
            let frame = row.step.committed;
            let proposal = row.step.proposal;
            let direction = if proposal.amount.get() == 0 {
                "none"
            } else {
                match proposal.direction {
                    ExchangeDirection::AirToFluid => "air-to-fluid",
                    ExchangeDirection::FluidToAir => "fluid-to-air",
                }
            };
            writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                row.event,
                frame.elapsed.as_millis(),
                row.held_airway_cmh2o,
                row.held_inflow_ml_per_s,
                row.air_volume_l,
                row.fluid_volume_l,
                row.concentration_difference_nmol_per_l(),
                direction,
                proposal.amount.get(),
                row.before_air_nmol,
                row.before_fluid_nmol,
                frame.exchange.air().get(),
                frame.exchange.fluid().get(),
                frame.exchange.total_nanomoles()
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() <= 1e-12, "{actual} != {expected}");
    }

    #[test]
    fn exact_conservation_and_predictable_concentration_reversal() {
        let result = calculated_scenario().unwrap();
        let [first, second, third] = result.observations;
        assert_eq!(result.subject.as_str(), "sim-adult-demo-01");
        assert_eq!(result.schema, 1);
        for (index, row) in result.observations.into_iter().enumerate() {
            assert_eq!(
                row.step.committed.elapsed.as_millis(),
                [1000, 2000, 3000][index]
            );
            close(row.air_volume_l, [1.0, 0.75, 1.125][index]);
            close(row.fluid_volume_l, 1.0);
            assert_eq!(row.step.committed.exchange.total_nanomoles(), 100);
        }

        // Equilibrium air is 100 * V_air / (V_air + V_fluid). The held
        // conductance 0.5 moves about 4.92 forward, then 4.24 backward;
        // round down to whole nanomoles, neither perturbation overshoots.
        close(first.concentration_difference_nmol_per_l(), 0.0);
        assert_eq!(first.step.proposal.amount.get(), 0);
        close(
            second.concentration_difference_nmol_per_l(),
            50.0 / 0.75 - 50.0,
        );
        assert_eq!(
            second.step.proposal.direction,
            ExchangeDirection::AirToFluid
        );
        assert_eq!(second.step.proposal.amount.get(), 4);
        assert_eq!(second.step.committed.exchange.air().get(), 46);
        close(
            third.concentration_difference_nmol_per_l(),
            46.0 / 1.125 - 54.0,
        );
        assert_eq!(third.step.proposal.direction, ExchangeDirection::FluidToAir);
        assert_eq!(third.step.proposal.amount.get(), 4);
        assert_eq!(third.step.committed.exchange.air().get(), 50);
    }

    #[test]
    fn holding_mechanics_unchanged_does_not_make_scheduled_transfers() {
        let control = run([0.0; 3]).unwrap();
        for row in control.observations {
            assert_eq!(row.step.proposal.amount.get(), 0);
            close(row.concentration_difference_nmol_per_l(), 0.0);
        }
        let text = calculated_scenario().unwrap().to_string();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 8);
        assert_eq!(lines[0], "schema=1");
        assert_eq!(lines[1], "fixture=calculated-scenario");
        assert_eq!(lines[2], "intended_use=fictional-simulation");
        assert!(lines[4].contains("delta_concentration_nmol_per_l"));
        assert_eq!(lines[5].split('\t').nth(7), Some("none"));
        assert_eq!(lines[6].split('\t').nth(7), Some("air-to-fluid"));
        assert_eq!(lines[7].split('\t').nth(7), Some("fluid-to-air"));
    }
}
