//! Strict paired observations of a vendor-modeled noninfectious event.
//! Coefficients and trajectories apply only to fictional Pulse studies.
use std::process::{Command, Stdio};

use crate::{
    NativeProbeInfo, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationProvider,
    SyntheticProfile, run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

pub const SCHEMA: &str = "simumonde-synthetic-copd-course-v1";
pub const BOUNDARY: &str = "sample-before-exacerbation";

#[derive(Debug)]
pub struct Course {
    profile: SyntheticProfile,
    onset_ms: u32,
    initial: [f64; 3],
    exacerbated: [f64; 3],
    grid: Vec<u32>,
}

fn finite(raw: &str) -> Option<f64> {
    raw.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn time_ms(raw: &str) -> Option<u32> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse().ok().filter(|ms| *ms <= 60000 && ms % 100 == 0)
}

fn shape(raw: &[&str], max: f64) -> Result<[f64; 3], ScenarioError> {
    let [a, b, c] = raw else {
        return Err(ScenarioError::BadSchema);
    };
    let mut result = [0.0; 3];
    for (out, token) in result.iter_mut().zip([a, b, c]) {
        *out = finite(token)
            .filter(|value| !value.is_sign_negative() && *value <= max)
            .ok_or(ScenarioError::BadValue)?;
    }
    Ok(result)
}

impl Course {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(bytes)
            .ok()
            .filter(|s| s.is_ascii())
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?;
        let mut lines = text.split('\n');
        if lines.next() != Some(SCHEMA) {
            return Err(BadSchema);
        }
        let profile = profile(lines.next().ok_or(BadSchema)?)?;
        if !(18.0..=65.0).contains(&profile.age_years)
            || !(1.0..=2.5).contains(&profile.height_m)
            || !(30.0..=200.0).contains(&profile.weight_kg)
        {
            return Err(BadValue);
        }
        let input: Vec<_> = lines.next().ok_or(BadSchema)?.split('\t').collect();
        let initial = shape(
            input.strip_prefix(&["initial-shape"]).ok_or(BadSchema)?,
            0.35,
        )?;
        let input: Vec<_> = lines.next().ok_or(BadSchema)?.split('\t').collect();
        let ["exacerbation", at, rest @ ..] = input.as_slice() else {
            return Err(BadSchema);
        };
        let exacerbated = shape(rest, 0.6)?;
        let onset_ms = time_ms(at).filter(|x| *x > 0).ok_or(BadValue)?;
        if initial == [0.0; 3]
            || initial == exacerbated
            || initial.iter().zip(exacerbated).any(|(a, b)| *a > b)
        {
            return Err(BadValue);
        }
        let mut grid = Vec::new();
        for row in lines {
            let time = time_ms(row.strip_prefix("sample\t").ok_or(BadSchema)?).ok_or(BadValue)?;
            if grid.len() == 16 || grid.last().is_some_and(|last| time <= *last) {
                return Err(BadValue);
            }
            grid.push(time);
        }
        if grid.len() < 3
            || grid.first() != Some(&0)
            || !grid.contains(&onset_ms)
            || grid.last().is_none_or(|last| *last <= onset_ms)
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            onset_ms,
            initial,
            exacerbated,
            grid,
        })
    }

    pub const fn onset_ms(&self) -> u32 {
        self.onset_ms
    }

    pub const fn shapes(&self) -> ([f64; 3], [f64; 3]) {
        (self.initial, self.exacerbated)
    }
}

#[derive(Debug)]
pub struct Row {
    pub offset_ms: u32,
    pub native_clock_s: f64,
    /// Heart/min, breaths/min, tidal volume mL, expiratory resistance cmH2O.s/L.
    pub values: [f64; 4],
}

#[derive(Debug)]
pub struct Trace {
    pub revision: String,
    pub step_ms: u32,
    pub reference: Vec<Row>,
    pub exacerbation: Vec<Row>,
}

fn decode(
    raw: &[u8],
    plan: &Course,
    applied: bool,
    native: &NativeProbeInfo,
) -> Result<(u32, Vec<Row>), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let input = std::str::from_utf8(raw)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let mut lines = input.split('\n');
    let head: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let [
        "simumonde-native-copd-course-v1",
        provider,
        version,
        revision,
        arm,
        onset,
        step,
        count,
        ia,
        il,
        ir,
        ea,
        el,
        er,
        BOUNDARY,
    ] = head.as_slice()
    else {
        return Err(Invalid);
    };
    let expected_arm = if applied { "event" } else { "reference" };
    let step = step
        .parse::<u32>()
        .ok()
        .filter(|x| *x > 0 && 100 % x == 0)
        .ok_or(Invalid)?;
    if *provider != native.provider
        || *version != native.version
        || *revision != native.revision
        || *arm != expected_arm
        || onset.parse::<u32>() != Ok(plan.onset_ms)
        || count.parse::<usize>() != Ok(plan.grid.len())
        || [ia, il, ir, ea, el, er]
            .into_iter()
            .zip(plan.initial.into_iter().chain(plan.exacerbated))
            .any(|(token, value)| finite(token).map(f64::to_bits) != Some(value.to_bits()))
    {
        return Err(Invalid);
    }
    let mut rows = Vec::with_capacity(plan.grid.len());
    let mut origin = None;
    for &offset_ms in &plan.grid {
        let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
        let [
            "observation",
            offset,
            clock,
            heart,
            rate,
            volume,
            resistance,
        ] = row.as_slice()
        else {
            return Err(Invalid);
        };
        let native_clock_s = finite(clock).filter(|x| *x >= 0.0).ok_or(Invalid)?;
        let origin = *origin.get_or_insert(native_clock_s);
        if offset.parse::<u32>() != Ok(offset_ms)
            || ((native_clock_s - origin) - f64::from(offset_ms) / 1000.0).abs() > 1e-8
        {
            return Err(Invalid);
        }
        let mut values = [0.0; 4];
        for (out, token) in values.iter_mut().zip([heart, rate, volume, resistance]) {
            *out = finite(token).filter(|v| *v >= 0.0).ok_or(Invalid)?;
        }
        if values[0] <= 0.0 {
            return Err(Invalid);
        }
        rows.push(Row {
            offset_ms,
            native_clock_s,
            values,
        });
        if offset_ms == plan.onset_ms {
            let event: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            let ["event", at, receipt] = event.as_slice() else {
                return Err(Invalid);
            };
            if at.parse::<u32>() != Ok(offset_ms)
                || *receipt != if applied { "applied" } else { "reference" }
            {
                return Err(Invalid);
            }
        }
    }
    let end: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let ["complete", end, BOUNDARY] = end.as_slice() else {
        return Err(Invalid);
    };
    if end.parse::<u32>().ok() != plan.grid.last().copied() || lines.next().is_some() {
        return Err(Invalid);
    }
    Ok((step, rows))
}

fn matched(reference: &[Row], event: &[Row], onset: u32) -> bool {
    reference.len() == event.len()
        && reference.iter().zip(event).all(|(a, b)| {
            a.offset_ms == b.offset_ms
                && a.native_clock_s.to_bits() == b.native_clock_s.to_bits()
                && (a.offset_ms > onset || a.values.map(f64::to_bits) == b.values.map(f64::to_bits))
        })
}

impl Pulse440 {
    pub fn run_copd_course(&self, plan: &Course) -> Result<Trace, SimulationError> {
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
                .arg("--copd-course")
                .arg(&self.data_root)
                .arg(sex)
                .arg(p.age_years.to_string())
                .arg(p.height_m.to_string())
                .arg(p.weight_kg.to_string())
                .arg(if applied { "event" } else { "reference" })
                .arg(plan.onset_ms.to_string())
                .args(
                    plan.initial
                        .into_iter()
                        .chain(plan.exacerbated)
                        .map(|x| x.to_string()),
                )
                .args(plan.grid.iter().map(u32::to_string))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .env("LC_ALL", "C");
            let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 4096)?;
            decode(&raw, plan, applied, &native)
        };
        let (step_ms, reference) = execute(false)?;
        let (other, exacerbation) = execute(true)?;
        if step_ms != other || !matched(&reference, &exacerbation, plan.onset_ms) {
            return Err(SimulationError::InvalidProviderOutput);
        }
        Ok(Trace {
            revision: native.revision,
            step_ms,
            reference,
            exacerbation,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOCUMENT: &str = "simumonde-synthetic-copd-course-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nsample\t0\nsample\t1000\nsample\t2000\n";
    const NATIVE: &str = "simumonde-native-copd-course-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tevent\t1000\t20\t3\t0.1\t0.08\t0.06\t0.35\t0.22\t0.18\tsample-before-exacerbation\nobservation\t0\t0\t72\t12\t500\t2\nobservation\t1000\t1\t72\t12\t500\t2\nevent\t1000\tapplied\nobservation\t2000\t2\t73\t13\t509\t2.2\ncomplete\t2000\tsample-before-exacerbation\n";

    #[test]
    fn copd_course_binds_native_identity_shapes_and_causal_pair() {
        let native = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            operations: &[],
            checked_local_layout: "test",
            revision: "5e29e5b".into(),
        };
        let plan = Course::parse(DOCUMENT.as_bytes()).unwrap();
        let (_, trial) = decode(NATIVE.as_bytes(), &plan, true, &native).unwrap();
        assert_eq!(trial[2].values, [73.0, 13.0, 509.0, 2.2]);
        let ref_text = NATIVE
            .replace("\tevent\t1000\t20", "\treference\t1000\t20")
            .replace("\tapplied\n", "\treference\n");
        let (_, reference) = decode(ref_text.as_bytes(), &plan, false, &native).unwrap();
        assert!(matched(&reference, &trial, 1000));
        let changed_ref = ref_text.replace("72\t12\t500", "71\t12\t500");
        let (_, changed) = decode(changed_ref.as_bytes(), &plan, false, &native).unwrap();
        assert!(!matched(&changed, &trial, 1000));
        for invalid in [
            NATIVE.replace("\t0.22\t", "\t0.18\t"),
            NATIVE.replace("1000\tapplied", "2000\tapplied"),
            NATIVE.replace("2.2\n", "NaN\n"),
            NATIVE.replace("5e29e5b", "badcafe"),
            NATIVE.replace("2000\t2\t73", "2000\t2.02\t73"),
        ] {
            assert!(decode(invalid.as_bytes(), &plan, true, &native).is_err());
        }
        for invalid in [
            DOCUMENT.replace("\t0.35\t", "\t0.09\t"),
            DOCUMENT.replace("sample\t1000\n", ""),
            DOCUMENT.replace("\t0.08\t", "\t-0\t"),
        ] {
            assert!(Course::parse(invalid.as_bytes()).is_err());
        }
    }
}
