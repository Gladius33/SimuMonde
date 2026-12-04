//! Two imposed pressure phases from an analytically periodic state.
//! This purposely excludes pumping, control and human calibration.

use std::{f64::consts::LN_2, fmt::Write as _};

use crate::{
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    closed_shared_pressure::{ClosedSharedPressure, ClosedSharedPressureError, HeldClosedPressure},
    parallel_respiration_periodic::{
        ParallelRespirationPeriodicError, periodic_parallel_respiration,
    },
    respiratory_mechanics::{MechanicsError, PassiveRc},
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    units::StepMs,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClosedPressureCycleError {
    Duration,
    Gauge(GaugeError),
    Mechanics(MechanicsError),
    RespiratoryPeriodic(ParallelRespirationPeriodicError),
    Liquid(ClosedCompliantPairError),
    Joint(ClosedSharedPressureError),
}

/// Compute both initial states without a warm-up, then expose two cycles
/// from the actual simultaneous solver and its measured transfer.
pub fn run_closed_shared_pressure_cycle() -> Result<String, ClosedPressureCycleError> {
    use ClosedPressureCycleError as Error;

    let zero = GaugePressurePa::from_pa(0.0).map_err(Error::Gauge)?;
    let loaded = HeldClosedPressure {
        airway: GaugePressurePa::from_cmh2o(4.0).map_err(Error::Gauge)?,
        external_a: GaugePressurePa::from_cmh2o(1.0).map_err(Error::Gauge)?,
        external_b: zero,
    };
    let released = HeldClosedPressure {
        external_a: zero,
        ..loaded
    };
    let dt = StepMs::from_millis(1000).ok_or(Error::Duration)?;
    let drive = |v: HeldClosedPressure| {
        v.airway
            .airway_relative_to(v.external_a)
            .map_err(Error::Gauge)
    };
    let resp = periodic_parallel_respiration(
        [
            PassiveRc::new(1.0 / LN_2, 1.0).map_err(Error::Mechanics)?,
            PassiveRc::new(0.5 / LN_2, 1.0).map_err(Error::Mechanics)?,
        ],
        (dt, drive(loaded)?),
        (dt, drive(released)?),
    )
    .map_err(Error::RespiratoryPeriodic)?;
    let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, LN_2 / 2.0)
        .map_err(Error::Liquid)?
        .periodic_pair(
            (dt, loaded.external_a, loaded.external_b),
            (dt, released.external_a, released.external_b),
        )
        .map_err(Error::Liquid)?;
    let [air_0, air_1] = resp.volume_excursions_l();
    let [a, b] = liquid.amounts_ml();
    let mut system = ClosedSharedPressure::new(resp, liquid).map_err(Error::Joint)?;
    let mut report = String::from(concat!(
        "schema=1\nmodel=closed-shared-pressure-cycle\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "initialization=analytic-two-phase-fixed-point\n",
        "phase\telapsed_ms\tregion_0_l\tregion_1_l\ta_ml\tb_ml\ttransfer_a_to_b_ml\n"
    ));
    writeln!(report, "initial\t0\t{air_0}\t{air_1}\t{a}\t{b}\t0")
        .expect("writing to a String is infallible");
    for (phase, input) in [("load", loaded), ("release", released)]
        .into_iter()
        .cycle()
        .take(4)
    {
        let row = system.advance(dt, input).map_err(Error::Joint)?;
        writeln!(
            report,
            "{phase}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.liquid.elapsed_ms,
            row.respiratory.regions[0].volume_excursion_l,
            row.respiratory.regions[1].volume_excursion_l,
            row.liquid.a_ml,
            row.liquid.b_ml,
            row.liquid.transferred_a_to_b_ml,
        )
        .expect("writing to a String is infallible");
    }
    Ok(report)
}
