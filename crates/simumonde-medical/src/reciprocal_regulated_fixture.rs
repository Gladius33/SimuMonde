//! Two exact six-phase trials with the same fictional stimulus and initial
//! state. The only difference is the synthetic gate. No clinical semantics.

use crate::{
    authored_reciprocal_program::{AuthoredReciprocalProgram, AuthoredReciprocalProgramError},
    authored_reciprocal_regulated::{RegulatedReciprocalError, run_regulated_reciprocal},
    chest_wall_closed_system::ChestWallClosedError,
    chest_wall_mechanics::{ChestWallError, ChestWallMechanics},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    reciprocal_volume_gate::{GateState, ReciprocalVolumeGate, ReciprocalVolumeGateError},
};
use core::fmt::Write as _;

const PROGRAM: &[u8] = concat!(
    "p01-reciprocal-program-v1\n",
    "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
    "1000\t1\t0\t0\t0\n",
    "1000\t1\t0\t0\t0\n",
    "1000\t1\t0\t0\t0\n",
    "1000\t1\t0\t0\t0\n",
    "1000\t1\t0\t0\t0\n",
    "1000\t1\t0\t0\t0\n",
)
.as_bytes();

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegulatedFixtureError {
    Air(ChestWallError),
    Liquid(ClosedCompliantPairError),
    Pair(ChestWallClosedError),
    Program(AuthoredReciprocalProgramError),
    Gate(ReciprocalVolumeGateError),
    Run(RegulatedReciprocalError),
}

fn gate_name(state: GateState) -> &'static str {
    match state {
        GateState::Idle => "idle",
        GateState::Engaged => "engaged",
    }
}

pub fn run_regulated_reciprocal_fixture() -> Result<String, RegulatedFixtureError> {
    use RegulatedFixtureError as Error;
    let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).map_err(Error::Air)?;
    let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, core::f64::consts::LN_2 / 2.0)
        .map_err(Error::Liquid)?;
    let model = ChestWallReciprocalPair::new(air, liquid, 100.0).map_err(Error::Pair)?;
    let program = AuthoredReciprocalProgram::parse(PROGRAM).map_err(Error::Program)?;
    let mut trace = String::from(concat!(
        "schema=1\nmodel=reciprocal-volume-gate-fixture\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "observation=committed-two-region-excursion-at-phase-start\n",
        "branch\tstart_ms\tend_ms\tobserved_air_l\tgate_before\tgate_after\t",
        "authored_airway_cmh2o\tapplied_airway_cmh2o\tend_air_l\tend_a_ml\tend_b_ml\n"
    ));
    for (name, lower, upper, correction) in
        [("open", 100.0, 101.0, 0.0), ("regulated", 0.24, 0.55, 0.9)]
    {
        let gate = ReciprocalVolumeGate::new(lower, upper, correction).map_err(Error::Gate)?;
        let (mut pair, mut state) = (model, GateState::Idle);
        let rows =
            run_regulated_reciprocal(&mut pair, &mut state, gate, &program).map_err(Error::Run)?;
        for row in rows {
            let liquid = row.observation.liquid.state;
            let [a, b] = row.observation.air.volumes_l;
            writeln!(
                trace,
                "{name}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                row.start_ms,
                row.end_ms,
                row.observed_total_air_l,
                gate_name(row.gate_before),
                gate_name(row.gate_after),
                row.authored.held.airway.get(),
                row.applied_airway.get(),
                a + b,
                liquid.a_ml,
                liquid.b_ml,
            )
            .expect("writing to a String is infallible");
        }
    }
    Ok(trace)
}
