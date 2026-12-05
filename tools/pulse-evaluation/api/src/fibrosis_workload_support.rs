//! Two independent runs isolate the introduction of a fixed virtual support
//! preset inside the same fictional exercise protocol. No treatment inference.
use std::process::{Command, Stdio};

use crate::{
    NativeProbeInfo, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SyntheticProfile,
    asthma_grid::Row,
    fibrosis_exercise::Workload,
    run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

pub const SCHEMA: &str = "simumonde-synthetic-fibrosis-workload-support-v1";
pub const DRIVER: &str = "fibrosis-workload-support";
pub const ARMS: [&str; 2] = ["exercise-only", "fixed-virtual-support"];
pub const BOUNDARY: &str = "sample-before-action";
const NATIVE: &str = "simumonde-native-fibrosis-workload-support-v1";

pub struct Plan {
    profile: SyntheticProfile,
    condition: f64,
    onset: u32,
    support: u32,
    stop: u32,
    level: f64,
    grid: Vec<u32>,
}

fn finite(v: &str) -> Option<f64> {
    v.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn time(raw: &str) -> Option<u32> {
    if !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse().ok().filter(|v| *v <= 120000 && v % 100 == 0)
}

impl Plan {
    pub fn parse(raw: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let mut lines = std::str::from_utf8(raw)
            .ok()
            .filter(|v| v.is_ascii())
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?
            .split('\n');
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
        let window: Vec<_> = lines.next().ok_or(BadSchema)?.split('\t').collect();
        let [
            "workload-support-window",
            condition,
            onset,
            support,
            stop,
            level,
        ] = window.as_slice()
        else {
            return Err(BadSchema);
        };
        let condition = finite(condition)
            .filter(|v| *v > 0.0 && *v <= 0.35)
            .ok_or(BadValue)?;
        let level = finite(level)
            .filter(|v| *v > 0.0 && *v <= 0.3)
            .ok_or(BadValue)?;
        let onset = time(onset).filter(|v| *v > 0).ok_or(BadValue)?;
        let support = time(support).filter(|v| *v > onset).ok_or(BadValue)?;
        let stop = time(stop).filter(|v| *v > support).ok_or(BadValue)?;
        let mut grid = Vec::new();
        for row in lines {
            let at = time(row.strip_prefix("sample\t").ok_or(BadSchema)?).ok_or(BadValue)?;
            if grid.len() == 16 || grid.last().is_some_and(|t| at <= *t) {
                return Err(BadValue);
            }
            grid.push(at);
        }
        if grid.len() < 5
            || grid.first() != Some(&0)
            || grid.last().is_none_or(|t| *t <= stop)
            || [onset, support, stop].iter().any(|t| !grid.contains(t))
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            condition,
            onset,
            support,
            stop,
            level,
            grid,
        })
    }

    pub const fn parameters(&self) -> (f64, u32, u32, u32, f64) {
        (
            self.condition,
            self.onset,
            self.support,
            self.stop,
            self.level,
        )
    }
}

pub struct Study {
    pub revision: String,
    pub step_ms: u32,
    pub arms: [Vec<Row<10>>; 2],
}

fn decode(
    raw: &[u8],
    plan: &Plan,
    identity: &NativeProbeInfo,
    arm: usize,
) -> Result<(u32, Vec<Row<10>>), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let mut lines = std::str::from_utf8(raw)
        .map_err(|_| Invalid)?
        .strip_suffix('\n')
        .ok_or(Invalid)?
        .split('\n');
    let header: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let [
        NATIVE,
        provider,
        version,
        revision,
        label,
        initial,
        onset,
        support,
        stop,
        level,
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
        .filter(|v| *v > 0 && 100 % v == 0)
        .ok_or(Invalid)?;
    if *provider != identity.provider
        || *version != identity.version
        || *revision != identity.revision
        || *label != ARMS[arm]
        || finite(initial).map(f64::to_bits) != Some(plan.condition.to_bits())
        || onset.parse() != Ok(plan.onset)
        || support.parse() != Ok(plan.support)
        || stop.parse() != Ok(plan.stop)
        || finite(level).map(f64::to_bits) != Some(plan.level.to_bits())
        || count.parse() != Ok(plan.grid.len())
    {
        return Err(Invalid);
    }

    let mut epoch = None;
    let mut rows = Vec::new();
    for &offset in &plan.grid {
        let rec: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
        let ["observation", at, clock, channels @ ..] = rec.as_slice() else {
            return Err(Invalid);
        };
        let clock = finite(clock).filter(|v| *v >= 0.0).ok_or(Invalid)?;
        let start = *epoch.get_or_insert(clock);
        if at.parse() != Ok(offset)
            || channels.len() != 10
            || ((clock - start) - f64::from(offset) / 1000.0).abs() > 1e-8
        {
            return Err(Invalid);
        }
        let mut signals = [0.0; 10];
        for (out, token) in signals.iter_mut().zip(channels) {
            *out = finite(token).filter(|v| *v >= 0.0).ok_or(Invalid)?;
        }
        if signals[0] > 1.0 || signals[1] <= 0.0 {
            return Err(Invalid);
        }
        let row = Row {
            at_ms: offset,
            native_clock_s: clock,
            signals,
        };
        Workload::checked(&row, plan.onset < offset && offset <= plan.stop)?;
        rows.push(row);
        let tag = if offset == plan.onset {
            Some("exercise-start")
        } else if offset == plan.support {
            Some(if arm == 0 {
                "no-support-command"
            } else {
                "fixed-virtual-support-accepted"
            })
        } else if offset == plan.stop {
            Some("exercise-withdrawn")
        } else {
            None
        };
        if let Some(tag) = tag {
            if lines.next() != Some(format!("command\t{offset}\t{tag}").as_str()) {
                return Err(Invalid);
            }
        }
    }
    let end = if arm == 0 {
        "no-support"
    } else {
        "support-not-withdrawn"
    };
    if lines.next()
        != Some(
            format!(
                "complete\t{}\t{BOUNDARY}\t{end}",
                plan.grid.last().ok_or(Invalid)?
            )
            .as_str(),
        )
        || lines.next().is_some()
    {
        return Err(Invalid);
    }
    Ok((step, rows))
}

fn matched(reference: &[Row<10>], supported: &[Row<10>], cut: u32) -> bool {
    reference.len() == supported.len()
        && reference.iter().zip(supported).all(|(a, b)| {
            a.at_ms == b.at_ms
                && a.native_clock_s.to_bits() == b.native_clock_s.to_bits()
                && (a.at_ms > cut || a.signals.map(f64::to_bits) == b.signals.map(f64::to_bits))
        })
}

impl Pulse440 {
    pub fn run_fibrosis_workload_support(&self, plan: &Plan) -> Result<Study, SimulationError> {
        use SimulationError::{InvalidProviderOutput as Invalid, UnsupportedAction};
        let native = self.inspect_study_drivers()?;
        if !native.advertises(DRIVER) {
            return Err(UnsupportedAction);
        }
        let mut arms = [Vec::new(), Vec::new()];
        let mut shared_step = None;
        let p = plan.profile;
        for (i, label) in ARMS.into_iter().enumerate() {
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&self.data_root)
                .arg("--fibrosis-workload-support")
                .arg(&self.data_root)
                .arg(if p.sex_model == SexModel::Male {
                    "male"
                } else {
                    "female"
                })
                .arg(p.age_years.to_string())
                .arg(p.height_m.to_string())
                .arg(p.weight_kg.to_string())
                .arg(plan.condition.to_string())
                .arg(plan.onset.to_string())
                .arg(plan.support.to_string())
                .arg(plan.stop.to_string())
                .arg(label)
                .arg(plan.level.to_string())
                .args(plan.grid.iter().map(u32::to_string))
                .env("LC_ALL", "C")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 16384)?;
            let (step, rows) = decode(&raw, plan, &native.identity, i)?;
            if step != *shared_step.get_or_insert(step) {
                return Err(Invalid);
            }
            arms[i] = rows;
        }
        if !matched(&arms[0], &arms[1], plan.support) {
            return Err(Invalid);
        }
        Ok(Study {
            revision: native.identity.revision,
            step_ms: shared_step.ok_or(Invalid)?,
            arms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = "simumonde-synthetic-fibrosis-workload-support-v1\nprofile\tfemale\t43\t1.68\t65\nworkload-support-window\t0.3\t1000\t2000\t3000\t0.23\nsample\t0\nsample\t1000\nsample\t2000\nsample\t3000\nsample\t100000\n";
    const NATIVE_DOC: &str = "simumonde-native-fibrosis-workload-support-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tfixed-virtual-support\t0.3\t1000\t2000\t3000\t0.23\t20\t5\tsample-before-action\nobservation\t0\t0\t0.96\t70\t40\t42\t5\t8\t0\t90\t0\t0\nobservation\t1000\t1\t0.96\t70\t40\t42\t5\t8\t0\t90\t0\t0\ncommand\t1000\texercise-start\nobservation\t2000\t2\t0.95\t70\t40\t42\t5\t8\t0.23\t190\t1\t1\ncommand\t2000\tfixed-virtual-support-accepted\nobservation\t3000\t3\t0.95\t70\t40\t42\t5\t8\t0.23\t190\t1\t1\ncommand\t3000\texercise-withdrawn\nobservation\t100000\t100\t0.95\t70\t40\t42\t5\t8\t0\t90\t0\t0\ncomplete\t100000\tsample-before-action\tsupport-not-withdrawn\n";

    #[test]
    fn workload_support_checks_causal_commands_native_work_and_shared_prefix() {
        let plan = Plan::parse(DOC.as_bytes()).unwrap();
        let identity = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let receipt = |s: &str| decode(s.as_bytes(), &plan, &identity, 1);
        let (_, valid) = receipt(NATIVE_DOC).unwrap();
        assert_eq!(valid.len(), 5);
        for bad in [
            NATIVE_DOC.replace("fixed-virtual-support-accepted", "support-withdrawn"),
            NATIVE_DOC.replace("190\t1\t1", "190\t0\t0"),
            NATIVE_DOC.replace("support-not-withdrawn", "no-support"),
            NATIVE_DOC.replace("2000\t2\t0.95", "2000\t2.01\t0.95"),
        ] {
            assert!(receipt(&bad).is_err());
        }
        let (_, later) = receipt(&NATIVE_DOC.replace("3000\t3\t0.95", "3000\t3\t0.99")).unwrap();
        assert!(matched(&valid, &later, 2000));
        let (_, early) = receipt(&NATIVE_DOC.replace("2000\t2\t0.95", "2000\t2\t0.99")).unwrap();
        assert!(!matched(&valid, &early, 2000));
        for change in [
            DOC.replace("2000\t3000", "3000\t2000"),
            DOC.replace("sample\t2000\n", ""),
            DOC.replace("100000", "120100"),
        ] {
            assert!(Plan::parse(change.as_bytes()).is_err());
        }
    }
}
