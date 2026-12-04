//! Offline numerical qualification of one fictional held input. The
//! exact reference assumes a continuous shared mechanical signal; the
//! implementation holds a sample when advancing the liquid branch.

use crate::{
    chest_wall_closed_system::{ChestWallClosedError, ChestWallClosedSystem, HeldChestWallPhase},
    chest_wall_mechanics::{ChestWallError, ChestWallMechanics},
    chest_wall_phase_refinement::{
        ChestWallRefinementError, RefinementTolerance, compare_held_phase,
    },
    chest_wall_reference::continuous_wall_fixture_reference,
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError},
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    units::StepMs,
};
use std::{f64::consts::LN_2, fmt::Write as _};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChestWallResolutionError {
    Duration,
    Air(ChestWallError),
    Liquid(ClosedCompliantPairError),
    Joint(ChestWallClosedError),
    Airway(MechanicsError),
    Gauge(GaugeError),
    Refinement(ChestWallRefinementError),
}

/// Show how smaller samples change both terminal quantities, rather
/// than calling the coarse/fine distance a certified error estimate.
pub fn run_chest_wall_resolution_fixture() -> Result<String, ChestWallResolutionError> {
    use ChestWallResolutionError as E;
    let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).map_err(E::Air)?;
    let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, LN_2 / 2.0).map_err(E::Liquid)?;
    let initial = ChestWallClosedSystem::new(air, liquid).map_err(E::Joint)?;
    let phase = HeldChestWallPhase {
        airway: HeldAirwayPressure::from_cmh2o(1.0).map_err(E::Airway)?,
        muscle: HeldAirwayPressure::from_cmh2o(0.0).map_err(E::Airway)?,
        external_b: GaugePressurePa::from_pa(0.0).map_err(E::Gauge)?,
    };
    let duration = StepMs::from_millis(1000).ok_or(E::Duration)?;
    let exact = continuous_wall_fixture_reference(duration);
    let mut trace = String::from(concat!(
        "schema=1\nmodel=chest-wall-resolution-fixture\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "reference=continuous-symmetric-engineering-ode\n",
        "substeps\telapsed_ms\tair_l\tliquid_a_ml\tair_reference_l\tliquid_reference_ml\tair_abs_error_l\tliquid_abs_error_ml\n"
    ));
    for n in [1, 5, 25] {
        let mut model = initial;
        let row = compare_held_phase(
            &mut model,
            duration,
            phase,
            n,
            RefinementTolerance {
                air_l: 1.0,
                liquid_a_ml: 20.0,
                pleural_cmh2o: 1.0,
            },
        )
        .map_err(E::Refinement)?;
        let air = row.fine.air.volumes_l[0];
        let liquid = row.fine.liquid.a_ml;
        writeln!(
            trace,
            "{}\t{}\t{air}\t{liquid}\t{}\t{}\t{}\t{}",
            row.fine_substeps,
            row.end_ms,
            exact.air_l,
            exact.liquid_a_ml,
            (air - exact.air_l).abs(),
            (liquid - exact.liquid_a_ml).abs()
        )
        .expect("writing to a String is infallible");
    }
    Ok(trace)
}
