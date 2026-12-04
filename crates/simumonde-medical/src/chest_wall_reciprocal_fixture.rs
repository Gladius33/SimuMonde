//! Same liquid pair and air drive with or without a cavity occupancy term.
//! These are mathematical proof values, not clinical or patient data.

use crate::{
    chest_wall_closed_return::ChestWallClosedReturnSystem,
    chest_wall_closed_system::{ChestWallClosedError, HeldChestWallPhase},
    chest_wall_mechanics::{ChestWallError, ChestWallMechanics},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError},
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    units::StepMs,
};
use std::{f64::consts::LN_2, fmt::Write as _};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReciprocalFixtureError {
    Duration,
    Air(ChestWallError),
    Liquid(ClosedCompliantPairError),
    Joint(ChestWallClosedError),
    Airway(MechanicsError),
    Gauge(GaugeError),
}

/// Alter only the occupancy law. The first liquid change may affect the
/// next wall phase, never the state from which that liquid step began.
pub fn run_reciprocal_fixture() -> Result<String, ReciprocalFixtureError> {
    use ReciprocalFixtureError as E;
    let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).map_err(E::Air)?;
    let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, LN_2 / 2.0).map_err(E::Liquid)?;
    let mut unlinked = ChestWallClosedReturnSystem::new(air, liquid).map_err(E::Joint)?;
    let mut reciprocal = ChestWallReciprocalPair::new(air, liquid, 100.0).map_err(E::Joint)?;
    let held = HeldChestWallPhase {
        airway: HeldAirwayPressure::from_cmh2o(1.0).map_err(E::Airway)?,
        muscle: HeldAirwayPressure::from_cmh2o(0.0).map_err(E::Airway)?,
        external_b: GaugePressurePa::from_pa(0.0).map_err(E::Gauge)?,
    };
    let dt = StepMs::from_millis(1000).ok_or(E::Duration)?;
    let mut report = String::from(concat!(
        "schema=1\nmodel=chest-wall-reciprocal-fixture\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "coupling=committed-volume-and-pressure-held-over-phase\n",
        "branch\telapsed_ms\toccupancy_displacement_l\tair_region_0_l\texternal_a_pa\ta_ml\tb_ml\n"
    ));
    for _ in 0..3 {
        let a = unlinked.advance(dt, held, 0.0).map_err(E::Joint)?;
        let b = reciprocal.advance(dt, held, 0.0).map_err(E::Joint)?;
        for (name, d, air, gauge, liq) in [
            ("one-way", 0.0, a.air, a.applied_external_a, a.liquid.state),
            (
                "two-way",
                b.held_liquid_displacement_l,
                b.air,
                b.applied_external_a,
                b.liquid.state,
            ),
        ] {
            writeln!(
                report,
                "{name}\t{}\t{d}\t{}\t{}\t{}\t{}",
                liq.elapsed_ms,
                air.volumes_l[0],
                gauge.pascals(),
                liq.a_ml,
                liq.b_ml,
            )
            .expect("writing to a String is infallible");
        }
    }
    Ok(report)
}
