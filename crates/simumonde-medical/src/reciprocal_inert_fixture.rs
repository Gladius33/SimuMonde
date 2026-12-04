//! Two fictional mechanical phases with an inert scalar, no gas or patient.

use crate::{
    chest_wall_closed_system::{ChestWallClosedError, HeldChestWallPhase},
    chest_wall_mechanics::{ChestWallError, ChestWallMechanics},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    reciprocal_inert_trial::{ReciprocalInertTrial, ReciprocalInertTrialError},
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError},
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    steady_inert_circulation::{SteadyInertCirculation, SteadyInertCirculationError},
    units::StepMs,
};
use core::fmt::Write as _;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReciprocalInertFixtureError {
    Duration,
    Air(ChestWallError),
    Airway(MechanicsError),
    Liquid(ClosedCompliantPairError),
    Gauge(GaugeError),
    Pair(ChestWallClosedError),
    Tracer(SteadyInertCirculationError),
    Joint(ReciprocalInertTrialError),
}

/// The same fixed fictional initial state used by authored trials and the witness.
pub fn new_reciprocal_inert_fixture_trial()
-> Result<ReciprocalInertTrial, ReciprocalInertFixtureError> {
    use ReciprocalInertFixtureError as Error;
    let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).map_err(Error::Air)?;
    let liquid = ClosedCompliantPair::new(99.0, 101.0, 1.0, 1.0, 0.5).map_err(Error::Liquid)?;
    let pair = ChestWallReciprocalPair::new(air, liquid, 99.0).map_err(Error::Pair)?;
    let tracer = SteadyInertCirculation::new(99.0, 0.0).map_err(Error::Tracer)?;
    ReciprocalInertTrial::new(pair, tracer).map_err(Error::Joint)
}

pub fn run_reciprocal_inert_fixture() -> Result<String, ReciprocalInertFixtureError> {
    use ReciprocalInertFixtureError as Error;
    let mut trial = new_reciprocal_inert_fixture_trial()?;
    let dt = StepMs::from_millis(1000).ok_or(Error::Duration)?;
    let mut data = String::from(concat!(
        "schema=1\nmodel=reciprocal-inert-fixture\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "mixing=explicit-old-donor-per-held-phase\n",
        "elapsed_ms\theld_liquid_displacement_l\tstart_reference_a_pa\tend_air_l\ta_ml\tb_ml\t",
        "passive_ab_ml\tpassive_ba_ml\treturn_ba_ml\tnet_ab_ml\tinert_ab\tinert_ba\tinert_a\tinert_b\n"
    ));
    for (air_drive, imposed_return) in [(0.0, 1.0), (1.0, 0.0)] {
        let held = HeldChestWallPhase {
            airway: HeldAirwayPressure::from_cmh2o(air_drive).map_err(Error::Airway)?,
            muscle: HeldAirwayPressure::from_cmh2o(0.0).map_err(Error::Airway)?,
            external_b: GaugePressurePa::from_pa(0.0).map_err(Error::Gauge)?,
        };
        let row = trial
            .advance(dt, held, imposed_return)
            .map_err(Error::Joint)?;
        let m = row.mechanics;
        let l = m.liquid.liquid;
        let i = row.tracer;
        let [a, b] = m.air.volumes_l;
        writeln!(
            data,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            l.state.elapsed_ms,
            m.held_liquid_displacement_l,
            m.applied_external_a.pascals(),
            a + b,
            l.state.a_ml,
            l.state.b_ml,
            m.liquid.forward_a_to_b_ml,
            m.liquid.reverse_b_to_a_ml,
            l.returned_b_to_a_ml,
            l.net_transferred_a_to_b_ml,
            i.moved_a_to_b_amount,
            i.moved_b_to_a_amount,
            i.state.a_amount,
            i.state.b_amount,
        )
        .expect("writing to a String is infallible");
    }
    Ok(data)
}
