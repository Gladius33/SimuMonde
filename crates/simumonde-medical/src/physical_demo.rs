//! Two fixed, fictional arithmetic fixtures exercising independent physical
//! compartment modules. Their coefficients are chosen for a one-second
//! half-life, not from a real person or a device. Version 1 has exactly two
//! held steps: one second at equilibrium, then one second after removing
//! the external input. The fixtures have no clinical meaning.

use core::{f64::consts::LN_2, fmt};

use crate::{
    arterial_reservoir::{
        ArterialReservoir, ComplianceMlPerMmhg, FlowMlPerS, PressureMmhg, ReservoirError,
        ReservoirStep, ResistanceMmhgSPerMl, VolumeMl,
    },
    respiratory_mechanics::{
        HeldAirwayPressure, MechanicsError, PassiveCompartment, PassiveRc, PassiveStep,
    },
    units::StepMs,
};

pub const PHYSICAL_DEMO_SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicalDemoError {
    InvalidFixtureStep,
    Respiratory(MechanicsError),
    Reservoir(ReservoirError),
}

impl From<MechanicsError> for PhysicalDemoError {
    fn from(error: MechanicsError) -> Self {
        Self::Respiratory(error)
    }
}

impl From<ReservoirError> for PhysicalDemoError {
    fn from(error: ReservoirError) -> Self {
        Self::Reservoir(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicalDemo<T> {
    pub schema: u32,
    pub observations: [T; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RespirationObservation {
    pub elapsed_ms: u64,
    pub airway_pressure_cmh2o: f64,
    pub result: PassiveStep,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReservoirObservation {
    pub inflow_ml_per_s: f64,
    pub result: ReservoirStep,
}

fn step() -> Result<StepMs, PhysicalDemoError> {
    StepMs::from_millis(1000).ok_or(PhysicalDemoError::InvalidFixtureStep)
}

/// Run the passive respiratory fixture without instantiating another model.
pub fn passive_respiration() -> Result<PhysicalDemo<RespirationObservation>, PhysicalDemoError> {
    let step = step()?;
    let rc = PassiveRc::new(1.0 / (2.0 * LN_2), 2.0)?;
    let mut model = PassiveCompartment::new(rc, 8.0)?;
    let mut observe = |index: u64, pressure| {
        let result = model.step(step, HeldAirwayPressure::from_cmh2o(pressure)?)?;
        Ok::<_, MechanicsError>(RespirationObservation {
            elapsed_ms: index * step.as_millis(),
            airway_pressure_cmh2o: pressure,
            result,
        })
    };
    Ok(PhysicalDemo {
        schema: PHYSICAL_DEMO_SCHEMA,
        observations: [observe(1, 4.0)?, observe(2, 0.0)?],
    })
}

/// Run the passive storage/outflow fixture without a respiratory model.
pub fn arterial_reservoir() -> Result<PhysicalDemo<ReservoirObservation>, PhysicalDemoError> {
    let step = step()?;
    let mut model = ArterialReservoir::new(
        PressureMmhg::new(1.0)?,
        ComplianceMlPerMmhg::new(2.0)?,
        ResistanceMmhgSPerMl::new(1.0 / (2.0 * LN_2))?,
        VolumeMl::new(8.0)?,
    )?;
    let mut observe = |inflow| {
        let result = model.advance(step, FlowMlPerS::new(inflow)?)?;
        Ok::<_, ReservoirError>(ReservoirObservation {
            inflow_ml_per_s: inflow,
            result,
        })
    };
    Ok(PhysicalDemo {
        schema: PHYSICAL_DEMO_SCHEMA,
        observations: [observe(8.0 * LN_2)?, observe(0.0)?],
    })
}

fn header(out: &mut fmt::Formatter<'_>, schema: u32, fixture: &str) -> fmt::Result {
    writeln!(out, "schema={schema}")?;
    writeln!(out, "fixture={fixture}")?;
    writeln!(out, "intended_use=fictional-simulation")
}

impl fmt::Display for PhysicalDemo<RespirationObservation> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        header(out, self.schema, "passive-respiration")?;
        writeln!(
            out,
            "elapsed_ms\tairway_pressure_cmh2o\tvolume_excursion_l\talveolar_pressure_cmh2o\tdisplacement_l\taverage_flow_l_per_s\tfinal_flow_l_per_s"
        )?;
        for row in self.observations {
            let r = row.result;
            writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                row.elapsed_ms,
                row.airway_pressure_cmh2o,
                r.volume_excursion_l,
                r.alveolar_pressure_cmh2o,
                r.displacement_l,
                r.average_flow_l_per_s,
                r.final_flow_l_per_s
            )?;
        }
        Ok(())
    }
}

impl fmt::Display for PhysicalDemo<ReservoirObservation> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        header(out, self.schema, "arterial-reservoir")?;
        writeln!(
            out,
            "elapsed_ms\tinflow_ml_per_s\texcess_volume_ml\trelative_pressure_mmhg\tupstream_pressure_mmhg\toutflow_ml_per_s\tentered_ml\texited_ml"
        )?;
        for row in self.observations {
            let r = row.result;
            writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                r.end.elapsed.as_millis(),
                row.inflow_ml_per_s,
                r.end.excess_volume.get(),
                r.end.relative_pressure.get(),
                r.end.upstream_pressure.get(),
                r.end.outflow.get(),
                r.entered.get(),
                r.exited.get()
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
    fn respiration_record_proves_equilibrium_then_signed_half_life() {
        let record = passive_respiration().unwrap();
        assert_eq!(record.schema, 1);
        let [first, second] = record.observations;
        assert_eq!([first.elapsed_ms, second.elapsed_ms], [1000, 2000]);
        close(first.result.volume_excursion_l, 8.0);
        close(first.result.final_flow_l_per_s, 0.0);
        close(first.result.displacement_l, 0.0);
        close(second.result.volume_excursion_l, 4.0);
        close(second.result.alveolar_pressure_cmh2o, 2.0);
        close(second.result.displacement_l, -4.0);
        close(second.result.average_flow_l_per_s, -4.0);
        close(second.result.final_flow_l_per_s, -4.0 * LN_2);
        let text = record.to_string();
        assert!(text.starts_with(
            "schema=1\nfixture=passive-respiration\nintended_use=fictional-simulation\n"
        ));
        assert_eq!(text.lines().count(), 6);
        assert!(text.lines().nth(3).unwrap().ends_with("final_flow_l_per_s"));
    }

    #[test]
    fn reservoir_record_proves_equilibrium_then_half_life_and_volume_budget() {
        let record = arterial_reservoir().unwrap();
        let [first, second] = record.observations;
        assert_eq!(
            [
                first.result.end.elapsed.as_millis(),
                second.result.end.elapsed.as_millis()
            ],
            [1000, 2000]
        );
        close(first.result.end.excess_volume.get(), 8.0);
        close(first.result.entered.get(), 8.0 * LN_2);
        close(first.result.exited.get(), first.result.entered.get());
        close(second.result.end.excess_volume.get(), 4.0);
        close(second.result.end.relative_pressure.get(), 2.0);
        close(second.result.end.upstream_pressure.get(), 3.0);
        close(second.result.entered.get(), 0.0);
        close(second.result.exited.get(), 4.0);
        close(second.result.end.outflow.get(), 4.0 * LN_2);
        let text = record.to_string();
        assert!(text.starts_with(
            "schema=1\nfixture=arterial-reservoir\nintended_use=fictional-simulation\n"
        ));
        assert_eq!(text.lines().count(), 6);
        assert!(
            text.lines()
                .nth(3)
                .unwrap()
                .ends_with("entered_ml\texited_ml")
        );
    }
}
