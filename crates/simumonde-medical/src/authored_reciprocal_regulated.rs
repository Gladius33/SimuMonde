//! A causal, transactional command gate for a fictional experiment.

use crate::{
    authored_reciprocal_program::{AuthoredReciprocalPhase, AuthoredReciprocalProgram},
    chest_wall_closed_system::ChestWallClosedError,
    chest_wall_reciprocal_pair::{ChestWallReciprocalPair, ChestWallReciprocalStep},
    reciprocal_volume_gate::{GateState, ReciprocalVolumeGate, ReciprocalVolumeGateError},
    respiratory_mechanics::HeldAirwayPressure,
};
use core::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub struct RegulatedReciprocalFrame {
    pub start_ms: u64,
    pub end_ms: u64,
    pub observed_total_air_l: f64,
    pub gate_before: GateState,
    pub gate_after: GateState,
    pub authored: AuthoredReciprocalPhase,
    pub applied_airway: HeldAirwayPressure,
    pub observation: ChestWallReciprocalStep,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegulatedReciprocalError {
    Range,
    Frontier {
        index: usize,
    },
    Gate {
        index: usize,
        source: ReciprocalVolumeGateError,
    },
    Phase {
        index: usize,
        source: ChestWallClosedError,
    },
}

pub fn run_regulated_reciprocal(
    model: &mut ChestWallReciprocalPair,
    state: &mut GateState,
    gate: ReciprocalVolumeGate,
    program: &AuthoredReciprocalProgram,
) -> Result<Vec<RegulatedReciprocalFrame>, RegulatedReciprocalError> {
    run_regulated_reciprocal_chunk(model, state, gate, program, 0..program.steps().len())
}

/// Start at the supplied model/gate frontier; the range indexes the program,
/// not absolute time. Publish both states only after the whole range succeeds.
/// A continuation caller must preserve both its model frontier and gate state.
pub fn run_regulated_reciprocal_chunk(
    model: &mut ChestWallReciprocalPair,
    state: &mut GateState,
    gate: ReciprocalVolumeGate,
    program: &AuthoredReciprocalProgram,
    range: Range<usize>,
) -> Result<Vec<RegulatedReciprocalFrame>, RegulatedReciprocalError> {
    use RegulatedReciprocalError as Error;
    let phases = program.steps().get(range.clone()).ok_or(Error::Range)?;
    let mut staged = *model;
    let mut gate_state = *state;
    let mut frames = Vec::with_capacity(phases.len());
    for (offset, &authored) in phases.iter().enumerate() {
        let index = range.start + offset;
        let start_ms = staged.elapsed_ms();
        let end_ms = start_ms
            .checked_add(authored.duration.as_millis())
            .ok_or(Error::Frontier { index })?;
        let [a, b] = staged.checkpoint_parts().0.volume_excursions_l();
        let observed_total_air_l = a + b;
        let gate_before = gate_state;
        let (gate_after, applied_airway) = gate
            .command(gate_before, observed_total_air_l, authored.held.airway)
            .map_err(|source| Error::Gate { index, source })?;
        let mut held = authored.held;
        held.airway = applied_airway;
        let observation = staged
            .advance(authored.duration, held, authored.return_ml_per_s)
            .map_err(|source| Error::Phase { index, source })?;
        if [
            staged.elapsed_ms(),
            observation.air.elapsed_ms,
            observation.liquid.state.elapsed_ms,
        ] != [end_ms; 3]
        {
            return Err(Error::Frontier { index });
        }
        frames.push(RegulatedReciprocalFrame {
            start_ms,
            end_ms,
            observed_total_air_l,
            gate_before,
            gate_after,
            authored,
            applied_airway,
            observation,
        });
        gate_state = gate_after;
    }
    *model = staged;
    *state = gate_state;
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chest_wall_mechanics::ChestWallMechanics, closed_compliant_pair::ClosedCompliantPair,
    };

    fn model() -> ChestWallReciprocalPair {
        ChestWallReciprocalPair::new(
            ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap(),
            ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, core::f64::consts::LN_2 / 2.0)
                .unwrap(),
            100.0,
        )
        .unwrap()
    }

    fn program(inputs: &str) -> AuthoredReciprocalProgram {
        AuthoredReciprocalProgram::parse(
            format!(
                "p01-reciprocal-program-v1\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n{inputs}"
            ).as_bytes()
        ).unwrap()
    }

    #[test]
    fn causal_transition_and_chunk_agree_at_an_engaged_frontier() {
        let gate = ReciprocalVolumeGate::new(0.24, 0.55, 0.9).unwrap();
        let p = program("1000\t1\t0\t0\t0\n1000\t1\t0\t0\t0\n1000\t1\t0\t0\t0\n1000\t1\t0\t0\t0\n");
        let (mut whole, mut whole_state) = (model(), GateState::Idle);
        let all = run_regulated_reciprocal(&mut whole, &mut whole_state, gate, &p).unwrap();
        let (mut part, mut part_state) = (model(), GateState::Idle);
        let mut out =
            run_regulated_reciprocal_chunk(&mut part, &mut part_state, gate, &p, 0..2).unwrap();
        assert_eq!(part_state, GateState::Engaged);
        out.extend(
            run_regulated_reciprocal_chunk(&mut part, &mut part_state, gate, &p, 2..4).unwrap(),
        );
        assert_eq!(out, all);
        assert_eq!(whole.encode_checkpoint(), part.encode_checkpoint());
        assert_eq!(whole_state, part_state);
        assert_eq!(all[0].gate_after, GateState::Idle);
        assert_eq!(all[1].gate_after, GateState::Engaged);
        assert_eq!(all[2].gate_after, GateState::Engaged);
        assert_eq!(all[3].gate_after, GateState::Idle);
        assert_eq!(
            all[1].observed_total_air_l,
            all[0].observation.air.volumes_l.iter().sum()
        );
        assert_eq!(
            all[2].observed_total_air_l,
            all[1].observation.air.volumes_l.iter().sum()
        );
        assert!((all[1].applied_airway.get() - 0.1).abs() < 1e-14);
        assert_eq!(all[3].applied_airway.get(), 1.0);
    }

    #[test]
    fn late_rejected_mechanics_publish_neither_gate_nor_model() {
        let gate = ReciprocalVolumeGate::new(0.24, 0.55, 0.9).unwrap();
        let p = program("1000\t1\t0\t0\t0\n1000\t1\t0\t-1000\t0\n");
        let (mut m, mut state) = (model(), GateState::Idle);
        let before = m.encode_checkpoint();
        assert!(matches!(
            run_regulated_reciprocal(&mut m, &mut state, gate, &p),
            Err(RegulatedReciprocalError::Phase { index: 1, .. })
        ));
        assert_eq!(state, GateState::Idle);
        assert_eq!(before, m.encode_checkpoint());
        assert_eq!(
            run_regulated_reciprocal_chunk(&mut m, &mut state, gate, &p, 0..3),
            Err(RegulatedReciprocalError::Range)
        );
    }
}
