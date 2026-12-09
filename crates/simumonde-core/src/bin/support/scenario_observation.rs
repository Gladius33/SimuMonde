//! Read-only projection of an exact neutral scenario publication.
use super::{Scenario, command_checkpoint, fail, unsigned, validate_fork_source};
use simumonde_core::render_frame::{ClockedObservation, ObservationFrame, ObservedAgent};
use std::ffi::OsStr;
use std::fs::File;
use std::path::Path;

pub(super) fn parse_phase(arg: &OsStr) -> Result<u32, String> {
    unsigned::<u32>(arg)
        .filter(|value| *value != 0)
        .ok_or_else(|| "observation phase must be a nonzero u32".into())
}

fn project(scenario: &Scenario, phase: u32) -> Result<ClockedObservation, String> {
    let ticks = scenario.counters.ticks;
    let milliseconds = ticks
        .checked_mul(u64::from(scenario.tick_ms))
        .filter(|value| *value <= 1 << 52)
        .ok_or("simulation time exceeds the exact observation clock envelope")?;
    let time_seconds = (milliseconds as f64) / 1000.0;
    let mut agents = Vec::with_capacity(scenario.registers.values.len());
    for (index, value) in scenario.registers.values.into_iter().enumerate() {
        // There is no physical geometry here. Restrict integers to the
        // contiguous exact f32 range, so no change is hidden by rounding.
        if !(-(1 << 24)..=(1 << 24)).contains(&value) {
            return Err("register is outside the exact observation coordinate range".into());
        }
        agents.push(ObservedAgent {
            id: index as u32 + 1,
            x: value as f32,
            y: 0.0,
            moving: false,
            at_goal: false,
        });
    }
    Ok(ClockedObservation {
        phase_id: phase,
        revision: ticks,
        frame: ObservationFrame {
            tick: ticks,
            time_seconds,
            agents,
        },
    })
}

fn current(path: &Path, phase: u32) -> Result<ClockedObservation, String> {
    let (_, checkpoint) = command_checkpoint::read_published_v2(path).map_err(fail)?;
    validate_fork_source(&checkpoint)?;
    project(&Scenario::decode(&checkpoint.state)?, phase)
}

fn report(observation: &ClockedObservation) -> String {
    format!(
        r#"{{"scope":"neutral-scenario-observation-v1","phase":{},"revision":{},"tick":{},"rows":{}}}"#,
        observation.phase_id,
        observation.revision,
        observation.frame.tick,
        observation.frame.agents.len(),
    )
}

pub(super) fn check(path: &Path, phase: u32) -> Result<String, String> {
    current(path, phase).map(|observation| report(&observation))
}

pub(super) fn export(path: &Path, phase: u32, destination: &Path) -> Result<String, String> {
    let candidate = current(path, phase)?;
    candidate.publish_new(destination).map_err(fail)?;
    Ok(report(&candidate))
}

pub(super) fn verify(path: &Path, phase: u32, record: &Path) -> Result<String, String> {
    let candidate = current(path, phase)?;
    let observed = ClockedObservation::read_exact_from(File::open(record).map_err(fail)?, phase)
        .map_err(fail)?;
    let mut expected = Vec::new();
    candidate.write_to(&mut expected).map_err(fail)?;
    let mut decoded = Vec::new();
    observed.write_to(&mut decoded).map_err(fail)?;
    if expected != decoded {
        return Err("record differs from the current verified scenario observation".into());
    }
    Ok(report(&candidate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Instruction, Operation};

    #[test]
    fn scenario_projection_preserves_exact_registers_and_refuses_unrepresentable_coordinates() {
        let plan = vec![Instruction::new(Operation::Set, 0, 0).unwrap()];
        let mut scenario = Scenario::new(125, 1, plan);
        scenario.counters.ticks = 3;
        scenario.registers.values = [1 << 24, -(1 << 24), 13, -17];
        let obs = project(&scenario, 9).unwrap();
        assert_eq!((obs.phase_id, obs.revision, obs.frame.tick), (9, 3, 3));
        assert_eq!(obs.frame.time_seconds.to_bits(), 0.375_f64.to_bits());
        assert_eq!(obs.frame.agents[2].id, 3);
        assert_eq!(obs.frame.agents[2].x, 13.0);
        assert_eq!(obs.frame.agents[3].x, -17.0);
        scenario.registers.values[3] = (1 << 24) + 1;
        assert!(project(&scenario, 9).is_err());
        scenario.registers.values[3] = 0;
        scenario.counters.ticks = u64::MAX;
        assert!(project(&scenario, 9).is_err());
        assert!(parse_phase(OsStr::new("0")).is_err());
    }
}
