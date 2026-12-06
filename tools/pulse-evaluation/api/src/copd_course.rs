//! Strict paired observations of a vendor-modeled noninfectious event.
//! Coefficients and trajectories apply only to fictional Pulse studies.
use std::process::{Command, Stdio};

use crate::{
    NativeProbeInfo, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationProvider,
    SyntheticProfile, run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError, profile},
};

pub const SCHEMA: &str = "simumonde-synthetic-copd-course-v1";
pub const ROUNDTRIP_SCHEMA: &str = "simumonde-synthetic-copd-roundtrip-v1";
pub const VERTICAL_SCHEMA: &str = "simumonde-synthetic-copd-vertical-v1";
pub const PHASED_SCHEMA: &str = "simumonde-synthetic-copd-phased-vertical-v1";
pub const PHASED_DRIVER: &str = "copd-phased-roundtrip";
pub const BOUNDARY: &str = "sample-before-exacerbation";

#[derive(Debug)]
pub struct Course {
    pub(crate) profile: SyntheticProfile,
    onset_ms: u32,
    initial: [f64; 3],
    exacerbated: [f64; 3],
    pub(crate) grid: Vec<u32>,
    cut: Option<u32>,
    vertical: bool,
    phased: bool,
}

fn finite(raw: &str) -> Option<f64> {
    raw.parse::<f64>().ok().filter(|x| x.is_finite())
}

pub(crate) fn time_ms(raw: &str) -> Option<u32> {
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
        let (roundtrip, vertical, phased) = match lines.next() {
            Some(SCHEMA) => (false, false, false),
            Some(ROUNDTRIP_SCHEMA) => (true, false, false),
            Some(VERTICAL_SCHEMA) => (true, true, false),
            Some(PHASED_SCHEMA) => (true, true, true),
            _ => return Err(BadSchema),
        };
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
        let cut = if roundtrip {
            let at = lines
                .next()
                .and_then(|line| line.strip_prefix("checkpoint\t"))
                .ok_or(BadSchema)?;
            Some(
                time_ms(at)
                    .filter(|x| *x > 0 && (phased || *x > onset_ms))
                    .ok_or(BadValue)?,
            )
        } else {
            None
        };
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
            || cut.is_some_and(|x| !grid.contains(&x) || Some(&x) == grid.last())
        {
            return Err(BadValue);
        }
        Ok(Self {
            profile,
            onset_ms,
            initial,
            exacerbated,
            grid,
            cut,
            vertical,
            phased,
        })
    }

    pub const fn onset_ms(&self) -> u32 {
        self.onset_ms
    }

    pub const fn checkpoint_ms(&self) -> Option<u32> {
        self.cut
    }

    pub const fn is_vertical(&self) -> bool {
        self.vertical
    }

    pub const fn checkpoint_phase(&self) -> Option<&'static str> {
        match self.cut {
            Some(cut) if self.phased && cut < self.onset_ms => Some("before-event"),
            Some(cut) if self.phased && cut == self.onset_ms => Some("at-event-before-action"),
            Some(_) if self.phased => Some("after-event"),
            _ => None,
        }
    }

    pub const fn shapes(&self) -> ([f64; 3], [f64; 3]) {
        (self.initial, self.exacerbated)
    }
}

#[derive(Clone, Debug)]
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

#[derive(Debug)]
pub struct Roundtrip {
    pub revision: String,
    pub step_ms: u32,
    pub checkpoint_ms: u32,
    pub checkpoint_bytes: u32,
    pub continuous: Vec<Row>,
    pub restored: Vec<Row>,
    pub exact_clocks: bool,
    pub exact_signals: bool,
    pub max_absolute_gap: [f64; 4],
}

#[derive(Debug)]
pub struct VerticalProof {
    pub reference: Vec<Row>,
    pub event: Vec<Row>,
    pub audit: Roundtrip,
    pub post_event_differences: usize,
}

struct Decoded {
    step: u32,
    observed: Vec<Row>,
    restored: Vec<Row>,
    size: Option<u32>,
}

fn read_row(
    line: &str,
    kind: &str,
    expected: u32,
    elapsed_ms: u32,
    origin: &mut Option<f64>,
) -> Result<Row, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let row: Vec<_> = line.split('\t').collect();
    let [label, offset, clock, heart, rate, volume, resistance] = row.as_slice() else {
        return Err(Invalid);
    };
    let native_clock_s = finite(clock).filter(|x| *x >= 0.0).ok_or(Invalid)?;
    let base = *origin.get_or_insert(native_clock_s);
    if *label != kind
        || offset.parse::<u32>() != Ok(expected)
        || ((native_clock_s - base) - f64::from(elapsed_ms) / 1000.0).abs() > 1e-8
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
    Ok(Row {
        offset_ms: expected,
        native_clock_s,
        values,
    })
}

pub(crate) fn decode(
    raw: &[u8],
    plan: &Course,
    applied: bool,
    native: &NativeProbeInfo,
) -> Result<(u32, Vec<Row>), SimulationError> {
    let proof = decode_native(raw, plan, applied, native, None)?;
    Ok((proof.step, proof.observed))
}

fn decode_native(
    raw: &[u8],
    plan: &Course,
    applied: bool,
    native: &NativeProbeInfo,
    cut: Option<u32>,
) -> Result<Decoded, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let input = std::str::from_utf8(raw)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let mut lines = input.split('\n');
    let mut head: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let expected_schema = if let Some(at) = cut {
        if let Some(phase) = plan.checkpoint_phase()
            && head.pop() != Some(phase)
        {
            return Err(Invalid);
        }
        if head.pop().and_then(|x| x.parse().ok()) != Some(at) || !applied {
            return Err(Invalid);
        }
        if plan.phased {
            "simumonde-native-copd-phased-roundtrip-v1"
        } else {
            "simumonde-native-copd-roundtrip-v1"
        }
    } else {
        "simumonde-native-copd-course-v1"
    };
    let [
        schema,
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
    if *schema != expected_schema
        || *provider != native.provider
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
    let mut restored = Vec::new();
    let mut size = None;
    let mut origin = None;
    let mut restore_origin = None;
    for &offset_ms in &plan.grid {
        rows.push(read_row(
            lines.next().ok_or(Invalid)?,
            "observation",
            offset_ms,
            offset_ms,
            &mut origin,
        )?);
        if let Some(cut) = cut {
            if offset_ms == cut {
                let checkpoint: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
                let ["checkpoint", at, bytes] = checkpoint.as_slice() else {
                    return Err(Invalid);
                };
                if at.parse::<u32>() != Ok(offset_ms) {
                    return Err(Invalid);
                }
                size = Some(
                    bytes
                        .parse::<u32>()
                        .ok()
                        .filter(|n| (1..=8 * 1024 * 1024).contains(n))
                        .ok_or(Invalid)?,
                );
            }
            if offset_ms >= cut {
                let row = read_row(
                    lines.next().ok_or(Invalid)?,
                    "restored",
                    offset_ms,
                    offset_ms - cut,
                    &mut restore_origin,
                )?;
                if plan.phased
                    && (row.native_clock_s - rows.last().ok_or(Invalid)?.native_clock_s).abs()
                        > 1e-8
                {
                    return Err(Invalid);
                }
                restored.push(row);
            }
        }
        if offset_ms == plan.onset_ms {
            let mut event: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            if let Some(cut) = cut.filter(|_| plan.phased) {
                let action_receipt = if cut <= offset_ms {
                    "reapplied-to-restored"
                } else {
                    "before-checkpoint"
                };
                if event.pop() != Some(action_receipt) {
                    return Err(Invalid);
                }
            }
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
    Ok(Decoded {
        step,
        observed: rows,
        restored,
        size,
    })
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
        if plan.cut.is_some() {
            return Err(SimulationError::InvalidComparison);
        }
        let native = self.inspect_native()?;
        let (step_ms, reference) = self.run_copd_branch(plan, &native, false)?;
        let (other, exacerbation) = self.run_copd_branch(plan, &native, true)?;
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
    fn run_copd_branch(
        &self,
        plan: &Course,
        native: &NativeProbeInfo,
        applied: bool,
    ) -> Result<(u32, Vec<Row>), SimulationError> {
        let p = plan.profile;
        let sex = if p.sex_model == SexModel::Male {
            "male"
        } else {
            "female"
        };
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
        decode(&raw, plan, applied, native)
    }
}

fn report_roundtrip(
    proof: Decoded,
    native: NativeProbeInfo,
    cut: u32,
) -> Result<Roundtrip, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let continuous: Vec<_> = proof
        .observed
        .into_iter()
        .filter(|r| r.offset_ms >= cut)
        .collect();
    if continuous.len() != proof.restored.len() || continuous.len() < 2 {
        return Err(Invalid);
    }
    let mut exact_clocks = true;
    let mut exact_signals = true;
    let mut max_absolute_gap = [0f64; 4];
    for (continuous, restored) in continuous.iter().zip(&proof.restored) {
        if continuous.offset_ms != restored.offset_ms {
            return Err(Invalid);
        }
        exact_clocks &= continuous.native_clock_s.to_bits() == restored.native_clock_s.to_bits();
        exact_signals &= continuous.values.map(f64::to_bits) == restored.values.map(f64::to_bits);
        for (i, (a, b)) in continuous
            .values
            .into_iter()
            .zip(restored.values)
            .enumerate()
        {
            max_absolute_gap[i] = max_absolute_gap[i].max((a - b).abs());
        }
    }
    Ok(Roundtrip {
        revision: native.revision,
        step_ms: proof.step,
        checkpoint_ms: cut,
        checkpoint_bytes: proof.size.ok_or(Invalid)?,
        continuous,
        restored: proof.restored,
        exact_clocks,
        exact_signals,
        max_absolute_gap,
    })
}

impl Pulse440 {
    pub fn run_copd_roundtrip(&self, plan: &Course) -> Result<Roundtrip, SimulationError> {
        let cut = plan.cut.ok_or(SimulationError::InvalidComparison)?;
        let native = self.inspect_native()?;
        let proof = self.copd_roundtrip_decoded(plan, &native, cut)?;
        report_roundtrip(proof, native, cut)
    }

    fn copd_roundtrip_decoded(
        &self,
        plan: &Course,
        native: &NativeProbeInfo,
        cut: u32,
    ) -> Result<Decoded, SimulationError> {
        let p = plan.profile;
        let sex = if p.sex_model == SexModel::Male {
            "male"
        } else {
            "female"
        };
        let mut probe = Command::new(&self.executable);
        probe
            .current_dir(&self.data_root)
            .arg(if plan.phased {
                "--copd-phased-roundtrip"
            } else {
                "--copd-roundtrip"
            })
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg("event")
            .arg(plan.onset_ms.to_string())
            .args(
                plan.initial
                    .into_iter()
                    .chain(plan.exacerbated)
                    .map(|x| x.to_string()),
            )
            .arg(cut.to_string())
            .args(plan.grid.iter().map(u32::to_string))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(probe, RUN_TIMEOUT, 8192)?;
        decode_native(&raw, plan, true, native, Some(cut))
    }

    pub fn run_copd_vertical(&self, plan: &Course) -> Result<VerticalProof, SimulationError> {
        if !plan.vertical {
            return Err(SimulationError::InvalidComparison);
        }
        let cut = plan.cut.ok_or(SimulationError::InvalidComparison)?;
        let native = if plan.phased {
            let study = self.inspect_study_drivers()?;
            if !study.advertises("copd-course") || !study.advertises(PHASED_DRIVER) {
                return Err(SimulationError::UnsupportedAction);
            }
            study.identity
        } else {
            self.inspect_native()?
        };
        let (step, reference) = self.run_copd_branch(plan, &native, false)?;
        let event = self.copd_roundtrip_decoded(plan, &native, cut)?;
        make_vertical(plan, native, cut, step, reference, event)
    }
}

fn make_vertical(
    plan: &Course,
    native: NativeProbeInfo,
    cut: u32,
    reference_step: u32,
    reference: Vec<Row>,
    proof: Decoded,
) -> Result<VerticalProof, SimulationError> {
    if reference_step != proof.step || !matched(&reference, &proof.observed, plan.onset_ms) {
        return Err(SimulationError::InvalidProviderOutput);
    }
    let post_event_differences = reference
        .iter()
        .zip(&proof.observed)
        .filter(|(a, b)| {
            a.offset_ms > plan.onset_ms && a.values.map(f64::to_bits) != b.values.map(f64::to_bits)
        })
        .count();
    let event = proof.observed.clone();
    let audit = report_roundtrip(proof, native, cut)?;
    Ok(VerticalProof {
        reference,
        event,
        audit,
        post_event_differences,
    })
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

    #[test]
    fn copd_roundtrip_audits_real_differences_instead_of_granting_exact_restart() {
        let doc = DOCUMENT
            .replace(SCHEMA, ROUNDTRIP_SCHEMA)
            .replace("sample\t0", "checkpoint\t2000\nsample\t0")
            + "sample\t4000\n";
        let plan = Course::parse(doc.as_bytes()).unwrap();
        assert_eq!(plan.checkpoint_ms(), Some(2000));
        assert!(
            Course::parse(
                doc.replace("checkpoint\t2000", "checkpoint\t1000")
                    .as_bytes()
            )
            .is_err()
        );
        let target = NATIVE.replace("simumonde-native-copd-course-v1","simumonde-native-copd-roundtrip-v1")
            .replace("\t20\t3\t0.1", "\t20\t4\t0.1")
            .replacen("sample-before-exacerbation\n","sample-before-exacerbation\t2000\n",1)
            .replace("complete\t2000", "checkpoint\t2000\t434989\nrestored\t2000\t2\t73\t13\t509\t2.2\nobservation\t4000\t4\t75\t13\t510\t2.3\nrestored\t4000\t4\t75.00001\t13\t510\t2.3\ncomplete\t4000");
        let ident = || NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let report = |data: &str| {
            let proof = decode_native(data.as_bytes(), &plan, true, &ident(), Some(2000))?;
            report_roundtrip(proof, ident(), 2000)
        };
        let checked = report(&target).unwrap();
        assert!(checked.exact_clocks);
        assert!(!checked.exact_signals);
        assert_eq!(checked.max_absolute_gap, [75.00001 - 75.0, 0.0, 0.0, 0.0]);
        assert!(
            report(&target.replace("75.00001", "75"))
                .unwrap()
                .exact_signals
        );
        assert!(
            !report(
                &target
                    .replace("restored\t2000\t2", "restored\t2000\t3")
                    .replace("restored\t4000\t4", "restored\t4000\t5")
            )
            .unwrap()
            .exact_clocks
        );
        for bad in [
            target.replace("checkpoint\t2000\t434989", "checkpoint\t2000\t0"),
            target.replace("restored\t4000\t4", "restored\t4000\t4.1"),
            target.replace("restored\t2000\t2\t73\t13\t509\t2.2\n", ""),
        ] {
            assert!(report(&bad).is_err());
        }
    }

    #[test]
    fn copd_phased_decoder_binds_before_at_after_and_event_receipts() {
        let ident = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let request = DOCUMENT
            .replace(SCHEMA, PHASED_SCHEMA)
            .replace("sample\t0", "checkpoint\t1000\nsample\t0\nsample\t500")
            + "sample\t3000\n";
        let plan = Course::parse(request.as_bytes()).unwrap();
        assert_eq!(plan.checkpoint_phase(), Some("at-event-before-action"));
        for (t, phase) in [
            (500, "before-event"),
            (1000, "at-event-before-action"),
            (2000, "after-event"),
        ] {
            let r = request.replace("checkpoint\t1000", &format!("checkpoint\t{t}"));
            assert_eq!(
                Course::parse(r.as_bytes()).unwrap().checkpoint_phase(),
                Some(phase)
            );
        }
        for at in [0, 100, 3000] {
            let bad = request.replace("checkpoint\t1000", &format!("checkpoint\t{at}"));
            assert!(Course::parse(bad.as_bytes()).is_err());
        }
        let trace = NATIVE
            .replace("simumonde-native-copd-course-v1","simumonde-native-copd-phased-roundtrip-v1")
            .replace("\t20\t3\t0.1", "\t20\t5\t0.1")
            .replacen("sample-before-exacerbation\n", "sample-before-exacerbation\t1000\tat-event-before-action\n", 1)
            .replace("observation\t1000", "observation\t500\t0.5\t72\t12\t500\t2\nobservation\t1000")
            .replace("event\t1000\tapplied\n", "checkpoint\t1000\t423456\nrestored\t1000\t1\t72\t12\t500\t2\nevent\t1000\tapplied\treapplied-to-restored\n")
            .replace("complete\t2000", "restored\t2000\t2\t73\t13\t509\t2.2\nobservation\t3000\t3\t75\t13\t512\t2.3\nrestored\t3000\t3\t74\t13\t512\t2.3\ncomplete\t3000");
        let verify =
            |native: &str| decode_native(native.as_bytes(), &plan, true, &ident, Some(1000));
        assert_eq!(verify(&trace).unwrap().restored.len(), 3);
        for bad in [
            trace.replace("at-event-before-action", "after-event"),
            trace.replace("reapplied-to-restored", "before-checkpoint"),
            trace.replace("restored\t1000\t1\t", "restored\t1000\t1.0001\t"),
            trace.replace("checkpoint\t1000\t423456\nrestored\t1000\t1\t72\t12\t500\t2\nevent\t1000\tapplied\treapplied-to-restored\n",
                 "event\t1000\tapplied\treapplied-to-restored\ncheckpoint\t1000\t423456\nrestored\t1000\t1\t72\t12\t500\t2\n"),
        ] {
            assert!(verify(&bad).is_err());
        }
    }
}
