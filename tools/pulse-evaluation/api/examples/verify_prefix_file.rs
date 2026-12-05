//! Native acceptance tool: one fictional case only, never a clinical CLI.
use simumonde_pulse_api_probe::{
    Pulse440, SexModel, SyntheticProfile,
    conditions::{ConditionKind, InitialCondition},
    reconstruction::{RecordedWarmSession, WarmPrefix},
    warm::{WarmObservation, WarmStep},
};
use std::path::PathBuf;

fn print_rows(rows: &[WarmObservation]) {
    println!("simumonde-prefix-file-proof-v1\tclinical-use-unsupported");
    for r in rows {
        println!(
            "{}\t{:016x}\t{:016x}\t{:016x}\t{:016x}",
            r.end_ms,
            r.normalized_level.to_bits(),
            r.observation.simulation_seconds.to_bits(),
            r.observation.heart_rate_per_min.to_bits(),
            r.observation.breaths_per_min.to_bits()
        );
    }
}

fn main() -> Result<(), String> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [mode, probe, data, file] = args.as_slice() else {
        return Err(
            "Usage: verify_prefix_file full|record|rebuild PULSE_PROBE PULSE_DATA RECORD".into(),
        );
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
    let run_plan = |session: &mut RecordedWarmSession, plan: &[WarmStep]| -> Result<(), String> {
        for &step in plan {
            session.advance(step).map_err(|e| format!("{e:?}"))?;
        }
        Ok(())
    };
    match mode.to_str() {
        Some("full") => {
            let mut session = RecordedWarmSession::open(&provider, profile, condition)
                .map_err(|e| format!("{e:?}"))?;
            run_plan(&mut session, &plan)?;
            let record = session.prefix();
            session.finish().map_err(|e| format!("{e:?}"))?;
            print_rows(record.observed_steps());
        }
        Some("record") => {
            let mut session = RecordedWarmSession::open(&provider, profile, condition)
                .map_err(|e| format!("{e:?}"))?;
            run_plan(&mut session, &plan[..2])?;
            let record = session.prefix();
            session.finish().map_err(|e| format!("{e:?}"))?;
            record.save_new_record(file).map_err(|e| format!("{e:?}"))?;
        }
        Some("rebuild") => {
            let record = WarmPrefix::load_record_file(file).map_err(|e| format!("{e:?}"))?;
            if record.observed_steps().len() != 2 {
                return Err("example expects exactly two acknowledged steps".into());
            }
            let mut rebuilt = RecordedWarmSession::reconstruct(&provider, &record)
                .map_err(|e| format!("{e:?}"))?;
            run_plan(&mut rebuilt, &plan[2..])?;
            let complete = rebuilt.prefix();
            rebuilt.finish().map_err(|e| format!("{e:?}"))?;
            print_rows(complete.observed_steps());
        }
        _ => return Err("unknown fixed-fixture proof mode".into()),
    }
    Ok(())
}
