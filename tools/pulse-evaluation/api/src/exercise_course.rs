//! Fictional BioGears exercise on one native clock, with a matched reference.
use std::process::{Command, Stdio};

use crate::{
    BioGears820, NativeProbeInfo, ProbeWorkDir, Pulse440, RUN_TIMEOUT, SexModel, SimulationError,
    SimulationProvider, SyntheticProfile, run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

pub const SCHEMA: &str = "simumonde-synthetic-exercise-course-v1";
pub const MODEL_SCHEMA: &str = "simumonde-synthetic-exercise-model-course-v1";
const BOUNDARY: &str = "boundary-observed-before-control";

pub struct Course {
    profile: SyntheticProfile,
    start: u32,
    stop: u32,
    level: f64,
    grid: Vec<u32>,
}

fn aligned(value: &str) -> Option<u32> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|x| *x <= 60000 && x % 100 == 0)
}

impl Course {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let input = std::str::from_utf8(bytes)
            .ok()
            .filter(|s| s.is_ascii())
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?;
        let mut lines = input.split('\n');
        if !matches!(lines.next(), Some(SCHEMA | MODEL_SCHEMA)) {
            return Err(BadSchema);
        }
        let profile = profile(lines.next().ok_or(BadSchema)?)?;
        if !(18.0..=65.0).contains(&profile.age_years)
            || !(1.0..=2.5).contains(&profile.height_m)
            || !(30.0..=200.0).contains(&profile.weight_kg)
        {
            return Err(BadValue);
        }
        let command = lines
            .next()
            .ok_or(BadSchema)?
            .split('\t')
            .collect::<Vec<_>>();
        let ["exercise", start, stop, level] = command.as_slice() else {
            return Err(BadSchema);
        };
        let start = aligned(start).filter(|x| *x > 0).ok_or(BadValue)?;
        let stop = aligned(stop).filter(|x| *x > start).ok_or(BadValue)?;
        let level = finite(level)
            .filter(|x| *x > 0.0 && *x <= 0.3)
            .ok_or(BadValue)?;
        let mut grid = Vec::new();
        for row in lines {
            let time = aligned(row.strip_prefix("sample\t").ok_or(BadSchema)?).ok_or(BadValue)?;
            if grid.len() == 16 || grid.last().is_some_and(|last| time <= *last) {
                return Err(BadValue);
            }
            grid.push(time);
        }
        if grid.len() < 4
            || grid.first() != Some(&0)
            || !grid.contains(&start)
            || !grid.contains(&stop)
            || !grid.last().is_some_and(|last| *last > stop)
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            start,
            stop,
            level,
            grid,
        })
    }

    pub const fn command(&self) -> (u32, u32, f64) {
        (self.start, self.stop, self.level)
    }
}

#[derive(Debug)]
pub struct Row {
    pub offset_ms: u32,
    pub native_clock_s: f64,
    pub values: [f64; 3],
}

#[derive(Debug)]
pub struct Trace {
    pub revision: String,
    pub native_step_ms: u32,
    pub reference: Vec<Row>,
    pub exercise: Vec<Row>,
}

fn finite(value: &str) -> Option<f64> {
    value.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn decode(
    bytes: &[u8],
    plan: &Course,
    applied: bool,
    native: &NativeProbeInfo,
) -> Result<(u32, Vec<Row>), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let input = std::str::from_utf8(bytes)
        .ok()
        .and_then(|x| x.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let mut lines = input.split('\n');
    let head = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
    let [
        "simumonde-native-exercise-course-v1",
        provider,
        version,
        rev,
        start,
        stop,
        level,
        step,
        count,
        BOUNDARY,
    ] = head.as_slice()
    else {
        return Err(Invalid);
    };
    let requested = if applied { plan.level } else { 0.0 };
    let step = step
        .parse::<u32>()
        .ok()
        .filter(|x| *x > 0 && 100 % x == 0)
        .ok_or(Invalid)?;
    if *provider != native.provider
        || *version != native.version
        || *rev != native.revision
        || start.parse::<u32>() != Ok(plan.start)
        || stop.parse::<u32>() != Ok(plan.stop)
        || finite(level).map(f64::to_bits) != Some(requested.to_bits())
        || count.parse::<usize>() != Ok(plan.grid.len())
    {
        return Err(Invalid);
    }
    let mut origin = None;
    let mut out = Vec::with_capacity(plan.grid.len());
    for &offset_ms in &plan.grid {
        let row = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
        let ["observation", actual, clock, heart, breath, pressure] = row.as_slice() else {
            return Err(Invalid);
        };
        let native_clock_s = finite(clock).filter(|x| *x >= 0.0).ok_or(Invalid)?;
        let origin = *origin.get_or_insert(native_clock_s);
        if actual.parse::<u32>() != Ok(offset_ms)
            || ((native_clock_s - origin) - f64::from(offset_ms) / 1000.0).abs() > 1e-8
        {
            return Err(Invalid);
        }
        let positive = |raw| finite(raw).filter(|x| *x > 0.0).ok_or(Invalid);
        out.push(Row {
            offset_ms,
            native_clock_s,
            values: [positive(heart)?, positive(breath)?, positive(pressure)?],
        });
        if offset_ms == plan.start || offset_ms == plan.stop {
            let ctl = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
            let ["control", stamp, level, marker] = ctl.as_slice() else {
                return Err(Invalid);
            };
            let (amount, state) = if !applied {
                (0.0, "reference")
            } else if offset_ms == plan.start {
                (requested, "begun")
            } else {
                (0.0, "ended")
            };
            if stamp.parse::<u32>() != Ok(offset_ms)
                || *marker != state
                || finite(level).map(f64::to_bits) != Some(amount.to_bits())
            {
                return Err(Invalid);
            }
        }
    }
    let complete = format!("complete\t{}\t{BOUNDARY}", plan.grid.last().ok_or(Invalid)?);
    if lines.next() != Some(complete.as_str()) || lines.next().is_some() {
        return Err(Invalid);
    }
    Ok((step, out))
}

fn matching(a: &[Row], b: &[Row], boundary: u32) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.offset_ms == b.offset_ms
                && a.native_clock_s.to_bits() == b.native_clock_s.to_bits()
                && (a.offset_ms > boundary
                    || a.values.map(f64::to_bits) == b.values.map(f64::to_bits))
        })
}

impl BioGears820 {
    pub fn run_exercise_course(&self, plan: &Course) -> Result<Trace, SimulationError> {
        let native = self.inspect_native()?;
        let p = plan.profile;
        let sex = if p.sex_model == SexModel::Male {
            "male"
        } else {
            "female"
        };
        let execute = |applied: bool| {
            let work = ProbeWorkDir::new(&self.work_root)?;
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&work.0)
                .arg("--exercise-course")
                .arg(sex)
                .arg(p.age_years.to_string())
                .arg(p.height_m.to_string())
                .arg(p.weight_kg.to_string())
                .arg(plan.start.to_string())
                .arg(plan.stop.to_string())
                .arg(if applied {
                    plan.level.to_string()
                } else {
                    "0".into()
                })
                .args(plan.grid.iter().map(u32::to_string))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .env("LC_ALL", "C");
            let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 4096)?;
            decode(&raw, plan, applied, &native)
        };
        let (step, reference) = execute(false)?;
        let (other, exercise) = execute(true)?;
        if step != other || !matching(&reference, &exercise, plan.start) {
            return Err(SimulationError::InvalidProviderOutput);
        }
        Ok(Trace {
            revision: native.revision,
            native_step_ms: step,
            reference,
            exercise,
        })
    }
}

impl Pulse440 {
    pub fn run_pulse_exercise_course(&self, plan: &Course) -> Result<Trace, SimulationError> {
        let native = self.inspect_native()?;
        let p = plan.profile;
        let sex = if p.sex_model == SexModel::Male {
            "male"
        } else {
            "female"
        };
        let execute = |applied: bool| {
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&self.data_root)
                .arg("--exercise-course")
                .arg(&self.data_root)
                .arg(sex)
                .arg(p.age_years.to_string())
                .arg(p.height_m.to_string())
                .arg(p.weight_kg.to_string())
                .arg(plan.start.to_string())
                .arg(plan.stop.to_string())
                .arg(if applied {
                    plan.level.to_string()
                } else {
                    "0".into()
                })
                .args(plan.grid.iter().map(u32::to_string))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .env("LC_ALL", "C");
            let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 4096)?;
            decode(&raw, plan, applied, &native)
        };
        let (step, reference) = execute(false)?;
        let (other, exercise) = execute(true)?;
        if step != other || !matching(&reference, &exercise, plan.start) {
            return Err(SimulationError::InvalidProviderOutput);
        }
        Ok(Trace {
            revision: native.revision,
            native_step_ms: step,
            reference,
            exercise,
        })
    }
}

/// Differences are always within the same engine and start state;
/// a comparison never implies cross-engine physiological equivalence.
pub fn model_differences(trace: &Trace) -> impl Iterator<Item = (u32, [f64; 3])> + '_ {
    trace.reference.iter().zip(&trace.exercise).map(|(r, e)| {
        (
            r.offset_ms,
            std::array::from_fn(|i| e.values[i] - r.values[i]),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn witness(provider: &'static str, version: &'static str, revision: &str) -> NativeProbeInfo {
        NativeProbeInfo {
            provider,
            version,
            operations: &[],
            checked_local_layout: "test",
            revision: revision.into(),
        }
    }

    const DOC: &str = "simumonde-synthetic-exercise-course-v1\nprofile\tmale\t39\t1.76\t72\nexercise\t1000\t2000\t0.15\nsample\t0\nsample\t1000\nsample\t2000\nsample\t10000\n";
    const NATIVE: &str = "simumonde-native-exercise-course-v1\tbiogears-8.2.0\t8.2.0+1\t4195c28b\t1000\t2000\t0.15\t20\t4\tboundary-observed-before-control\nobservation\t0\t0\t72\t12\t90\nobservation\t1000\t1\t72\t12\t90\ncontrol\t1000\t0.15\tbegun\nobservation\t2000\t2\t73\t13\t91\ncontrol\t2000\t0\tended\nobservation\t10000\t10\t73\t13\t91\ncomplete\t10000\tboundary-observed-before-control\n";
    #[test]
    fn exercise_course_rejects_unsampled_boundaries_and_forged_control_receipts() {
        let plan = Course::parse(DOC.as_bytes()).unwrap();
        assert_eq!(
            decode(
                NATIVE.as_bytes(),
                &plan,
                true,
                &witness("biogears-8.2.0", "8.2.0+1", "4195c28b")
            )
            .unwrap()
            .0,
            20
        );
        for bad in [
            DOC.replace("\t1000\t2000", "\t1100\t2000"),
            DOC.replace("\t0.15", "\t0"),
            DOC.replace("sample\t10000\n", ""),
        ] {
            assert!(Course::parse(bad.as_bytes()).is_err());
        }
        for bad in [
            NATIVE.replace("\t0\tended", "\t0.15\tended"),
            NATIVE.replace("ended", "begun"),
            NATIVE.replace("\t20\t4", "\t21\t4"),
            NATIVE.replace("\t2\t73", "\t2.01\t73"),
        ] {
            assert!(
                decode(
                    bad.as_bytes(),
                    &plan,
                    true,
                    &witness("biogears-8.2.0", "8.2.0+1", "4195c28b")
                )
                .is_err()
            );
        }
    }
    #[test]
    fn exercise_receipts_bind_provider_identity_and_deltas_stay_within_provider() {
        let plan = Course::parse(DOC.replace(SCHEMA, MODEL_SCHEMA).as_bytes()).unwrap();
        let identity = witness("pulse-4.4.0", "4.4.0", "5e29e5b");
        assert!(decode(NATIVE.as_bytes(), &plan, true, &identity).is_err());
        let pulse = NATIVE.replace(
            "biogears-8.2.0\t8.2.0+1\t4195c28b",
            "pulse-4.4.0\t4.4.0\t5e29e5b",
        );
        let (step, exercise) = decode(pulse.as_bytes(), &plan, true, &identity).unwrap();
        let reference = exercise
            .iter()
            .map(|x| Row {
                offset_ms: x.offset_ms,
                native_clock_s: x.native_clock_s,
                values: [72.0, 12.0, 90.0],
            })
            .collect();
        let trace = Trace {
            revision: identity.revision,
            native_step_ms: step,
            reference,
            exercise,
        };
        assert_eq!(
            model_differences(&trace).collect::<Vec<_>>(),
            [
                (0, [0.0; 3]),
                (1000, [0.0; 3]),
                (2000, [1.0; 3]),
                (10000, [1.0; 3])
            ]
        );
    }
}
