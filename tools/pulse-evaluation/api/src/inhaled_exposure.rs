//! Native readings from one pinned vendor teaching clip. This is exposure
//! observability, never a dose chooser or a treatment-effect model.
use std::process::{Command, Stdio};

use crate::{
    NativeProbeInfo, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SyntheticProfile,
    run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

pub const SCHEMA: &str = "simumonde-synthetic-inhaled-exposure-v1";
pub const COMPOUND: &str = "Albuterol";
pub const BOUNDARY: &str = "sample-before-fixture";

pub struct Plan {
    profile: SyntheticProfile,
    onset_ms: u32,
    grid: Vec<u32>,
}

fn offset(input: &str) -> Option<u32> {
    if input.is_empty() || !input.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    input.parse().ok().filter(|x| *x <= 180000 && x % 1000 == 0)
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
        let onset_ms = lines
            .next()
            .and_then(|row| row.strip_prefix("fixture\t"))
            .and_then(offset)
            .filter(|x| *x > 0)
            .ok_or(BadValue)?;
        let mut grid = Vec::new();
        for row in lines {
            let at = offset(row.strip_prefix("sample\t").ok_or(BadSchema)?).ok_or(BadValue)?;
            if grid.len() == 16 || grid.last().is_some_and(|last| at <= *last) {
                return Err(BadValue);
            }
            grid.push(at);
        }
        if grid.len() < 4
            || grid.first() != Some(&0)
            || !grid.contains(&onset_ms)
            || grid.last() == Some(&onset_ms)
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            onset_ms,
            grid,
        })
    }

    pub const fn onset_ms(&self) -> u32 {
        self.onset_ms
    }
}

#[derive(Debug)]
pub struct Row {
    pub offset_ms: u32,
    pub native_clock_s: f64,
    /// Plasma ug/L, blood mass ug, tissue mass ug. None is never treated as zero.
    pub values: [Option<f64>; 3],
}

#[derive(Debug)]
pub struct Trace {
    pub revision: String,
    pub step_ms: u32,
    pub reference: Vec<Row>,
    pub fixture: Vec<Row>,
}

fn decode(
    bytes: &[u8],
    plan: &Plan,
    fixture: bool,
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
        "simumonde-native-inhaled-exposure-v1",
        provider,
        version,
        rev,
        COMPOUND,
        arm,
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
        .filter(|x| *x > 0 && 1000 % x == 0)
        .ok_or(Invalid)?;
    if *provider != identity.provider
        || *version != identity.version
        || *rev != identity.revision
        || *arm != if fixture { "fixture" } else { "reference" }
        || onset.parse::<u32>() != Ok(plan.onset_ms)
        || count.parse::<usize>() != Ok(plan.grid.len())
    {
        return Err(Invalid);
    }
    let mut rows = Vec::new();
    let mut origin = None;
    for &offset_ms in &plan.grid {
        let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
        let ["observation", at, t, plasma, blood, tissue] = row.as_slice() else {
            return Err(Invalid);
        };
        let native_clock_s = t
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x >= 0.0)
            .ok_or(Invalid)?;
        let origin = *origin.get_or_insert(native_clock_s);
        if at.parse::<u32>() != Ok(offset_ms)
            || ((native_clock_s - origin) - f64::from(offset_ms) / 1000.0).abs() > 1e-8
        {
            return Err(Invalid);
        }
        let mut values = [None; 3];
        for (out, v) in values.iter_mut().zip([plasma, blood, tissue]) {
            if *v != "-" {
                *out = Some(
                    v.parse::<f64>()
                        .ok()
                        .filter(|x| x.is_finite() && !x.is_sign_negative())
                        .ok_or(Invalid)?,
                );
            }
        }
        rows.push(Row {
            offset_ms,
            native_clock_s,
            values,
        });
        if offset_ms == plan.onset_ms {
            let event: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            let ["fixture", when, receipt] = event.as_slice() else {
                return Err(Invalid);
            };
            if when.parse::<u32>() != Ok(offset_ms)
                || *receipt != if fixture { "accepted" } else { "reference" }
            {
                return Err(Invalid);
            }
        }
    }
    let end: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let ["complete", last, witness, BOUNDARY] = end.as_slice() else {
        return Err(Invalid);
    };
    if last.parse::<u32>().ok() != plan.grid.last().copied()
        || *witness
            != if fixture {
                "inhaler-observed"
            } else {
                "no-fixture"
            }
        || lines.next().is_some()
    {
        return Err(Invalid);
    }
    Ok((step, rows))
}

fn matched(reference: &[Row], fixture: &[Row], onset: u32) -> bool {
    let bits = |v: Option<f64>| v.map(f64::to_bits);
    reference.len() == fixture.len()
        && reference.iter().zip(fixture).all(|(a, b)| {
            a.offset_ms == b.offset_ms
                && a.native_clock_s.to_bits() == b.native_clock_s.to_bits()
                && (a.offset_ms > onset || a.values.map(bits) == b.values.map(bits))
        })
}

impl Pulse440 {
    pub fn run_inhaled_exposure(&self, plan: &Plan) -> Result<Trace, SimulationError> {
        let inventory = self.inspect_study_drivers()?;
        if !inventory.advertises("inhaled-exposure") {
            return Err(SimulationError::UnsupportedAction);
        }
        self.verify_study_showcase(&inventory)?;
        let p = plan.profile;
        let execute = |fixture: bool| {
            let mut probe = Command::new(&self.executable);
            probe
                .current_dir(&self.data_root)
                .arg("--inhaled-exposure")
                .arg(&self.data_root)
                .arg(if p.sex_model == SexModel::Male {
                    "male"
                } else {
                    "female"
                })
                .arg(p.age_years.to_string())
                .arg(p.height_m.to_string())
                .arg(p.weight_kg.to_string())
                .arg(if fixture { "fixture" } else { "reference" })
                .arg(plan.onset_ms.to_string())
                .args(plan.grid.iter().map(u32::to_string))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .env("LC_ALL", "C");
            let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 8192)?;
            decode(&raw, plan, fixture, &inventory.identity)
        };
        let (step_ms, reference) = execute(false)?;
        let (other, fixture) = execute(true)?;
        if step_ms != other || !matched(&reference, &fixture, plan.onset_ms) {
            return Err(SimulationError::InvalidProviderOutput);
        }
        Ok(Trace {
            revision: inventory.identity.revision,
            step_ms,
            reference,
            fixture,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = "simumonde-synthetic-inhaled-exposure-v1\nprofile\tfemale\t43\t1.68\t65\nfixture\t1000\nsample\t0\nsample\t1000\nsample\t10000\nsample\t180000\n";
    const NATIVE: &str = "simumonde-native-inhaled-exposure-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tAlbuterol\tfixture\t1000\t20\t4\tsample-before-fixture\nobservation\t0\t0\t-\t-\t-\nobservation\t1000\t1\t-\t-\t-\nfixture\t1000\taccepted\nobservation\t10000\t10\t0\t-\t0.4\nobservation\t180000\t180\t0.3\t0.2\t0.6\ncomplete\t180000\tinhaler-observed\tsample-before-fixture\n";

    #[test]
    fn inhaled_exposure_distinguishes_unavailable_readouts_from_measured_zero() {
        let p = Plan::parse(DOC.as_bytes()).unwrap();
        let identity = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let parse = |s: &str| decode(s.as_bytes(), &p, true, &identity);
        let (_, readings) = parse(NATIVE).unwrap();
        assert_eq!(readings[0].values, [None, None, None]);
        assert_eq!(readings[2].values, [Some(0.0), None, Some(0.4)]);
        let (_, false_prefix) = parse(&NATIVE.replace("\t0\t-\t-\t-", "\t0\t0\t-\t-")).unwrap();
        assert!(!matched(&readings, &false_prefix, 1000));
        for bad in [
            NATIVE.replace("Albuterol", "unknown-substance"),
            NATIVE.replace("\t0.4\n", "\tNaN\n"),
            NATIVE.replace("inhaler-observed", "no-fixture"),
            NATIVE.replace("fixture\t1000\taccepted", "fixture\t10000\taccepted"),
        ] {
            assert!(parse(&bad).is_err());
        }
        assert!(Plan::parse(DOC.replace("fixture\t1000", "fixture\t1030").as_bytes()).is_err());
    }
}
