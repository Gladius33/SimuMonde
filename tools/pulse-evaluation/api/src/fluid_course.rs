//! Native Pulse training observations beginning from a fixed initialized state.
use std::process::{Command, Stdio};

use crate::{
    Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationProvider, SyntheticProfile,
    airway_transition::offset,
    run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

pub const SCHEMA: &str = "simumonde-synthetic-fluid-course-v1";
pub const RENAL_SCHEMA: &str = "simumonde-synthetic-renal-course-v1";
pub(crate) const CONDITION: &str = "pulse-hydration-initial-state-v1";
pub(crate) const CONTROL: &str = "none";

pub struct Course {
    profile: SyntheticProfile,
    model: &'static str,
    shape: f64,
    grid: Vec<u32>,
    renal: bool,
}

impl Course {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(bytes)
            .ok()
            .filter(|text| text.is_ascii())
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?;
        let mut lines = text.split('\n');
        let renal = match lines.next() {
            Some(SCHEMA) => false,
            Some(RENAL_SCHEMA) => true,
            _ => return Err(BadSchema),
        };
        let profile = profile(lines.next().ok_or(BadSchema)?)?;
        if !(18.0..=65.0).contains(&profile.age_years)
            || !(1.0..=2.5).contains(&profile.height_m)
            || !(30.0..=200.0).contains(&profile.weight_kg)
        {
            return Err(BadValue);
        }
        let mut line = lines.next().ok_or(BadSchema)?.split('\t');
        let (Some("initial-state"), Some(model), Some(shape), None) =
            (line.next(), line.next(), line.next(), line.next())
        else {
            return Err(BadSchema);
        };
        let model = match model {
            CONDITION => CONDITION,
            CONTROL => CONTROL,
            _ => return Err(BadValue),
        };
        let shape: f64 = shape.parse().map_err(|_| BadValue)?;
        if !(0.0..=0.25).contains(&shape)
            || shape.is_sign_negative()
            || (model == CONTROL) != (shape == 0.0)
        {
            return Err(BadValue);
        }
        let mut grid = Vec::new();
        for row in lines {
            let time = offset(row.strip_prefix("sample\t").ok_or(BadSchema)?)?;
            if grid.len() == 16 || grid.last().is_some_and(|last| time <= *last) {
                return Err(BadValue);
            }
            grid.push(time);
        }
        if grid.len() < 3 || grid.first() != Some(&0) {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            model,
            shape,
            grid,
            renal,
        })
    }

    pub fn includes_renal_rates(&self) -> bool {
        self.renal
    }

    pub fn model_id(&self) -> &'static str {
        self.model
    }
}

#[derive(Debug)]
pub struct RenalRates {
    pub glomerular_filtration_ml_per_min: f64,
    pub urine_production_ml_per_min: f64,
}

#[derive(Debug)]
pub struct CourseRow {
    pub offset_ms: u32,
    pub native_clock_s: f64,
    pub core_temperature_c: f64,
    pub total_fluid_l: f64,
    pub heart_rate_per_min: f64,
    pub renal: Option<RenalRates>,
}

#[derive(Debug)]
pub struct CourseTrace {
    pub revision: String,
    pub rows: Vec<CourseRow>,
}

fn finite(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn decode(bytes: &[u8], request: &Course, revision: &str) -> Result<CourseTrace, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let mut lines = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?
        .split('\n');
    let header: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let [
        schema,
        "pulse-4.4.0",
        "4.4.0",
        got,
        model,
        shape,
        n,
        "no-runtime-actions",
    ] = header.as_slice()
    else {
        return Err(Invalid);
    };
    let expected_schema = if request.renal {
        "simumonde-native-renal-course-v1"
    } else {
        "simumonde-native-fluid-course-v1"
    };
    if *schema != expected_schema
        || *got != revision
        || *model != request.model
        || finite(shape).map(f64::to_bits) != Some(request.shape.to_bits())
        || n.parse::<usize>() != Ok(request.grid.len())
    {
        return Err(Invalid);
    }
    let mut origin = None;
    let mut rows = Vec::with_capacity(request.grid.len());
    for &offset_ms in &request.grid {
        let fields: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
        let [
            "observation",
            stamp,
            clock,
            temperature,
            fluid,
            heart_rate,
            tail @ ..,
        ] = fields.as_slice()
        else {
            return Err(Invalid);
        };
        let native_clock_s = finite(clock).filter(|x| *x >= 0.0).ok_or(Invalid)?;
        let start = *origin.get_or_insert(native_clock_s);
        if stamp.parse::<u32>() != Ok(offset_ms)
            || ((native_clock_s - start) - f64::from(offset_ms) / 1000.0).abs() > 1e-8
        {
            return Err(Invalid);
        }
        let renal = match (request.renal, tail) {
            (false, []) => None,
            (true, [filtration, urine]) => Some(RenalRates {
                glomerular_filtration_ml_per_min: finite(filtration)
                    .filter(|x| *x >= 0.0)
                    .ok_or(Invalid)?,
                urine_production_ml_per_min: finite(urine).filter(|x| *x >= 0.0).ok_or(Invalid)?,
            }),
            _ => return Err(Invalid),
        };
        rows.push(CourseRow {
            offset_ms,
            native_clock_s,
            renal,
            core_temperature_c: finite(temperature).ok_or(Invalid)?,
            total_fluid_l: finite(fluid).filter(|x| *x > 0.0).ok_or(Invalid)?,
            heart_rate_per_min: finite(heart_rate).filter(|x| *x > 0.0).ok_or(Invalid)?,
        });
    }
    let footer: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let ["complete", limit, "no-runtime-actions"] = footer.as_slice() else {
        return Err(Invalid);
    };
    if limit.parse::<u32>().ok() != request.grid.last().copied() || lines.next().is_some() {
        return Err(Invalid);
    }
    Ok(CourseTrace {
        revision: revision.to_owned(),
        rows,
    })
}

impl Pulse440 {
    pub fn run_fluid_course(&self, request: &Course) -> Result<CourseTrace, SimulationError> {
        let info = self.inspect_native()?;
        let p = request.profile;
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg(if request.renal {
                "--renal-course"
            } else {
                "--fluid-course"
            })
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(request.model)
            .arg(request.shape.to_string())
            .args(request.grid.iter().map(u32::to_string))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(command, RUN_TIMEOUT, 4096)?;
        decode(&raw, request, &info.revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = "simumonde-synthetic-fluid-course-v1\nprofile\tmale\t39\t1.76\t72\ninitial-state\tpulse-hydration-initial-state-v1\t0.1\nsample\t0\nsample\t1000\nsample\t2000\n";
    const NATIVE: &str = "simumonde-native-fluid-course-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tpulse-hydration-initial-state-v1\t0.1\t3\tno-runtime-actions\nobservation\t0\t0\t37\t40\t72\nobservation\t1000\t1\t37\t39.9\t73\nobservation\t2000\t2\t37.01\t39.8\t73\ncomplete\t2000\tno-runtime-actions\n";

    #[test]
    fn only_a_declared_initial_state_and_sample_grid_are_admitted() {
        let plan = Course::parse(DOC.as_bytes()).unwrap();
        assert_eq!(plan.model_id(), CONDITION);
        for bad in [
            DOC.replace(CONDITION, CONTROL),
            DOC.replace("0.1", "NaN"),
            DOC.replace("1000", "1001"),
            DOC.replace("sample\t2000", "treatment\t2000"),
            DOC.replace("sample\t1000\n", ""),
        ] {
            assert!(Course::parse(bad.as_bytes()).is_err());
        }
    }

    #[test]
    fn witness_rejects_missing_or_inconsistent_clock_state_and_completion() {
        let plan = Course::parse(DOC.as_bytes()).unwrap();
        assert_eq!(
            decode(NATIVE.as_bytes(), &plan, "5e29e5b")
                .unwrap()
                .rows
                .len(),
            3
        );
        for bad in [
            NATIVE.replace("5e29e5b", "untrusted"),
            NATIVE.replace("\t0.1\t3", "\t0.2\t3"),
            NATIVE.replace("\t1\t37", "\t1.1\t37"),
            NATIVE.replace("39.9", "NaN"),
            NATIVE.replace("complete\t2000", "complete\t1000"),
            format!("{NATIVE}unexpected\n"),
        ] {
            assert!(decode(bad.as_bytes(), &plan, "5e29e5b").is_err());
        }
    }
    #[test]
    fn renal_trace_requires_both_native_rates_and_accepts_observed_zero() {
        let doc = DOC.replace(SCHEMA, RENAL_SCHEMA);
        let plan = Course::parse(doc.as_bytes()).unwrap();
        let native = NATIVE
            .replace("native-fluid-course", "native-renal-course")
            .replace("\t72\n", "\t72\t117.5\t0\n")
            .replace("\t73\n", "\t73\t118\t1.4\n");
        let trace = decode(native.as_bytes(), &plan, "5e29e5b").unwrap();
        let rates = trace.rows[0].renal.as_ref().unwrap();
        assert_eq!(rates.glomerular_filtration_ml_per_min, 117.5);
        assert_eq!(rates.urine_production_ml_per_min, 0.0);
        for bad in [
            native.replace("\t117.5\t0", "\t117.5"),
            native.replace("\t117.5\t0", "\t117.5\t-1"),
            native.replace("\t117.5\t0", "\tNaN\t0"),
            NATIVE.to_owned(),
        ] {
            assert!(decode(bad.as_bytes(), &plan, "5e29e5b").is_err());
        }
    }
}
