//! A constant-total fixture contrasts a raised regional external pressure
//! and its removal. These are engineering proof values, not an organism,
//! an estimate of pressure in a person, or a clinical setting.

use std::{f64::consts::LN_2, fmt::Write as _};

use crate::{
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    closed_shared_pressure::{ClosedSharedPressure, ClosedSharedPressureError, HeldClosedPressure},
    parallel_respiration::ParallelRespiration,
    respiratory_mechanics::{MechanicsError, PassiveCompartment, PassiveRc},
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    units::StepMs,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClosedPressureFixtureError {
    Duration,
    Gauge(GaugeError),
    Mechanics(MechanicsError),
    Liquid(ClosedCompliantPairError),
    Joint(ClosedSharedPressureError),
}

/// Apply and remove a shared gauge load while observing both transfer
/// directions and the independently calculated respiratory excursion.
pub fn run_closed_shared_pressure_fixture() -> Result<String, ClosedPressureFixtureError> {
    use ClosedPressureFixtureError as Error;

    let region = PassiveCompartment::new(
        PassiveRc::new(1.0 / LN_2, 1.0).map_err(Error::Mechanics)?,
        0.0,
    )
    .map_err(Error::Mechanics)?;
    let liquid =
        ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, LN_2 / 2.0).map_err(Error::Liquid)?;
    let mut system = ClosedSharedPressure::new(ParallelRespiration::new([region; 2]), liquid)
        .map_err(Error::Joint)?;
    let no_load = GaugePressurePa::from_pa(0.0).map_err(Error::Gauge)?;
    let held = HeldClosedPressure {
        airway: GaugePressurePa::from_cmh2o(4.0).map_err(Error::Gauge)?,
        external_a: GaugePressurePa::from_cmh2o(1.0).map_err(Error::Gauge)?,
        external_b: no_load,
    };
    let duration = StepMs::from_millis(1000).ok_or(Error::Duration)?;
    let mut report = String::from(concat!(
        "schema=1\nmodel=closed-shared-pressure\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "phase\telapsed_ms\texternal_a_pa\tdrive_cmh2o\tregion_0_l\tregion_1_l\ta_ml\tb_ml\ttransfer_a_to_b_ml\tterminal_flow_a_to_b_ml_per_s\n"
    ));
    for (phase, external_a) in [("load", held.external_a), ("release", no_load)] {
        let row = system
            .advance(duration, HeldClosedPressure { external_a, ..held })
            .map_err(Error::Joint)?;
        writeln!(
            report,
            "{phase}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.liquid.elapsed_ms,
            external_a.pascals(),
            row.drive_cmh2o,
            row.respiratory.regions[0].volume_excursion_l,
            row.respiratory.regions[1].volume_excursion_l,
            row.liquid.a_ml,
            row.liquid.b_ml,
            row.liquid.transferred_a_to_b_ml,
            row.liquid.terminal_flow_a_to_b_ml_per_s,
        )
        .expect("writing to a String is infallible");
    }
    Ok(report)
}
