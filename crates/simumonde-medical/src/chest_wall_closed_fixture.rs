//! A fictional mechanical trace with derived chest pressure and a declared
//! held-sample connection to a sealed hydraulic pair. Numbers are artificial.

use crate::{
    chest_wall_closed_system::{ChestWallClosedError, ChestWallClosedSystem, HeldChestWallPhase},
    chest_wall_mechanics::{ChestWallError, ChestWallMechanics},
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError},
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    units::StepMs,
};
use std::{f64::consts::LN_2, fmt::Write as _};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChestWallFixtureError {
    Duration,
    Air(ChestWallError),
    Liquid(ClosedCompliantPairError),
    Joint(ChestWallClosedError),
    Airway(MechanicsError),
    Gauge(GaugeError),
}

pub fn run_chest_wall_closed_fixture() -> Result<String, ChestWallFixtureError> {
    use ChestWallFixtureError as E;
    let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).map_err(E::Air)?;
    let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, LN_2 / 2.0).map_err(E::Liquid)?;
    let mut system = ChestWallClosedSystem::new(air, liquid).map_err(E::Joint)?;
    let phase = HeldChestWallPhase {
        airway: HeldAirwayPressure::from_cmh2o(1.0).map_err(E::Airway)?,
        muscle: HeldAirwayPressure::from_cmh2o(0.0).map_err(E::Airway)?,
        external_b: GaugePressurePa::from_pa(0.0).map_err(E::Gauge)?,
    };
    let step = StepMs::from_millis(1000).ok_or(E::Duration)?;
    let mut report = String::from(concat!(
        "schema=1\nmodel=chest-wall-closed-fixture\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "coupling=committed-air-state-held-over-liquid-step\n",
        "elapsed_ms\tregion_0_l\tregion_1_l\tinternal_start_cmh2o\tinternal_end_cmh2o\tliquid_external_a_pa\ta_ml\tb_ml\ttransfer_a_to_b_ml\n"
    ));
    for _ in 0..2 {
        let row = system.advance(step, phase).map_err(E::Joint)?;
        writeln!(
            report,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.air.elapsed_ms,
            row.air.volumes_l[0],
            row.air.volumes_l[1],
            row.air.pleural_start_cmh2o,
            row.air.pleural_end_cmh2o,
            row.applied_external_a.pascals(),
            row.liquid.a_ml,
            row.liquid.b_ml,
            row.liquid.transferred_a_to_b_ml,
        )
        .expect("writing to a String is infallible");
    }
    Ok(report)
}
