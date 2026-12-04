use simumonde_pulse_api_probe::{
    Action, Pulse440, SexModel, SimulationProvider, SimulationRequest, SyntheticProfile,
};
use std::path::Path;
fn main() -> Result<(), String> {
    let a: Vec<_> = std::env::args().skip(1).take(10).collect();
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
        return Err(
            "expected BINARY DATA_ROOT male|female AGE HEIGHT_M WEIGHT_KG ACTION LEVEL DURATION_MS"
                .into(),
        );
    };
    let value = |x: &str| x.parse().map_err(|_| "invalid numeric input".to_string());
    let sex_model = match sex.as_str() {
        "male" => SexModel::Male,
        "female" => SexModel::Female,
        _ => return Err("sex model unsupported by this candidate".into()),
    };
    let provider = Pulse440::from_local_install(Path::new(binary), Path::new(data))
        .map_err(|e| format!("{e:?}"))?;
    let request = SimulationRequest {
        profile: SyntheticProfile {
            sex_model,
            age_years: value(age)?,
            height_m: value(height)?,
            weight_kg: value(weight)?,
        },
        action: Action {
            id: event,
            normalized_level: value(level)?,
        },
        duration_ms: duration
            .parse()
            .map_err(|_| "invalid duration".to_string())?,
    };
    let actual = provider.simulate(request).map_err(|e| format!("{e:?}"))?;
    let p = actual.before;
    let q = actual.after;
    println!(
        "pulse-4.4.0\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{:.9}\t{:.9}",
        p.simulation_seconds,
        p.heart_rate_per_min,
        p.breaths_per_min,
        q.simulation_seconds,
        q.heart_rate_per_min,
        q.breaths_per_min
    );
    Ok(())
}
