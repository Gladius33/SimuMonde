//! Native-clock comparison of fictional asthma actions; never blends engines.
use std::process::{Command, Stdio};

use crate::{
    BioGears820, NativeProbeInfo, ProbeWorkDir, Pulse440, RUN_TIMEOUT, SexModel, SimulationError,
    SimulationProvider, SyntheticProfile, run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

const NATIVE_SCHEMA: &str = "simumonde-native-asthma-grid-v1";
pub const SCHEMA: &str = "simumonde-synthetic-asthma-grid-v1";
const BOUNDARY: &str = "sample-before-action";

pub struct Plan {
    profile: SyntheticProfile,
    onset: u32,
    withdrawal: u32,
    coefficient: f64,
    grid: Vec<u32>,
}

fn finite(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn clock(s: &str, horizon_ms: u32) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|x| *x <= horizon_ms && x % 100 == 0)
}

impl Plan {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        Self::parse_named(bytes, SCHEMA, "asthma-window")
    }

    pub(crate) fn parse_named(
        bytes: &[u8],
        schema: &str,
        window: &str,
    ) -> Result<Self, ScenarioError> {
        Self::parse_named_with_horizon(bytes, schema, window, 60000)
    }

    pub(crate) fn parse_named_with_horizon(
        bytes: &[u8],
        schema: &str,
        window: &str,
        horizon_ms: u32,
    ) -> Result<Self, ScenarioError> {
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
        if lines.next() != Some(schema) {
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
        let [name, onset, withdrawal, coefficient] = row.as_slice() else {
            return Err(BadSchema);
        };
        if *name != window {
            return Err(BadSchema);
        }
        let onset = clock(onset, horizon_ms)
            .filter(|x| *x > 0)
            .ok_or(BadValue)?;
        let withdrawal = clock(withdrawal, horizon_ms)
            .filter(|x| *x > onset)
            .ok_or(BadValue)?;
        let coefficient = finite(coefficient)
            .filter(|x| *x > 0.0 && *x <= 0.5)
            .ok_or(BadValue)?;
        let mut grid = Vec::new();
        for row in lines {
            let time = clock(row.strip_prefix("sample\t").ok_or(BadSchema)?, horizon_ms)
                .ok_or(BadValue)?;
            if grid.len() == 16 || grid.last().is_some_and(|last| time <= *last) {
                return Err(BadValue);
            }
            grid.push(time);
        }
        if grid.len() < 4
            || grid.first() != Some(&0)
            || !grid.contains(&onset)
            || !grid.contains(&withdrawal)
            || grid.last() == Some(&withdrawal)
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            onset,
            withdrawal,
            coefficient,
            grid,
        })
    }

    pub const fn window(&self) -> (u32, u32, f64) {
        (self.onset, self.withdrawal, self.coefficient)
    }

    pub(crate) fn args(&self, command: &mut Command, applies: bool) {
        self.args_with_initial(command, applies, None);
    }

    pub(crate) fn args_with_initial(
        &self,
        command: &mut Command,
        applies: bool,
        initial: Option<f64>,
    ) {
        let p = self.profile;
        command
            .arg(if p.sex_model == SexModel::Male {
                "male"
            } else {
                "female"
            })
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string());
        if let Some(value) = initial {
            command.arg(value.to_string());
        }
        command
            .arg(self.onset.to_string())
            .arg(self.withdrawal.to_string())
            .arg(if applies {
                self.coefficient.to_string()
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
pub struct Row<const N: usize = 4> {
    pub at_ms: u32,
    pub native_clock_s: f64,
    /// Native channels in the order specified by the selected wire schema.
    pub signals: [f64; N],
}

#[derive(Debug)]
pub struct Trace<const N: usize = 4> {
    pub provider: &'static str,
    pub revision: String,
    pub native_step_ms: u32,
    pub reference: Vec<Row<N>>,
    pub asthma: Vec<Row<N>>,
}

pub(crate) fn decode_named<const N: usize>(
    bytes: &[u8],
    plan: &Plan,
    applied: bool,
    identity: &NativeProbeInfo,
    schema: &str,
) -> Result<(u32, Vec<Row<N>>), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let input = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let mut lines = input.split('\n');
    let header: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let [
        named,
        provider,
        version,
        revision,
        start,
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
        .filter(|x| *x > 0 && 100 % x == 0)
        .ok_or(Invalid)?;
    let coefficient = if applied { plan.coefficient } else { 0.0 };
    if *named != schema
        || *provider != identity.provider
        || *version != identity.version
        || *revision != identity.revision
        || start.parse::<u32>() != Ok(plan.onset)
        || stop.parse::<u32>() != Ok(plan.withdrawal)
        || finite(level).map(f64::to_bits) != Some(coefficient.to_bits())
        || count.parse::<usize>() != Ok(plan.grid.len())
    {
        return Err(Invalid);
    }
    let mut origin = None;
    let mut rows = Vec::new();
    for &at_ms in &plan.grid {
        let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
        let ["observation", at, t, channels @ ..] = row.as_slice() else {
            return Err(Invalid);
        };
        let native_clock_s = finite(t).filter(|x| *x >= 0.0).ok_or(Invalid)?;
        let origin = *origin.get_or_insert(native_clock_s);
        if at.parse::<u32>() != Ok(at_ms)
            || ((native_clock_s - origin) - f64::from(at_ms) / 1000.0).abs() > 1e-8
        {
            return Err(Invalid);
        }
        if channels.len() != N || N < 2 {
            return Err(Invalid);
        }
        let mut signals = [0.0; N];
        for (out, token) in signals.iter_mut().zip(channels) {
            *out = finite(token).filter(|v| *v >= 0.0).ok_or(Invalid)?;
        }
        if signals[0] > 1.0 || signals[1] <= 0.0 {
            return Err(Invalid);
        }
        rows.push(Row {
            at_ms,
            native_clock_s,
            signals,
        });
        if at_ms == plan.onset || at_ms == plan.withdrawal {
            let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            let ["action", at, level, receipt] = row.as_slice() else {
                return Err(Invalid);
            };
            let action = if !applied {
                "reference"
            } else if at_ms == plan.onset {
                "applied"
            } else {
                "withdrawn"
            };
            let expected = if at_ms == plan.onset {
                coefficient
            } else {
                0.0
            };
            if at.parse::<u32>() != Ok(at_ms)
                || *receipt != action
                || finite(level).map(f64::to_bits) != Some(expected.to_bits())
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

fn matched<const N: usize>(reference: &[Row<N>], asthma: &[Row<N>], onset: u32) -> bool {
    reference.len() == asthma.len()
        && reference.iter().zip(asthma).all(|(a, b)| {
            a.at_ms == b.at_ms
                && a.native_clock_s.to_bits() == b.native_clock_s.to_bits()
                && (a.at_ms > onset || a.signals.map(f64::to_bits) == b.signals.map(f64::to_bits))
        })
}

pub(crate) fn run_named<const N: usize>(
    plan: &Plan,
    schema: &str,
    identity: NativeProbeInfo,
    exec: impl Fn(bool) -> Result<Vec<u8>, SimulationError>,
) -> Result<Trace<N>, SimulationError> {
    let (a, reference) = decode_named(&exec(false)?, plan, false, &identity, schema)?;
    let (b, asthma) = decode_named(&exec(true)?, plan, true, &identity, schema)?;
    if a != b || !matched(&reference, &asthma, plan.onset) {
        return Err(SimulationError::InvalidProviderOutput);
    }
    Ok(Trace {
        provider: identity.provider,
        revision: identity.revision,
        native_step_ms: a,
        reference,
        asthma,
    })
}

impl Pulse440 {
    pub fn run_asthma_grid(&self, plan: &Plan) -> Result<Trace, SimulationError> {
        run_named(plan, NATIVE_SCHEMA, self.inspect_native()?, |applies| {
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&self.data_root)
                .arg("--asthma-grid")
                .arg(&self.data_root);
            plan.args(&mut probe, applies);
            run_bounded_with_cap(probe, RUN_TIMEOUT, 8192)
        })
    }
}

impl BioGears820 {
    pub fn run_asthma_grid(&self, plan: &Plan) -> Result<Trace, SimulationError> {
        run_named(plan, NATIVE_SCHEMA, self.inspect_native()?, |applies| {
            let work = ProbeWorkDir::new(&self.work_root)?;
            let mut probe = Command::new(&self.executable);
            probe.current_dir(&work.0).arg("--asthma-grid");
            plan.args(&mut probe, applies);
            run_bounded_with_cap(probe, RUN_TIMEOUT, 8192)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOCUMENT: &str = "simumonde-synthetic-asthma-grid-v1\nprofile\tfemale\t43\t1.68\t65\nasthma-window\t1000\t2000\t0.3\nsample\t0\nsample\t1000\nsample\t2000\nsample\t3000\n";
    const NATIVE: &str = "simumonde-native-asthma-grid-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\t1000\t2000\t0.3\t20\t4\tsample-before-action\nobservation\t0\t0\t0.97\t72\t12\t500\nobservation\t1000\t1\t0.97\t72\t12\t500\naction\t1000\t0.3\tapplied\nobservation\t2000\t2\t0.95\t73\t13\t499\naction\t2000\t0\twithdrawn\nobservation\t3000\t3\t0.96\t74\t13\t498\ncomplete\t3000\tsample-before-action\n";

    fn decode(
        bytes: &[u8],
        plan: &Plan,
        applied: bool,
        identity: &NativeProbeInfo,
    ) -> Result<(u32, Vec<Row>), SimulationError> {
        decode_named(bytes, plan, applied, identity, NATIVE_SCHEMA)
    }

    #[test]
    fn asthma_grid_validates_independent_provider_receipt_boundaries_and_signals() {
        let plan = Plan::parse(DOCUMENT.as_bytes()).unwrap();
        let native = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let (_, trial) = decode(NATIVE.as_bytes(), &plan, true, &native).unwrap();
        assert_eq!(trial[3].signals, [0.96, 74.0, 13.0, 498.0]);
        for bad in [
            NATIVE.replace("withdrawn", "applied"),
            NATIVE.replace("\t0.95\t", "\t1.01\t"),
            NATIVE.replace("pulse-4.4.0", "biogears-8.2.0"),
            NATIVE.replace("1000\t1\t", "1000\t1.2\t"),
        ] {
            assert!(decode(bad.as_bytes(), &plan, true, &native).is_err());
        }
        assert!(Plan::parse(DOCUMENT.replace("sample\t2000\n", "").as_bytes()).is_err());
        let (_, changed) = decode(
            NATIVE.replace("0.97\t72", "0.96\t72").as_bytes(),
            &plan,
            true,
            &native,
        )
        .unwrap();
        assert!(!matched(&trial, &changed, 1000));
    }
}
