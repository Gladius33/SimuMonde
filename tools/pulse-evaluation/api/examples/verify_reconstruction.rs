//! Native acceptance of the in-memory acknowledged replay prefix. Fictional only.
use std::path::PathBuf;

use simumonde_pulse_api_probe::{
    Pulse440, SexModel, SimulationError, SyntheticProfile,
    conditions::{ConditionKind, InitialCondition},
    reconstruction::{RecordedWarmSession, same_observed_warm_step},
    warm::WarmStep,
};

fn main() -> Result<(), String> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [probe, data] = args.as_slice() else {
        return Err("Usage: verify_reconstruction PULSE_PROBE PULSE_DATA".into());
    };
    let provider = Pulse440::from_local_install(probe, data).map_err(|e| format!("{e:?}"))?;
    let profile = SyntheticProfile {
        sex_model: SexModel::Male,
        age_years: 35.0,
        height_m: 1.78,
        weight_kg: 75.0,
    };
    let condition = Some(InitialCondition {
        kind: ConditionKind::ChronicAnemia,
        model_parameter: 0.15,
    });
    let plan = [
        WarmStep {
            end_ms: 1000,
            normalized_level: 0.0,
        },
        WarmStep {
            end_ms: 2000,
            normalized_level: 0.15,
        },
        WarmStep {
            end_ms: 10000,
            normalized_level: 0.0,
        },
    ];
    let mut origin =
        RecordedWarmSession::open(&provider, profile, condition).map_err(|e| format!("{e:?}"))?;
    let complete = [
        origin.advance(plan[0]).map_err(|e| format!("{e:?}"))?,
        origin.advance(plan[1]).map_err(|e| format!("{e:?}"))?,
        origin.advance(plan[2]).map_err(|e| format!("{e:?}"))?,
    ];
    origin.finish().map_err(|e| format!("{e:?}"))?;

    let mut interrupted =
        RecordedWarmSession::open(&provider, profile, condition).map_err(|e| format!("{e:?}"))?;
    interrupted.advance(plan[0]).map_err(|e| format!("{e:?}"))?;
    interrupted.advance(plan[1]).map_err(|e| format!("{e:?}"))?;
    let prefix = interrupted.prefix();
    interrupted.abort();
    let mut rebuilt =
        RecordedWarmSession::reconstruct(&provider, &prefix).map_err(|e| format!("{e:?}"))?;
    if rebuilt.prefix().observed_steps().len() != 2
        || !matches!(
            rebuilt.advance(plan[1]),
            Err(SimulationError::InvalidWarmPlan)
        )
        || rebuilt.prefix().observed_steps().len() != 2
    {
        return Err("unexpected reconstructed frontier or stale step acceptance".into());
    }
    let final_row = rebuilt.advance(plan[2]).map_err(|e| format!("{e:?}"))?;
    let from_rebuild = rebuilt.prefix();
    rebuilt.finish().map_err(|e| format!("{e:?}"))?;
    if !from_rebuild
        .observed_steps()
        .iter()
        .zip(complete)
        .all(|(&actual, reference)| same_observed_warm_step(actual, reference))
        || !same_observed_warm_step(final_row, complete[2])
        || from_rebuild.observed_steps().len() != 3
    {
        return Err("reconstruction diverged from independent uninterrupted execution".into());
    }
    println!(
        "simumonde-warm-reconstruction-proof-v1\texact-prefix=2\texact-suffix=1\tstale-refused\tclinical-use-unsupported"
    );
    Ok(())
}
