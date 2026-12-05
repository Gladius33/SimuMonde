//! Three fixed independent arms under the same fictional native condition.
//! No clinical choice, prescription inputs, or efficacy inference.
use std::process::{Command, Stdio};

use crate::{
    NativeProbeInfo, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SyntheticProfile,
    airway_transition::{SHOWCASE_SUPPORT, VIRTUAL_SUPPORT},
    copd_course::time_ms,
    run_bounded_with_cap, run_bounded_with_optional_input,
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
pub const RESTORE_SCHEMA: &str = "simumonde-synthetic-fibrosis-support-restore-v1";

pub const PROCESS_SCHEMA: &str = "simumonde-synthetic-fibrosis-process-restore-v1";
const PROCESS_DRIVER: &str = "fibrosis-process-restore";
const MAX_CAPTURE_BYTES: usize = 8 * 1024 * 1024;
const MAX_CAPTURE_TRANSCRIPT: usize = 16384;

pub struct RestorePlan {
    study: Plan,
    cut: u32,
    separate_processes: bool,
}

impl RestorePlan {
    pub fn parse(raw: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let mut lines = std::str::from_utf8(raw)
            .map_err(|_| BadSchema)?
            .splitn(6, '\n');
        let separate_processes = match lines.next() {
            Some(RESTORE_SCHEMA) => false,
            Some(PROCESS_SCHEMA) => true,
            _ => return Err(BadSchema),
        };
        let profile = lines.next().ok_or(BadSchema)?;
        let condition = lines.next().ok_or(BadSchema)?;
        let start = lines.next().ok_or(BadSchema)?;
        let cut = lines
            .next()
            .and_then(|row| row.strip_prefix("checkpoint\t"))
            .and_then(time_ms)
            .ok_or(BadValue)?;
        let tail = lines.next().ok_or(BadSchema)?;
        let study =
            Plan::parse(format!("{SCHEMA}\n{profile}\n{condition}\n{start}\n{tail}").as_bytes())?;
        if cut <= study.onset || !study.grid.contains(&cut) || study.grid.last() == Some(&cut) {
            return Err(BadValue);
        }
        Ok(Self {
            study,
            cut,
            separate_processes,
        })
    }

    pub const fn separate_processes(&self) -> bool {
        self.separate_processes
    }

    pub const fn driver(&self) -> &'static str {
        if self.separate_processes {
            PROCESS_DRIVER
        } else {
            "fibrosis-support-restore"
        }
    }

    pub const fn parameters(&self) -> (f64, u32, u32) {
        (self.study.initial, self.study.onset, self.cut)
    }
}

pub struct Difference {
    pub max_absolute: f64,
    pub first_different_ms: Option<u32>,
}

pub struct RestoreAudit {
    pub revision: String,
    pub step_ms: u32,
    pub checkpoint_bytes: u32,
    pub pairs: Vec<(Row, Row)>,
    pub clock: Difference,
    pub signals: [Difference; 6],
}

fn decode_restore(
    raw: &[u8],
    plan: &RestorePlan,
    identity: &NativeProbeInfo,
) -> Result<RestoreAudit, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let mut lines = std::str::from_utf8(raw)
        .map_err(|_| Invalid)?
        .strip_suffix('\n')
        .ok_or(Invalid)?
        .split('\n');
    let first = lines.next().ok_or(Invalid)?;
    let (header, cut) = first.rsplit_once('\t').ok_or(Invalid)?;
    let base_header = header
        .strip_prefix("simumonde-native-fibrosis-support-restore-v1")
        .ok_or(Invalid)?;
    if cut.parse::<u32>() != Ok(plan.cut) {
        return Err(Invalid);
    }
    let mut projected = format!("simumonde-native-fibrosis-support-v1{base_header}\n");
    let mut checkpoint_bytes = None;
    let mut restored = Vec::new();
    let mut epoch = None;
    for &offset in &plan.study.grid {
        let line = lines.next().ok_or(Invalid)?;
        projected.push_str(line);
        projected.push('\n');
        let mut fields = line.split('\t');
        if offset == 0 {
            if fields.next() != Some("observation") || fields.next() != Some("0") {
                return Err(Invalid);
            }
            epoch = fields
                .next()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v >= 0.0);
        }
        if offset == plan.study.onset {
            projected.push_str(lines.next().ok_or(Invalid)?);
            projected.push('\n');
        }
        if offset == plan.cut {
            let item = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
            let ["checkpoint", at, bytes] = item.as_slice() else {
                return Err(Invalid);
            };
            if at.parse::<u32>() != Ok(plan.cut) {
                return Err(Invalid);
            }
            checkpoint_bytes = bytes
                .parse::<u32>()
                .ok()
                .filter(|v| *v > 0 && *v <= 8 * 1024 * 1024);
        }
        if offset >= plan.cut {
            let item = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
            let ["restored", at, clock, values @ ..] = item.as_slice() else {
                return Err(Invalid);
            };
            let finite = |v: &str| v.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
            let native_clock_s = finite(clock).ok_or(Invalid)?;
            if at.parse::<u32>() != Ok(offset)
                || values.len() != 6
                || ((native_clock_s - epoch.ok_or(Invalid)?) - f64::from(offset) / 1000.0).abs()
                    > 1e-8
            {
                return Err(Invalid);
            }
            let mut signals = [0.0; 6];
            for (dest, v) in signals.iter_mut().zip(values) {
                *dest = finite(v).ok_or(Invalid)?;
            }
            if signals[0] > 1.0 || signals[1] <= 0.0 {
                return Err(Invalid);
            }
            restored.push(Row {
                offset_ms: offset,
                native_clock_s,
                signals,
            });
        }
    }
    projected.push_str(lines.next().ok_or(Invalid)?);
    projected.push('\n');
    if lines.next().is_some() {
        return Err(Invalid);
    }
    let (step_ms, all) = decode(projected.as_bytes(), &plan.study, 1, identity)?;
    let pairs: Vec<_> = all
        .into_iter()
        .filter(|r| r.offset_ms >= plan.cut)
        .zip(restored)
        .collect();
    let compare = |read: fn(&Row) -> f64| {
        let mut result = Difference {
            max_absolute: 0.0,
            first_different_ms: None,
        };
        for (original, resumed) in &pairs {
            let (a, b) = (read(original), read(resumed));
            if a.to_bits() != b.to_bits() {
                result.first_different_ms.get_or_insert(original.offset_ms);
                result.max_absolute = result.max_absolute.max((a - b).abs());
            }
        }
        result
    };
    Ok(RestoreAudit {
        revision: identity.revision.clone(),
        step_ms,
        checkpoint_bytes: checkpoint_bytes.ok_or(Invalid)?,
        clock: compare(|r| r.native_clock_s),
        signals: [
            compare(|r| r.signals[0]),
            compare(|r| r.signals[1]),
            compare(|r| r.signals[2]),
            compare(|r| r.signals[3]),
            compare(|r| r.signals[4]),
            compare(|r| r.signals[5]),
        ],
        pairs,
    })
}

// A single request gets a fresh capture. No client-controlled checkpoint is
// accepted, cached, written to disk by the adapter, or emitted in its response.
fn split_capture(raw: Vec<u8>) -> Result<(Vec<u8>, Vec<u8>), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let end = raw
        .iter()
        .take(96)
        .position(|&b| b == b'\n')
        .ok_or(Invalid)?;
    let fields = std::str::from_utf8(&raw[..end])
        .map_err(|_| Invalid)?
        .split('\t')
        .collect::<Vec<_>>();
    let ["simumonde-native-fibrosis-capture-frame-v1", report, size] = fields.as_slice() else {
        return Err(Invalid);
    };
    let len = |text: &str, cap| {
        text.parse::<usize>()
            .ok()
            .filter(|n| *n > 0 && *n <= cap && n.to_string() == text)
    };
    let report = len(report, MAX_CAPTURE_TRANSCRIPT).ok_or(Invalid)?;
    let size = len(size, MAX_CAPTURE_BYTES).ok_or(Invalid)?;
    let start = end + 1;
    let offset = start + report;
    if offset + size != raw.len() {
        return Err(Invalid);
    }
    Ok((raw[start..offset].to_vec(), raw[offset..].to_vec()))
}

fn stitch_process_restore(
    continuous: &[u8],
    resumed: &[u8],
    plan: &RestorePlan,
    identity: &NativeProbeInfo,
    step: u32,
    bytes: usize,
) -> Result<RestoreAudit, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    use std::fmt::Write;
    let lines = |raw| -> Result<&str, SimulationError> {
        std::str::from_utf8(raw)
            .map_err(|_| Invalid)?
            .strip_suffix('\n')
            .ok_or(Invalid)
    };
    let mut resume = lines(resumed)?.split('\n');
    let header = resume
        .next()
        .ok_or(Invalid)?
        .split('\t')
        .collect::<Vec<_>>();
    let [
        "simumonde-native-fibrosis-resume-v1",
        provider,
        version,
        revision,
        cut,
        native_step,
        size,
    ] = header.as_slice()
    else {
        return Err(Invalid);
    };
    if *provider != identity.provider
        || *version != identity.version
        || *revision != identity.revision
        || cut.parse::<u32>() != Ok(plan.cut)
        || native_step.parse::<u32>() != Ok(step)
        || size.parse::<usize>() != Ok(bytes)
    {
        return Err(Invalid);
    }
    let mut baseline = lines(continuous)?.split('\n');
    let header = baseline
        .next()
        .ok_or(Invalid)?
        .strip_prefix("simumonde-native-fibrosis-support-v1")
        .ok_or(Invalid)?;
    let mut joined = format!(
        "simumonde-native-fibrosis-support-restore-v1{header}\t{}\n",
        plan.cut
    );
    for &offset in &plan.study.grid {
        writeln!(joined, "{}", baseline.next().ok_or(Invalid)?).unwrap();
        if offset == plan.study.onset {
            writeln!(joined, "{}", baseline.next().ok_or(Invalid)?).unwrap();
        }
        if offset == plan.cut {
            writeln!(joined, "checkpoint\t{offset}\t{bytes}").unwrap();
        }
        if offset >= plan.cut {
            writeln!(joined, "{}", resume.next().ok_or(Invalid)?).unwrap();
        }
    }
    let end = plan.study.grid.last().ok_or(Invalid)?;
    if resume.next() != Some(format!("complete\t{end}").as_str()) || resume.next().is_some() {
        return Err(Invalid);
    }
    writeln!(joined, "{}", baseline.next().ok_or(Invalid)?).unwrap();
    if baseline.next().is_some() {
        return Err(Invalid);
    }
    decode_restore(joined.as_bytes(), plan, identity)
}

impl Pulse440 {
    pub fn audit_fibrosis_support_restore(
        &self,
        plan: &RestorePlan,
    ) -> Result<RestoreAudit, SimulationError> {
        let native = self.inspect_study_drivers()?;
        if !native.advertises(plan.driver()) {
            return Err(SimulationError::UnsupportedAction);
        }
        if !plan.separate_processes() {
            let probe = self.fibrosis_restore_command(plan, "--fibrosis-support-restore", false);
            let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 16384)?;
            return decode_restore(&raw, plan, &native.identity);
        }
        let capture =
            self.fibrosis_restore_command(plan, "--fibrosis-support-capture-worker", false);
        let frame = run_bounded_with_cap(
            capture,
            RUN_TIMEOUT,
            (MAX_CAPTURE_BYTES + MAX_CAPTURE_TRANSCRIPT + 96) as u64,
        )?;
        let (baseline, state) = split_capture(frame)?;
        // Validate the continuous receipt before invoking the deserializer.
        let (step, _) = decode(&baseline, &plan.study, 1, &native.identity)?;
        let size = state.len();
        let resume = self.fibrosis_restore_command(plan, "--fibrosis-support-resume-worker", true);
        let receipt = run_bounded_with_optional_input(resume, RUN_TIMEOUT, 16384, Some(state))?;
        stitch_process_restore(&baseline, &receipt, plan, &native.identity, step, size)
    }

    fn fibrosis_restore_command(&self, plan: &RestorePlan, mode: &str, has_input: bool) -> Command {
        let p = &plan.study;
        let mut probe = Command::new(&self.executable);
        probe
            .current_dir(&self.data_root)
            .arg(mode)
            .arg(&self.data_root)
            .arg(if p.profile.sex_model == SexModel::Male {
                "male"
            } else {
                "female"
            })
            .arg(p.profile.age_years.to_string())
            .arg(p.profile.height_m.to_string())
            .arg(p.profile.weight_kg.to_string())
            .arg(p.initial.to_string())
            .arg(VIRTUAL_SUPPORT)
            .arg(p.onset.to_string())
            .arg(plan.cut.to_string())
            .args(p.grid.iter().map(u32::to_string))
            .env("LC_ALL", "C")
            .stdin(if has_input {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        probe
    }
}

#[cfg(test)]
mod restore_tests {
    use super::*;
    #[test]
    fn native_capture_frame_refuses_extra_truncated_and_oversized_state() {
        let frame = b"simumonde-native-fibrosis-capture-frame-v1\t3\t4\nabc\x00\xff12";
        let (transcript, state) = split_capture(frame.to_vec()).unwrap();
        assert_eq!(transcript, b"abc");
        assert_eq!(state, b"\x00\xff12");
        let mut extra = frame.to_vec();
        extra.push(0);
        for bad in [
            frame[..frame.len() - 1].to_vec(),
            extra,
            b"simumonde-native-fibrosis-capture-frame-v1\t3\t8388609\nabc1111".to_vec(),
            b"simumonde-native-fibrosis-capture-frame-v1\t03\t4\nabc1111".to_vec(),
            b"simumonde-native-fibrosis-capture-frame-v1\t3\t0\nabc".to_vec(),
        ] {
            assert!(split_capture(bad).is_err());
        }
    }

    #[test]
    fn native_fibrosis_restore_localizes_drift_by_signal_without_granting_equivalence() {
        let source = "simumonde-synthetic-fibrosis-support-restore-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-fibrosis\t0.3\nsupport\t1000\ncheckpoint\t2000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t3000\n";
        let plan = RestorePlan::parse(source.as_bytes()).unwrap();
        assert!(
            RestorePlan::parse(
                source
                    .replace("checkpoint\t2000", "checkpoint\t1000")
                    .as_bytes()
            )
            .is_err()
        );
        let identity = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let raw = format!(
            "simumonde-native-fibrosis-support-restore-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t0.3\t{VIRTUAL_SUPPORT}\t1000\t20\t4\tsample-before-support\t2000\nobservation\t0\t0\t0.9\t60\t40\t42\t5\t8\nobservation\t1000\t1\t0.9\t60\t40\t42\t5\t8\nsupport\t1000\t{VIRTUAL_SUPPORT}\nobservation\t2000\t2\t0.9\t60\t40\t42\t5\t8\ncheckpoint\t2000\t4096\nrestored\t2000\t2\t0.9\t60\t40\t42\t5\t8\nobservation\t3000\t3\t0.9\t60\t40\t42\t5\t8\nrestored\t3000\t3\t0.9\t60\t40\t42\t5\t8.5\ncomplete\t3000\tsample-before-support\toxygen-action-accepted\n"
        );
        let audit = decode_restore(raw.as_bytes(), &plan, &identity).unwrap();
        assert_eq!(audit.clock.first_different_ms, None);
        assert_eq!(audit.signals[0].first_different_ms, None);
        assert_eq!(audit.signals[5].first_different_ms, Some(3000));
        assert_eq!(audit.signals[5].max_absolute, 0.5);
        for bad in [
            raw.replace("checkpoint\t2000\t4096", "checkpoint\t2000\t0"),
            raw.replace("restored\t3000", "restored\t2000"),
            raw.replace("\t8.5\n", "\tNaN\n"),
            raw.replace("restored\t3000\t3", "restored\t3000\t4"),
        ] {
            assert!(decode_restore(bad.as_bytes(), &plan, &identity).is_err());
        }
    }
}
