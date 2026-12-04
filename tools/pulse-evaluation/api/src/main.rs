use simumonde_pulse_api_probe::{
    Action, Pulse440, SexModel, SimulationProvider, SimulationRequest, SyntheticProfile, Trace,
    compare,
};
use std::path::Path;

fn value(raw: &str) -> Result<f64, String> {
    raw.parse().map_err(|_| "invalid numeric input".into())
}

fn row(actual: Trace) -> String {
    let p = actual.before;
    let q = actual.after;
    let resume = actual.restart_check;
    let verdict = if resume.within_probe_tolerance {
        "replay-within-probe-tolerance"
    } else {
        "replay-drift-observed"
    };
    format!(
        "pulse-4.4.0\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{}\t{:.17e}\t{:.17e}\t{:.17e}",
        p.simulation_seconds,
        p.heart_rate_per_min,
        p.breaths_per_min,
        q.simulation_seconds,
        q.heart_rate_per_min,
        q.breaths_per_min,
        verdict,
        resume.absolute_clock_delta_seconds,
        resume.absolute_heart_rate_delta_per_min,
        resume.absolute_breath_rate_delta_per_min,
    )
}

fn profile(sex: &str, age: &str, height: &str, weight: &str) -> Result<SyntheticProfile, String> {
    let sex_model = match sex {
        "male" => SexModel::Male,
        "female" => SexModel::Female,
        _ => return Err("sex model unsupported by this candidate".into()),
    };
    Ok(SyntheticProfile {
        sex_model,
        age_years: value(age)?,
        height_m: value(height)?,
        weight_kg: value(weight)?,
    })
}

fn main() -> Result<(), String> {
    let a: Vec<_> = std::env::args().skip(1).take(25).collect();
    if let [
        mode,
        binary,
        data,
        sex,
        age,
        height,
        weight,
        duration,
        events @ ..,
    ] = a.as_slice()
        && mode == "compare"
    {
        if !(4..=16).contains(&events.len()) || events.len() % 2 != 0 {
            return Err("expected two to eight ACTION LEVEL alternatives".into());
        }
        let profile = profile(sex, age, height, weight)?;
        let duration_ms = duration
            .parse()
            .map_err(|_| "invalid duration".to_string())?;
        let alternatives = events
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                Ok(Action {
                    id: &p[0],
                    normalized_level: value(&p[1])?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let provider = Pulse440::from_local_install(Path::new(binary), Path::new(data))
            .map_err(|e| format!("{e:?}"))?;
        let results = compare(&provider, profile, &alternatives, duration_ms)
            .map_err(|e| format!("{e:?}"))?;
        for alt in results {
            println!(
                "{}\t{}\t{}",
                alt.action.id,
                alt.action.normalized_level,
                row(alt.trace)
            );
        }
        return Ok(());
    }

    let [
        binary,
        data,
        sex,
        age,
        height,
        weight,
        event,
        level,
        duration,
    ] = a.as_slice()
    else {
        return Err("expected BINARY DATA_ROOT male|female AGE HEIGHT_M WEIGHT_KG ACTION LEVEL DURATION_MS, or compare mode".into());
    };
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(data))
        .map_err(|e| format!("{e:?}"))?;
    let request = SimulationRequest {
        profile: profile(sex, age, height, weight)?,
        action: Action {
            id: event,
            normalized_level: value(level)?,
        },
        duration_ms: duration
            .parse()
            .map_err(|_| "invalid duration".to_string())?,
    };
    let actual = provider.simulate(request).map_err(|e| format!("{e:?}"))?;
    println!("{}", row(actual));
    Ok(())
}
