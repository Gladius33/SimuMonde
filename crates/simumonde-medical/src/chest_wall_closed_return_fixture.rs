//! An analytical check of a fictional active return path. The path moves
//! volume inside the sealed pair, and does not model a medical pump or heart.

use crate::{
    chest_wall_closed_return::ChestWallClosedReturnSystem,
    chest_wall_closed_system::{ChestWallClosedError, HeldChestWallPhase},
    chest_wall_mechanics::{ChestWallError, ChestWallMechanics},
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError},
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    units::StepMs,
};
use std::{f64::consts::LN_2, fmt::Write as _};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClosedReturnFixtureError {
    Duration,
    Air(ChestWallError),
    Liquid(ClosedCompliantPairError),
    Joint(ChestWallClosedError),
    Airway(MechanicsError),
    Gauge(GaugeError),
}

/// Begin with equal passive and active throughput, then expose the same
/// circulating volume to the derived wall pressure. Clear separation of
/// signed passive, imposed return and net storage effects is intentional.
pub fn run_closed_return_fixture() -> Result<String, ClosedReturnFixtureError> {
    use ClosedReturnFixtureError as E;
    let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).map_err(E::Air)?;
    let liquid = ClosedCompliantPair::new(120.0, 80.0, 1.0, 1.0, LN_2 / 2.0).map_err(E::Liquid)?;
    let mut system = ChestWallClosedReturnSystem::new(air, liquid).map_err(E::Joint)?;
    let input = HeldChestWallPhase {
        airway: HeldAirwayPressure::from_cmh2o(1.0).map_err(E::Airway)?,
        muscle: HeldAirwayPressure::from_cmh2o(0.0).map_err(E::Airway)?,
        external_b: GaugePressurePa::from_pa(0.0).map_err(E::Gauge)?,
    };
    let duration = StepMs::from_millis(1000).ok_or(E::Duration)?;
    let mut record = String::from(concat!(
        "schema=1\nmodel=closed-return-fixture\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "elapsed_ms\texternal_a_pa\ta_ml\tb_ml\tpassive_a_to_b_ml\treturn_b_to_a_ml\tnet_a_to_b_ml\tterminal_passive_a_to_b_ml_per_s\n"
    ));
    for _ in 0..2 {
        let o = system
            .advance(duration, input, 20.0 * LN_2)
            .map_err(E::Joint)?;
        let r = o.liquid;
        writeln!(
            record,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            r.state.elapsed_ms,
            o.applied_external_a.pascals(),
            r.state.a_ml,
            r.state.b_ml,
            r.state.transferred_a_to_b_ml,
            r.returned_b_to_a_ml,
            r.net_transferred_a_to_b_ml,
            r.state.terminal_flow_a_to_b_ml_per_s
        )
        .expect("writing to a String is infallible");
    }
    Ok(record)
}
