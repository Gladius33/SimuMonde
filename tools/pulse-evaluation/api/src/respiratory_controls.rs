//! Bounded synthetic control plans on one explicitly declared native model.
use std::process::{Command, Stdio};

use crate::{
    NativeAdapter, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SyntheticProfile,
    respiratory_condition::{
        RESPIRATORY_MODEL, RespiratoryBaselineRequest, RespiratorySample, RespiratoryShape,
    },
    run_bounded_with_cap,
};

pub const MAX_RESPIRATORY_STEPS: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct RespiratoryStep {
    pub end_ms: u32,
    pub normalized_exercise: f64,
}

pub struct RespiratoryControlPlan {
    profile: SyntheticProfile,
    shape: RespiratoryShape,
    steps: Vec<RespiratoryStep>,
}

impl RespiratoryControlPlan {
    pub fn new(
        profile: SyntheticProfile,
        shape: RespiratoryShape,
        steps: Vec<RespiratoryStep>,
    ) -> Result<Self, SimulationError> {
        if steps.is_empty() || steps.len() > MAX_RESPIRATORY_STEPS {
            return Err(SimulationError::BadDuration);
        }
        let mut previous = 0;
        for step in &steps {
            if step.end_ms > 10000
                || !step.end_ms.is_multiple_of(20)
                || !matches!(step.end_ms.checked_sub(previous), Some(100..))
            {
                return Err(SimulationError::BadDuration);
            }
            if !(0.0..=0.3).contains(&step.normalized_exercise) {
                return Err(SimulationError::BadActionLevel);
            }
            previous = step.end_ms;
        }
        RespiratoryBaselineRequest {
            profile,
            condition: Some(shape),
            duration_ms: previous,
        }
        .validate()?;
        Ok(Self {
            profile,
            shape,
            steps,
        })
    }
}

/// Parse an explicit condition, then an ordered sequence of end boundaries
/// and normalized synthetic exercise levels. No step is inferred.
pub fn parse_respiratory_controls(
    bytes: &[u8],
) -> Result<RespiratoryControlPlan, crate::scenario::ScenarioError> {
    use crate::scenario::ScenarioError::{BadSchema, BadValue, TooLarge};
    if bytes.len() > 2048 {
        return Err(TooLarge);
    }
    let text = std::str::from_utf8(bytes)
        .ok()
        .filter(|s| s.is_ascii())
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(BadSchema)?;
    let mut lines = text.split('\n');
    if lines.next() != Some("simumonde-synthetic-respiratory-controls-v1") {
        return Err(BadSchema);
    }
    let profile = lines.next().ok_or(BadSchema)?;
    let mut condition = String::new();
    let mut steps = Vec::new();
    for line in lines {
        if line.starts_with("step\t") {
            if steps.len() >= MAX_RESPIRATORY_STEPS {
                return Err(BadValue);
            }
            let step = line.split('\t').collect::<Vec<_>>();
            let ["step", end, level] = step.as_slice() else {
                return Err(BadSchema);
            };
            if end.is_empty() || !end.bytes().all(|n| n.is_ascii_digit()) {
                return Err(BadValue);
            }
            steps.push(RespiratoryStep {
                end_ms: end.parse().map_err(|_| BadValue)?,
                normalized_exercise: level.parse().map_err(|_| BadValue)?,
            });
        } else {
            if !steps.is_empty()
                || !(line.starts_with("condition\t") || line.starts_with("parameter\t"))
            {
                return Err(BadSchema);
            }
            condition.push_str(line);
            condition.push('\n');
        }
    }
    let duration = steps.last().ok_or(BadSchema)?.end_ms;
    let baseline = format!(
        "simumonde-synthetic-respiratory-baseline-v1\n{profile}\nduration-ms\t{duration}\n{condition}"
    );
    let baseline = crate::respiratory_condition::parse_respiratory_document(baseline.as_bytes())
        .map_err(|_| BadValue)?;
    let shape = baseline.condition.ok_or(BadSchema)?;
    RespiratoryControlPlan::new(baseline.profile, shape, steps).map_err(|_| BadValue)
}

#[derive(Debug)]
pub struct RespiratoryControlTrace {
    pub native_revision: String,
    pub baseline: RespiratorySample,
    pub observations: Vec<(RespiratoryStep, RespiratorySample)>,
}

fn finite(s: &str) -> Result<f64, SimulationError> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .ok_or(SimulationError::InvalidProviderOutput)
}

fn sample(fields: &[&str]) -> Result<RespiratorySample, SimulationError> {
    let [t, rr, vt, ve] = fields else {
        return Err(SimulationError::InvalidProviderOutput);
    };
    Ok(RespiratorySample {
        clock_seconds: finite(t)?,
        respiration_per_min: finite(rr)?,
        tidal_volume_ml: finite(vt)?,
        pulmonary_ventilation_l_per_min: finite(ve)?,
    })
}

fn decode(
    payload: &[u8],
    plan: &RespiratoryControlPlan,
    expected_revision: &str,
) -> Result<RespiratoryControlTrace, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let text = std::str::from_utf8(payload)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let mut lines = text.split('\n').map(|l| l.split('\t').collect::<Vec<_>>());
    let head = lines.next().ok_or(Invalid)?;
    let [
        "simumonde-native-respiratory-controls-v1",
        "pulse-4.4.0",
        "4.4.0",
        revision,
        RESPIRATORY_MODEL,
        count,
        values @ ..,
    ] = head.as_slice()
    else {
        return Err(Invalid);
    };
    if *revision != expected_revision || !NativeAdapter::Pulse.accepts_revision(revision) {
        return Err(SimulationError::UnexpectedProvider);
    }
    if count.parse::<usize>() != Ok(plan.steps.len())
        || values.len() != 3
        || !values
            .iter()
            .zip(plan.shape.values())
            .all(|(got, expected)| finite(got).is_ok_and(|v| v.to_bits() == expected.to_bits()))
    {
        return Err(Invalid);
    }
    let base = lines.next().ok_or(Invalid)?;
    let ["baseline", fields @ ..] = base.as_slice() else {
        return Err(Invalid);
    };
    let baseline = sample(fields)?;
    let mut clock = baseline.clock_seconds;
    let mut observations = Vec::with_capacity(plan.steps.len());
    for step in &plan.steps {
        let row = lines.next().ok_or(Invalid)?;
        let ["step", end, level, fields @ ..] = row.as_slice() else {
            return Err(Invalid);
        };
        if end.parse::<u32>() != Ok(step.end_ms)
            || finite(level)?.to_bits() != step.normalized_exercise.to_bits()
        {
            return Err(Invalid);
        }
        let next = sample(fields)?;
        if next.clock_seconds <= clock
            || ((next.clock_seconds - baseline.clock_seconds) - f64::from(step.end_ms) / 1000.0)
                .abs()
                > 1e-8
        {
            return Err(Invalid);
        }
        clock = next.clock_seconds;
        observations.push((*step, next));
    }
    if lines.next().is_some() {
        return Err(Invalid);
    }
    Ok(RespiratoryControlTrace {
        native_revision: (*revision).into(),
        baseline,
        observations,
    })
}

impl Pulse440 {
    /// Run a complete explicitly authored synthetic plan. An unverified or
    /// failed control returns no observations rather than a partial trace.
    pub fn run_respiratory_controls(
        &self,
        plan: &RespiratoryControlPlan,
    ) -> Result<RespiratoryControlTrace, SimulationError> {
        let revision = self.inspect_respiratory_condition()?;
        let p = plan.profile;
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg("--respiratory-controls")
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(RESPIRATORY_MODEL)
            .args(plan.shape.values().map(|x| x.to_string()))
            .args(
                plan.steps
                    .iter()
                    .map(|step| format!("{}:{}", step.end_ms, step.normalized_exercise)),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
        decode(
            &run_bounded_with_cap(command, RUN_TIMEOUT, 4096)?,
            plan,
            &revision,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn profile() -> SyntheticProfile {
        SyntheticProfile {
            sex_model: SexModel::Female,
            age_years: 42.0,
            height_m: 1.67,
            weight_kg: 68.0,
        }
    }
    fn shape() -> RespiratoryShape {
        RespiratoryShape {
            bronchitis: 0.2,
            left_emphysema: 0.1,
            right_emphysema: 0.3,
        }
    }
    fn step(end_ms: u32, normalized_exercise: f64) -> RespiratoryStep {
        RespiratoryStep {
            end_ms,
            normalized_exercise,
        }
    }
    #[test]
    fn control_document_requires_one_declared_condition_before_ordered_steps() {
        let doc = "simumonde-synthetic-respiratory-controls-v1\nprofile\tfemale\t42\t1.67\t68\ncondition\tchronic-obstructive-pulmonary-disease\nparameter\tleft-emphysema\t0.1\nparameter\tbronchitis\t0.2\nparameter\tright-emphysema\t0.3\nstep\t1000\t0.1\nstep\t10000\t0.2\n";
        assert_eq!(
            parse_respiratory_controls(doc.as_bytes())
                .unwrap()
                .steps
                .len(),
            2
        );
        for bad in [
            doc.replace("chronic-obstructive-pulmonary-disease", "unknown-condition"),
            doc.replace("step\t10000", "step\t1000"),
            doc.replace("parameter\tleft-emphysema", "action\tleft-emphysema"),
            format!("{doc}parameter\tleft-emphysema\t0.1\n"),
        ] {
            assert!(parse_respiratory_controls(bad.as_bytes()).is_err());
        }
    }

    #[test]
    fn rejects_bad_timing_or_level_before_provider() {
        for steps in [
            vec![],
            vec![step(1001, 0.2)],
            vec![step(1000, 0.2), step(1000, 0.1)],
            vec![step(1000, f64::INFINITY)],
            vec![step(1000, 0.31)],
            vec![step(1000, 0.1); 9],
        ] {
            assert!(RespiratoryControlPlan::new(profile(), shape(), steps).is_err());
        }
    }
    #[test]
    fn all_rows_are_bound_to_actual_model_shape_and_applied_level() {
        let plan =
            RespiratoryControlPlan::new(profile(), shape(), vec![step(1000, 0.2), step(2000, 0.0)])
                .unwrap();
        let data = "simumonde-native-respiratory-controls-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tchronic-obstructive-pulmonary-disease\t2\t0.2\t0.1\t0.3\nbaseline\t1\t15\t450\t6.75\nstep\t1000\t0.2\t2\t17\t520\t8.84\nstep\t2000\t0\t3\t16\t500\t8\n";
        let trace = decode(data.as_bytes(), &plan, "5e29e5b").unwrap();
        assert_eq!(trace.observations.len(), 2);
        for bad in [
            data.replace("0.1\t0.3", "0.3\t0.1"),
            data.replace("1000\t0.2", "1000\t0.1"),
            data.replace("2000\t0\t3", "2000\t0\t2"),
            data.replace("8.84", "NaN"),
            format!("{data}extra\n"),
        ] {
            assert!(decode(bad.as_bytes(), &plan, "5e29e5b").is_err());
        }
        assert!(decode(data.as_bytes(), &plan, "5e29e5b1").is_err());
    }
}
