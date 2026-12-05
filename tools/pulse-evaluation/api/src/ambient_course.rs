//! Paired native temperature trajectories for a fictional environment stimulus.
use std::process::{Command, Stdio};

use crate::{
    NativeProbeInfo, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationProvider,
    SyntheticProfile, run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

pub const SCHEMA: &str = "simumonde-synthetic-ambient-course-v1";
const BOUNDARY: &str = "sample-before-ambient-change";

pub struct Plan {
    profile: SyntheticProfile,
    onset: u32,
    return_at: u32,
    delta: f64,
    grid: Vec<u32>,
}

fn finite(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn clock(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|x| *x <= 60000 && x % 100 == 0)
}

impl Plan {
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
        let row: Vec<_> = lines.next().ok_or(BadSchema)?.split('\t').collect();
        let ["ambient-window", onset, return_at, delta] = row.as_slice() else {
            return Err(BadSchema);
        };
        let onset = clock(onset).filter(|x| *x > 0).ok_or(BadValue)?;
        let return_at = clock(return_at).filter(|x| *x > onset).ok_or(BadValue)?;
        let delta = finite(delta)
            .filter(|x| *x != 0.0 && x.abs() <= 4.0)
            .ok_or(BadValue)?;
        let mut grid = Vec::new();
        for row in lines {
            let time = clock(row.strip_prefix("sample\t").ok_or(BadSchema)?).ok_or(BadValue)?;
            if grid.len() == 16 || grid.last().is_some_and(|last| time <= *last) {
                return Err(BadValue);
            }
            grid.push(time);
        }
        if grid.len() < 4
            || grid.first() != Some(&0)
            || !grid.contains(&onset)
            || !grid.contains(&return_at)
            || grid.last() == Some(&return_at)
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            onset,
            return_at,
            delta,
            grid,
        })
    }

    pub const fn window(&self) -> (u32, u32, f64) {
        (self.onset, self.return_at, self.delta)
    }

    fn args(&self, command: &mut Command, applies: bool) {
        let p = self.profile;
        command
            .arg(if p.sex_model == SexModel::Male {
                "male"
            } else {
                "female"
            })
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(self.onset.to_string())
            .arg(self.return_at.to_string())
            .arg(if applies {
                self.delta.to_string()
            } else {
                "0".into()
            })
            .args(self.grid.iter().map(u32::to_string))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
    }
}

#[derive(Debug)]
pub struct Row {
    pub at_ms: u32,
    pub native_clock_s: f64,
    /// Ambient/core/skin °C and signed convective heat loss W.
    pub signals: [f64; 4],
}

#[derive(Debug)]
pub struct Trace {
    pub revision: String,
    pub native_step_ms: u32,
    pub reference: Vec<Row>,
    pub stimulus: Vec<Row>,
}

fn decode(
    bytes: &[u8],
    plan: &Plan,
    applied: bool,
    identity: &NativeProbeInfo,
) -> Result<(u32, Vec<Row>), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let input = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let mut lines = input.split('\n');
    let header: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let [
        "simumonde-native-ambient-course-v1",
        provider,
        version,
        revision,
        start,
        stop,
        level,
        baseline,
        step,
        count,
        BOUNDARY,
    ] = header.as_slice()
    else {
        return Err(Invalid);
    };
    let step = step
        .parse::<u32>()
        .ok()
        .filter(|x| *x > 0 && 100 % x == 0)
        .ok_or(Invalid)?;
    let delta = if applied { plan.delta } else { 0.0 };
    let baseline = finite(baseline)
        .filter(|x| (10.0..=35.0).contains(x))
        .ok_or(Invalid)?;
    let changed = baseline + delta;
    if !(10.0..=35.0).contains(&changed) {
        return Err(Invalid);
    }
    if *provider != identity.provider
        || *version != identity.version
        || *revision != identity.revision
        || start.parse::<u32>() != Ok(plan.onset)
        || stop.parse::<u32>() != Ok(plan.return_at)
        || finite(level).map(f64::to_bits) != Some(delta.to_bits())
        || count.parse::<usize>() != Ok(plan.grid.len())
    {
        return Err(Invalid);
    }
    let mut origin = None;
    let mut rows = Vec::new();
    for &at_ms in &plan.grid {
        let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
        let ["observation", at, t, air, core, skin, heat] = row.as_slice() else {
            return Err(Invalid);
        };
        let native_clock_s = finite(t).filter(|x| *x >= 0.0).ok_or(Invalid)?;
        let origin = *origin.get_or_insert(native_clock_s);
        if at.parse::<u32>() != Ok(at_ms)
            || ((native_clock_s - origin) - f64::from(at_ms) / 1000.0).abs() > 1e-8
        {
            return Err(Invalid);
        }
        let mut signals = [0.0; 4];
        for (out, token) in signals.iter_mut().zip([air, core, skin, heat]) {
            *out = finite(token).ok_or(Invalid)?;
        }
        let ambient = if at_ms > plan.onset && at_ms <= plan.return_at {
            changed
        } else {
            baseline
        };
        if (signals[0] - ambient).abs() > 1e-10 || signals[1] <= 0.0 || signals[2] <= 0.0 {
            return Err(Invalid);
        }
        rows.push(Row {
            at_ms,
            native_clock_s,
            signals,
        });
        if at_ms == plan.onset || at_ms == plan.return_at {
            let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            let ["ambient-action", at, level, receipt] = row.as_slice() else {
                return Err(Invalid);
            };
            let action = if !applied {
                "reference"
            } else if at_ms == plan.onset {
                "applied"
            } else {
                "restored-ambient-only"
            };
            let expected = if at_ms == plan.onset {
                changed
            } else {
                baseline
            };
            if at.parse::<u32>() != Ok(at_ms)
                || *receipt != action
                || finite(level).is_none_or(|value| (value - expected).abs() > 1e-10)
            {
                return Err(Invalid);
            }
        }
    }
    let footer: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let ["complete", at, BOUNDARY] = footer.as_slice() else {
        return Err(Invalid);
    };
    if at.parse::<u32>().ok() != plan.grid.last().copied() || lines.next().is_some() {
        return Err(Invalid);
    }
    Ok((step, rows))
}

fn matched(reference: &[Row], stimulus: &[Row], onset: u32) -> bool {
    reference.len() == stimulus.len()
        && reference.iter().zip(stimulus).all(|(a, b)| {
            a.at_ms == b.at_ms
                && a.native_clock_s.to_bits() == b.native_clock_s.to_bits()
                && (a.at_ms > onset || a.signals.map(f64::to_bits) == b.signals.map(f64::to_bits))
        })
}

fn run(
    plan: &Plan,
    identity: NativeProbeInfo,
    exec: impl Fn(bool) -> Result<Vec<u8>, SimulationError>,
) -> Result<Trace, SimulationError> {
    let (a, reference) = decode(&exec(false)?, plan, false, &identity)?;
    let (b, stimulus) = decode(&exec(true)?, plan, true, &identity)?;
    if a != b || !matched(&reference, &stimulus, plan.onset) {
        return Err(SimulationError::InvalidProviderOutput);
    }
    Ok(Trace {
        revision: identity.revision,
        native_step_ms: a,
        reference,
        stimulus,
    })
}

impl Pulse440 {
    pub fn run_ambient_course(&self, plan: &Plan) -> Result<Trace, SimulationError> {
        run(plan, self.inspect_native()?, |applies| {
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&self.data_root)
                .arg("--ambient-course")
                .arg(&self.data_root);
            plan.args(&mut probe, applies);
            run_bounded_with_cap(probe, RUN_TIMEOUT, 8192)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = "simumonde-synthetic-ambient-course-v1\nprofile\tfemale\t43\t1.68\t65\nambient-window\t1000\t2000\t-3\nsample\t0\nsample\t1000\nsample\t2000\nsample\t3000\n";
    const NATIVE: &str = "simumonde-native-ambient-course-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t1000\t2000\t-3\t22\t20\t4\tsample-before-ambient-change\nobservation\t0\t0\t22\t37\t33\t12\nobservation\t1000\t1\t22\t37\t33\t12\nambient-action\t1000\t19\tapplied\nobservation\t2000\t2\t19\t37\t32.9\t16\nambient-action\t2000\t22\trestored-ambient-only\nobservation\t3000\t3\t22\t36.99\t32.9\t-0.1\ncomplete\t3000\tsample-before-ambient-change\n";

    #[test]
    fn ambient_course_checks_actual_boundary_and_accepts_signed_heat_flow() {
        let c = Plan::parse(DOC.as_bytes()).unwrap();
        let native = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let (_, run) = decode(NATIVE.as_bytes(), &c, true, &native).unwrap();
        assert_eq!(run[3].signals, [22.0, 36.99, 32.9, -0.1]);
        for bad in [
            NATIVE.replace("2000\t2\t19", "2000\t2\t22"),
            NATIVE.replace("3000\t3\t22", "3000\t3\t19"),
            NATIVE.replace("1000\t19\tapplied", "1000\t21\tapplied"),
            NATIVE.replace("-0.1\n", "NaN\n"),
            NATIVE.replace("restored-ambient-only", "restored-body"),
        ] {
            assert!(decode(bad.as_bytes(), &c, true, &native).is_err());
        }
        let (_, changed) = decode(
            NATIVE.replace("37\t33\t12", "37\t33\t13").as_bytes(),
            &c,
            true,
            &native,
        )
        .unwrap();
        assert!(!matched(&run, &changed, 1000));
        for bad in [
            DOC.replace("\t-3\n", "\t4.1\n"),
            DOC.replace("\t-3\n", "\t0\n"),
            DOC.replace("sample\t1000\n", ""),
        ] {
            assert!(Plan::parse(bad.as_bytes()).is_err());
        }
    }
}
