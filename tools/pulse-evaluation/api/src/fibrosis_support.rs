//! Three fixed independent arms under the same fictional native condition.
//! No clinical choice, prescription inputs, or efficacy inference.
use std::process::{Command, Stdio};

use crate::{
    NativeProbeInfo, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SyntheticProfile,
    airway_transition::{SHOWCASE_SUPPORT, VIRTUAL_SUPPORT},
    copd_course::time_ms,
    run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

pub const SCHEMA: &str = "simumonde-synthetic-fibrosis-support-v1";
pub const BOUNDARY: &str = "sample-before-support";
pub const PRESETS: [&str; 3] = ["no-support", VIRTUAL_SUPPORT, SHOWCASE_SUPPORT];
pub const RECEIPTS: [&str; 3] = ["no-support", "oxygen-action-accepted", "inhaler-observed"];
pub const SIGNALS: [(&str, &str); 6] = [
    ("oxygen-saturation", "fraction"),
    ("arterial-oxygen-partial-pressure", "mmHg"),
    ("venous-oxygen-partial-pressure", "mmHg"),
    ("arterial-carbon-dioxide-partial-pressure", "mmHg"),
    ("cardiac-output", "L/min"),
    ("pulmonary-ventilation", "L/min"),
];

pub struct Plan {
    profile: SyntheticProfile,
    initial: f64,
    onset: u32,
    grid: Vec<u32>,
}

impl Plan {
    pub fn parse(raw: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let mut lines = std::str::from_utf8(raw)
            .ok()
            .filter(|x| x.is_ascii())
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
        let initial = lines
            .next()
            .and_then(|line| line.strip_prefix("initial-fibrosis\t"))
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v > 0.0 && *v <= 0.35)
            .ok_or(BadValue)?;
        let onset = lines
            .next()
            .and_then(|line| line.strip_prefix("support\t"))
            .and_then(time_ms)
            .filter(|v| *v > 0)
            .ok_or(BadValue)?;
        let mut grid = Vec::new();
        for line in lines {
            let at = line
                .strip_prefix("sample\t")
                .and_then(time_ms)
                .ok_or(BadSchema)?;
            if grid.len() == 16 || grid.last().is_some_and(|last| at <= *last) {
                return Err(BadValue);
            }
            grid.push(at);
        }
        if grid.len() < 4
            || grid.first() != Some(&0)
            || !grid.contains(&onset)
            || grid.last() == Some(&onset)
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            initial,
            onset,
            grid,
        })
    }

    pub const fn parameters(&self) -> (f64, u32) {
        (self.initial, self.onset)
    }
}

pub struct Row {
    pub offset_ms: u32,
    pub native_clock_s: f64,
    pub signals: [f64; 6],
}

pub struct Study {
    pub revision: String,
    pub step_ms: u32,
    pub arms: [Vec<Row>; 3],
}

fn decode(
    raw: &[u8],
    plan: &Plan,
    arm: usize,
    identity: &NativeProbeInfo,
) -> Result<(u32, Vec<Row>), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let input = std::str::from_utf8(raw)
        .map_err(|_| Invalid)?
        .strip_suffix('\n')
        .ok_or(Invalid)?;
    let mut lines = input.split('\n');
    let header = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
    let [
        "simumonde-native-fibrosis-support-v1",
        provider,
        version,
        revision,
        initial,
        preset,
        onset,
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
        || *preset != PRESETS[arm]
        || onset.parse::<u32>() != Ok(plan.onset)
        || initial.parse::<f64>().ok().map(f64::to_bits) != Some(plan.initial.to_bits())
        || count.parse::<usize>() != Ok(plan.grid.len())
    {
        return Err(Invalid);
    }
    let finite = |v: &str| v.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
    let mut collected = Vec::new();
    let mut epoch = None;
    for &offset_ms in &plan.grid {
        let rec = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
        let ["observation", at, clock, values @ ..] = rec.as_slice() else {
            return Err(Invalid);
        };
        let native_clock_s = finite(clock).ok_or(Invalid)?;
        let origin = *epoch.get_or_insert(native_clock_s);
        if at.parse::<u32>() != Ok(offset_ms)
            || values.len() != 6
            || ((native_clock_s - origin) - f64::from(offset_ms) / 1000.0).abs() > 1e-8
        {
            return Err(Invalid);
        }
        let mut signals = [0.0; 6];
        for (out, token) in signals.iter_mut().zip(values) {
            *out = finite(token).ok_or(Invalid)?;
        }
        if signals[0] > 1.0 || signals[1] <= 0.0 {
            return Err(Invalid);
        }
        collected.push(Row {
            offset_ms,
            native_clock_s,
            signals,
        });
        if offset_ms == plan.onset
            && lines.next() != Some(format!("support\t{offset_ms}\t{preset}").as_str())
        {
            return Err(Invalid);
        }
    }
    if lines.next()
        != Some(
            format!(
                "complete\t{}\t{BOUNDARY}\t{}",
                plan.grid.last().ok_or(Invalid)?,
                RECEIPTS[arm]
            )
            .as_str(),
        )
        || lines.next().is_some()
    {
        return Err(Invalid);
    }
    Ok((step, collected))
}

fn matches_reference(reference: &[Row], arm: &[Row], onset: u32) -> bool {
    reference.len() == arm.len()
        && reference.iter().zip(arm).all(|(a, b)| {
            a.offset_ms == b.offset_ms
                && a.native_clock_s.to_bits() == b.native_clock_s.to_bits()
                && (a.offset_ms > onset
                    || a.signals.map(f64::to_bits) == b.signals.map(f64::to_bits))
        })
}

impl Pulse440 {
    pub fn run_fibrosis_support(&self, plan: &Plan) -> Result<Study, SimulationError> {
        let inventory = self.inspect_study_drivers()?;
        if !inventory.advertises("fibrosis-support") {
            return Err(SimulationError::UnsupportedAction);
        }
        self.verify_study_showcase(&inventory)?;
        let native = inventory.identity;
        let mut step_ms = None;
        let mut arms: [Vec<Row>; 3] = std::array::from_fn(|_| Vec::new());
        for (idx, preset) in PRESETS.into_iter().enumerate() {
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&self.data_root)
                .arg("--fibrosis-support")
                .arg(&self.data_root)
                .arg(if plan.profile.sex_model == SexModel::Male {
                    "male"
                } else {
                    "female"
                })
                .arg(plan.profile.age_years.to_string())
                .arg(plan.profile.height_m.to_string())
                .arg(plan.profile.weight_kg.to_string())
                .arg(plan.initial.to_string())
                .arg(preset)
                .arg(plan.onset.to_string())
                .args(plan.grid.iter().map(u32::to_string))
                .env("LC_ALL", "C")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 8192)?;
            let (step, rows) = decode(&raw, plan, idx, &native)?;
            if *step_ms.get_or_insert(step) != step
                || (idx != 0 && !matches_reference(&arms[0], &rows, plan.onset))
            {
                return Err(SimulationError::InvalidProviderOutput);
            }
            arms[idx] = rows;
        }
        Ok(Study {
            revision: native.revision,
            step_ms: step_ms.ok_or(SimulationError::InvalidProviderOutput)?,
            arms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = "simumonde-synthetic-fibrosis-support-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-fibrosis\t0.3\nsupport\t1000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t3000\n";

    #[test]
    fn fibrosis_support_rejects_mismatched_vendor_receipts_and_unmatched_references() {
        let plan = Plan::parse(DOC.as_bytes()).unwrap();
        let identity = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".to_owned(),
            operations: &[],
            checked_local_layout: "test",
        };
        let tsv = "simumonde-native-fibrosis-support-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t0.3\tno-support\t1000\t20\t4\tsample-before-support\nobservation\t0\t0\t0.9\t60\t40\t42\t5\t8\nobservation\t1000\t1\t0.9\t60\t40\t42\t5\t8\nsupport\t1000\tno-support\nobservation\t2000\t2\t0.9\t60\t40\t42\t5\t8\nobservation\t3000\t3\t0.9\t60\t40\t42\t5\t8\ncomplete\t3000\tsample-before-support\tno-support\n";
        let (_, valid) = decode(tsv.as_bytes(), &plan, 0, &identity).unwrap();
        assert_eq!(valid.len(), 4);
        for bad in [
            tsv.replace("support\t1000\tno-support", "support\t1000\twrong"),
            tsv.replace("complete\t3000", "complete\t2000"),
            tsv.replace("0.3", "0.31"),
            tsv.replace(
                "sample-before-support\tno-support\n",
                "sample-before-support\tinhaler-observed\n",
            ),
        ] {
            assert!(decode(bad.as_bytes(), &plan, 0, &identity).is_err());
        }
        let changed = tsv.replace("observation\t1000\t1\t0.9", "observation\t1000\t1\t0.91");
        let (_, changed) = decode(changed.as_bytes(), &plan, 0, &identity).unwrap();
        assert!(!matches_reference(&valid, &changed, plan.onset));
    }
}
