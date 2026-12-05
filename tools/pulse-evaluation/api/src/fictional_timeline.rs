//! Bounded provider-owned mixed command sequence with an independent control.
//! Only known fictional model semantics, never clinical treatment inputs.
use std::{
    process::{Command, Stdio},
    time::Duration,
};

use crate::{
    NativeProbeInfo, ProbeWorkDir, Pulse440, RUN_TIMEOUT, SexModel, SimulationError,
    SyntheticProfile,
    asthma_grid::Row,
    fibrosis_exercise::Workload,
    run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

pub const SCHEMA: &str = "simumonde-fictional-native-timeline-v1";
pub const DRIVER: &str = "fictional-native-timeline";
pub const ARMS: [&str; 2] = ["reference", "commanded"];
pub const BOUNDARY: &str = "sample-before-command";
const NATIVE: &str = "simumonde-native-fictional-timeline-v1";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Exercise(f64),
    Shunt(f64),
    FixedVirtualSupport,
}
impl Control {
    pub fn id(self) -> &'static str {
        match self {
            Self::Exercise(_) => "exercise-level",
            Self::Shunt(_) => "shunt-model-coefficient",
            Self::FixedVirtualSupport => "fixed-virtual-support",
        }
    }

    pub fn value(self) -> Option<f64> {
        match self {
            Self::Exercise(v) | Self::Shunt(v) => Some(v),
            Self::FixedVirtualSupport => None,
        }
    }

    fn accepts_output(self, raw: &str) -> bool {
        if let Some(value) = self.value() {
            return finite(raw).map(f64::to_bits) == Some(value.to_bits());
        }
        raw == "-"
    }

    pub fn value_token(self) -> String {
        self.value().map_or_else(|| "-".into(), |v| v.to_string())
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub at_ms: u32,
    pub control: Control,
}
#[derive(Clone)]
pub struct Plan {
    pub(crate) profile: SyntheticProfile,
    pub(crate) condition: f64,
    pub(crate) commands: Vec<Change>,
    pub(crate) grid: Vec<u32>,
}
impl Plan {
    pub fn parse(raw: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let mut lines = std::str::from_utf8(raw)
            .ok()
            .filter(|v| {
                v.is_ascii()
                    && !v
                        .bytes()
                        .any(|b| b.is_ascii_control() && b != b'\n' && b != b'\t')
            })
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
        let condition = bounded(
            lines
                .next()
                .and_then(|v| v.strip_prefix("initial-fibrosis\t"))
                .ok_or(BadSchema)?,
            0.35,
        )
        .ok_or(BadValue)?;
        let mut commands: Vec<Change> = Vec::new();
        let mut grid = Vec::new();
        let mut support_seen = false;
        for raw in lines {
            let fields: Vec<_> = raw.split('\t').collect();
            match fields.as_slice() {
                ["command", at, name, value] if grid.is_empty() => {
                    let at = time(at).filter(|v| *v > 0).ok_or(BadValue)?;
                    if commands.len() == 8 || commands.last().is_some_and(|prior| at <= prior.at_ms)
                    {
                        return Err(BadValue);
                    }
                    let control = match *name {
                        "exercise-level" => Control::Exercise(bounded(value, 0.3).ok_or(BadValue)?),
                        "shunt-model-coefficient" => {
                            Control::Shunt(bounded(value, 0.35).ok_or(BadValue)?)
                        }
                        "fixed-virtual-support" if *value == "-" && !support_seen => {
                            support_seen = true;
                            Control::FixedVirtualSupport
                        }
                        _ => return Err(BadValue),
                    };
                    commands.push(Change { at_ms: at, control });
                }
                ["sample-ms", time_ms] => {
                    let at = time(time_ms).ok_or(BadValue)?;
                    if grid.len() == 16 || grid.last().is_some_and(|t| at <= *t) {
                        return Err(BadValue);
                    }
                    grid.push(at);
                }
                _ => return Err(BadSchema),
            }
        }
        if grid.len() < 3
            || grid.first() != Some(&0)
            || commands.is_empty()
            || !commands
                .iter()
                .any(|v| v.control.value().is_none_or(|x| x > 0.0))
            || commands
                .iter()
                .any(|v| !grid.contains(&v.at_ms) || grid.last() == Some(&v.at_ms))
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            condition,
            commands,
            grid,
        })
    }

    pub fn condition(&self) -> f64 {
        self.condition
    }

    pub fn commands(&self) -> &[Change] {
        &self.commands
    }
}

fn finite(raw: &str) -> Option<f64> {
    raw.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn bounded(raw: &str, max: f64) -> Option<f64> {
    finite(raw).filter(|x| !x.is_sign_negative() && *x <= max)
}

fn time(raw: &str) -> Option<u32> {
    if !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse().ok().filter(|v| *v <= 120000 && v % 100 == 0)
}

pub struct TraceRow {
    pub native: Row<10>,
    pub commanded_exercise: f64,
}
pub struct Study {
    pub revision: String,
    pub step_ms: u32,
    pub arms: [Vec<TraceRow>; 2],
}

fn decode(
    raw: &[u8],
    plan: &Plan,
    identity: &NativeProbeInfo,
    arm: usize,
) -> Result<(u32, Vec<TraceRow>), SimulationError> {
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
        step,
        count,
        samples,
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
        || count.parse::<usize>() != Ok(plan.commands.len())
        || samples.parse::<usize>() != Ok(plan.grid.len())
    {
        return Err(Invalid);
    }
    let mut rows = Vec::new();
    let mut epoch = None;
    let mut program = plan.commands.iter().peekable();
    let mut exercise = 0.0;
    for &offset in &plan.grid {
        let rec: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
        let ["observation", at, clock, channels @ ..] = rec.as_slice() else {
            return Err(Invalid);
        };
        let clock = finite(clock).filter(|v| *v >= 0.0).ok_or(Invalid)?;
        let start = *epoch.get_or_insert(clock);
        if at.parse::<u32>() != Ok(offset)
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
        Workload::checked(&row, exercise > 0.0)?;
        rows.push(TraceRow {
            native: row,
            commanded_exercise: exercise,
        });
        if program.peek().is_some_and(|item| item.at_ms == offset) {
            let command = program.next().ok_or(Invalid)?;
            let receipt: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            let ["command", command_at, id, value, status] = receipt.as_slice() else {
                return Err(Invalid);
            };
            let expected = if arm == 0 {
                "reference-no-action"
            } else {
                "accepted-by-model"
            };
            if command_at.parse::<u32>() != Ok(offset)
                || *id != command.control.id()
                || !command.control.accepts_output(value)
                || *status != expected
            {
                return Err(Invalid);
            }
            if arm == 1
                && let Control::Exercise(v) = command.control
            {
                exercise = v;
            }
        }
    }
    if program.next().is_some()
        || lines.next()
            != Some(format!("complete\t{}\t{BOUNDARY}", plan.grid.last().ok_or(Invalid)?).as_str())
        || lines.next().is_some()
    {
        return Err(Invalid);
    }
    Ok((step, rows))
}

pub(crate) fn matched(reference: &[TraceRow], programmed: &[TraceRow], start: u32) -> bool {
    reference.len() == programmed.len()
        && reference.iter().zip(programmed).all(|(a, b)| {
            let (a, b) = (&a.native, &b.native);
            a.at_ms == b.at_ms
                && a.native_clock_s.to_bits() == b.native_clock_s.to_bits()
                && (a.at_ms > start || a.signals.map(f64::to_bits) == b.signals.map(f64::to_bits))
        })
}

impl Pulse440 {
    pub(crate) fn run_timeline_arm(
        &self,
        identity: &NativeProbeInfo,
        plan: &Plan,
        arm: usize,
        timeout: Duration,
        isolated: bool,
    ) -> Result<(u32, Vec<TraceRow>), SimulationError> {
        let work = isolated
            .then(|| ProbeWorkDir::with_prefix(&std::env::temp_dir(), "simu-pulse-arm"))
            .transpose()?;
        let p = plan.profile;
        let label = ARMS.get(arm).ok_or(SimulationError::InvalidComparison)?;
        let mut probe = Command::new(&self.executable);
        probe
            .current_dir(work.as_ref().map_or(&self.data_root, |dir| &dir.0))
            .arg("--fictional-native-timeline")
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
            .arg(label)
            .arg(plan.commands.len().to_string());
        for change in &plan.commands {
            probe
                .arg(change.at_ms.to_string())
                .arg(change.control.id())
                .arg(change.control.value_token());
        }
        probe
            .args(plan.grid.iter().map(u32::to_string))
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(ref dir) = work {
            probe.env("TMPDIR", &dir.0);
        }
        let raw = run_bounded_with_cap(probe, timeout, 16384)?;
        decode(&raw, plan, identity, arm)
    }

    pub fn run_fictional_timeline(&self, plan: &Plan) -> Result<Study, SimulationError> {
        use SimulationError::{InvalidProviderOutput as Invalid, UnsupportedAction};
        let native = self.inspect_study_drivers()?;
        if !native.advertises(DRIVER) {
            return Err(UnsupportedAction);
        }
        let mut arms = [Vec::new(), Vec::new()];
        let mut shared_step = None;
        for (i, slot) in arms.iter_mut().enumerate() {
            let (step, rows) =
                self.run_timeline_arm(&native.identity, plan, i, RUN_TIMEOUT, false)?;
            if step != *shared_step.get_or_insert(step) {
                return Err(Invalid);
            }
            *slot = rows;
        }
        if !matched(
            &arms[0],
            &arms[1],
            plan.commands.first().ok_or(Invalid)?.at_ms,
        ) {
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
    const DOC: &str = "simumonde-fictional-native-timeline-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-fibrosis\t0.3\ncommand\t1000\texercise-level\t0.23\ncommand\t2000\tshunt-model-coefficient\t0.2\nsample-ms\t0\nsample-ms\t1000\nsample-ms\t2000\nsample-ms\t3000\n";
    const RECEIPT: &str = "simumonde-native-fictional-timeline-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tcommanded\t0.3\t20\t2\t4\tsample-before-command\nobservation\t0\t0\t0.96\t70\t40\t42\t5\t8\t0\t90\t0\t0\nobservation\t1000\t1\t0.96\t70\t40\t42\t5\t8\t0\t90\t0\t0\ncommand\t1000\texercise-level\t0.23\taccepted-by-model\nobservation\t2000\t2\t0.95\t70\t40\t42\t5\t8\t0.23\t190\t1\t1\ncommand\t2000\tshunt-model-coefficient\t0.2\taccepted-by-model\nobservation\t3000\t3\t0.95\t70\t40\t42\t5\t8\t0.23\t190\t1\t1\ncomplete\t3000\tsample-before-command\n";

    #[test]
    fn fictional_timeline_matches_typed_commands_to_sampled_causal_state() {
        let plan = Plan::parse(DOC.as_bytes()).unwrap();
        assert_eq!(plan.commands()[1].control, Control::Shunt(0.2));
        for change in [
            DOC.replace("2000\tshunt", "1000\tshunt"),
            DOC.replace("0.23", "-0.0"),
            DOC.replace("shunt-model-coefficient", "oxygen-flow"),
            DOC.replace("sample-ms\t2000\n", ""),
            DOC.replace("shunt-model-coefficient\t0.2", "fixed-virtual-support\t2"),
        ] {
            assert!(Plan::parse(change.as_bytes()).is_err());
        }
        let native = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let (_, valid) = decode(RECEIPT.as_bytes(), &plan, &native, 1).unwrap();
        assert_eq!(valid[1].commanded_exercise, 0.0);
        assert_eq!(valid[2].commanded_exercise, 0.23);
        for bad in [
            RECEIPT.replace(
                "2000\tshunt-model-coefficient\t0.2",
                "2000\tshunt-model-coefficient\t0.21",
            ),
            RECEIPT.replace("accepted-by-model", "reference-no-action"),
            RECEIPT.replace("190\t1\t1", "190\t0\t0"),
            RECEIPT.replace("complete\t3000", "complete\t4000"),
        ] {
            assert!(decode(bad.as_bytes(), &plan, &native, 1).is_err());
        }
    }
}
