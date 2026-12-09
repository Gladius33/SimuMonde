//! Two distinct vendor actions tested independently on the same fictional
//! COPD event. This cannot choose a treatment or accept care settings.
use std::{
    fmt::Write as _,
    fs,
    io::Read as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{
    NativeProbeInfo, Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationProvider,
    airway_transition::{ALTERNATE_SUPPORT, SHOWCASE_SUPPORT, VIRTUAL_SUPPORT},
    copd_course::{self, BOUNDARY, Course, Row},
    run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError},
};

pub const SCHEMA: &str = "simumonde-synthetic-copd-support-v1";
pub const WINDOW_SCHEMA: &str = "simumonde-synthetic-copd-support-window-v1";
pub const WINDOW_DRIVER: &str = "copd-support-window";
pub const WINDOW_PRESETS: [&str; 3] = [REFERENCE, VIRTUAL_SUPPORT, ALTERNATE_SUPPORT];
pub const REFERENCE: &str = "no-support";
pub const PRESETS: [&str; 3] = [REFERENCE, VIRTUAL_SUPPORT, SHOWCASE_SUPPORT];

pub struct Plan {
    course: Course,
    onset_ms: u32,
    withdrawal_ms: Option<u32>,
}

impl Plan {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let doc = std::str::from_utf8(bytes)
            .ok()
            .filter(|x| x.is_ascii())
            .ok_or(BadEncoding)?;
        let mut lines = doc.splitn(6, '\n');
        let window = match lines.next() {
            Some(SCHEMA) => false,
            Some(WINDOW_SCHEMA) => true,
            _ => return Err(BadSchema),
        };
        let profile = lines.next().ok_or(BadSchema)?;
        let initial = lines.next().ok_or(BadSchema)?;
        let event = lines.next().ok_or(BadSchema)?;
        let interval = lines.next().ok_or(BadSchema)?;
        let mut fields = interval.split('\t');
        if fields.next() != Some(if window { "support-window" } else { "support" }) {
            return Err(BadSchema);
        }
        let onset_ms = fields
            .next()
            .and_then(copd_course::time_ms)
            .ok_or(BadSchema)?;
        let withdrawal_ms = if window {
            Some(
                fields
                    .next()
                    .and_then(copd_course::time_ms)
                    .ok_or(BadSchema)?,
            )
        } else {
            None
        };
        if fields.next().is_some() {
            return Err(BadSchema);
        }
        let tail = lines.next().ok_or(BadSchema)?;
        let course = Course::parse(
            format!(
                "{}\n{profile}\n{initial}\n{event}\n{tail}",
                copd_course::SCHEMA
            )
            .as_bytes(),
        )?;
        if onset_ms <= course.onset_ms()
            || !course.grid.contains(&onset_ms)
            || course.grid.last() == Some(&onset_ms)
            || withdrawal_ms.is_some_and(|off| {
                off <= onset_ms || !course.grid.contains(&off) || course.grid.last() == Some(&off)
            })
        {
            return Err(BadValue);
        }
        Ok(Self {
            course,
            onset_ms,
            withdrawal_ms,
        })
    }

    pub(crate) const fn synthetic_profile(&self) -> crate::SyntheticProfile {
        self.course.profile
    }

    pub const fn support_ms(&self) -> u32 {
        self.onset_ms
    }

    pub const fn withdrawal_ms(&self) -> Option<u32> {
        self.withdrawal_ms
    }

    pub const fn exacerbation_ms(&self) -> u32 {
        self.course.onset_ms()
    }
}

#[derive(Debug)]
pub struct SupportedRow {
    pub physiology: Row,
    pub oxygen_saturation_fraction: f64,
    pub modeled_selection: Option<&'static str>,
}

#[derive(Debug)]
pub struct Arm {
    pub preset: &'static str,
    pub witness: &'static str,
    pub rows: Vec<SupportedRow>,
}

#[derive(Debug)]
pub struct Study {
    pub revision: String,
    pub step_ms: u32,
    pub arms: [Arm; 3],
}

/// Only these fixed labels leave the worker boundary. Neither solver stderr
/// nor a partially completed trajectory is exposed after an error.
#[derive(Debug)]
pub enum WindowFailure {
    Native(SimulationError),
    UnmatchedBaseline,
    InvalidParallelRoots,
}

impl From<SimulationError> for WindowFailure {
    fn from(error: SimulationError) -> Self {
        Self::Native(error)
    }
}

impl WindowFailure {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Native(SimulationError::Timeout) => "native-window-deadline",
            Self::Native(SimulationError::InvalidProviderOutput) => "native-window-invalid-output",
            Self::Native(
                SimulationError::UnsupportedAction | SimulationError::ProviderUnavailable,
            ) => "native-window-unavailable",
            Self::UnmatchedBaseline => "native-window-unmatched-baseline",
            Self::InvalidParallelRoots => "native-window-parallel-roots",
            Self::Native(_) => "native-failure",
        }
    }

    fn legacy(self) -> SimulationError {
        match self {
            Self::Native(error) => error,
            Self::UnmatchedBaseline => SimulationError::InvalidProviderOutput,
            Self::InvalidParallelRoots => SimulationError::ProviderUnavailable,
        }
    }
}

fn decode(
    raw: &[u8],
    plan: &Plan,
    preset: &'static str,
    native: &NativeProbeInfo,
) -> Result<(u32, Arm), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let input = std::str::from_utf8(raw)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Invalid)?;
    let mut lines = input.split('\n');
    let mut header = lines.next().ok_or(Invalid)?.split('\t');
    let expected_schema = if plan.withdrawal_ms.is_some() {
        "simumonde-native-copd-support-window-v1"
    } else {
        "simumonde-native-copd-support-v1"
    };
    if header.next() != Some(expected_schema) || header.next_back() != Some(preset) {
        return Err(Invalid);
    }
    if let Some(off) = plan.withdrawal_ms
        && header.next_back().and_then(|v| v.parse().ok()) != Some(off)
    {
        return Err(Invalid);
    }
    if header.next_back().and_then(|v| v.parse().ok()) != Some(plan.onset_ms) {
        return Err(Invalid);
    }
    let mut course_trace = format!(
        "simumonde-native-copd-course-v1\t{}\n",
        header.collect::<Vec<_>>().join("\t")
    );
    let mut oxygen = Vec::new();
    let mut selections = Vec::new();
    for &offset in &plan.course.grid {
        writeln!(course_trace, "{}", lines.next().ok_or(Invalid)?).unwrap();
        let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
        let ["oxygen", time, value] = row.as_slice() else {
            return Err(Invalid);
        };
        if time.parse::<u32>() != Ok(offset) {
            return Err(Invalid);
        }
        oxygen.push(
            value
                .parse::<f64>()
                .ok()
                .filter(|v| (0.0..=1.0).contains(v))
                .ok_or(Invalid)?,
        );
        let selection = if let Some(off) = plan.withdrawal_ms {
            let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            let ["selection", time, mode] = row.as_slice() else {
                return Err(Invalid);
            };
            let expected = if offset > plan.onset_ms && offset <= off {
                preset
            } else {
                REFERENCE
            };
            if time.parse::<u32>() != Ok(offset) || *mode != expected {
                return Err(Invalid);
            }
            Some(expected)
        } else {
            None
        };
        selections.push(selection);
        if offset == plan.onset_ms {
            let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            let ["support", time, id] = row.as_slice() else {
                return Err(Invalid);
            };
            if time.parse::<u32>() != Ok(offset) || *id != preset {
                return Err(Invalid);
            }
        }
        if plan.withdrawal_ms == Some(offset) {
            let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
            let ["withdraw", time, id] = row.as_slice() else {
                return Err(Invalid);
            };
            if time.parse::<u32>() != Ok(offset) || *id != preset {
                return Err(Invalid);
            }
        }
        if offset == plan.course.onset_ms() {
            writeln!(course_trace, "{}", lines.next().ok_or(Invalid)?).unwrap();
        }
    }
    let row: Vec<_> = lines.next().ok_or(Invalid)?.split('\t').collect();
    let ["complete", end, BOUNDARY, proof] = row.as_slice() else {
        return Err(Invalid);
    };
    let witness = match (plan.withdrawal_ms, preset) {
        (Some(_), REFERENCE) => "no-support-window",
        (Some(_), VIRTUAL_SUPPORT | ALTERNATE_SUPPORT) => "selection-observed-start-and-withdrawal",
        (None, REFERENCE) => "no-support",
        (None, VIRTUAL_SUPPORT) => "oxygen-action-accepted",
        (None, SHOWCASE_SUPPORT) => "inhaler-observed",
        _ => return Err(Invalid),
    };
    if lines.next().is_some() || *proof != witness {
        return Err(Invalid);
    }
    writeln!(course_trace, "complete\t{end}\t{BOUNDARY}").unwrap();
    let (step, rows) = copd_course::decode(course_trace.as_bytes(), &plan.course, true, native)?;
    if rows.len() != oxygen.len() {
        return Err(Invalid);
    }
    Ok((
        step,
        Arm {
            preset,
            witness,
            rows: rows
                .into_iter()
                .zip(oxygen)
                .zip(selections)
                .map(
                    |((physiology, oxygen_saturation_fraction), modeled_selection)| SupportedRow {
                        physiology,
                        oxygen_saturation_fraction,
                        modeled_selection,
                    },
                )
                .collect(),
        },
    ))
}

fn matches_reference(reference: &Arm, other: &Arm, end: u32) -> bool {
    reference.rows.len() == other.rows.len()
        && reference.rows.iter().zip(&other.rows).all(|(a, b)| {
            a.physiology.offset_ms == b.physiology.offset_ms
                && a.physiology.native_clock_s.to_bits() == b.physiology.native_clock_s.to_bits()
                && (a.physiology.offset_ms > end
                    || (a.physiology.values.map(f64::to_bits)
                        == b.physiology.values.map(f64::to_bits)
                        && a.oxygen_saturation_fraction.to_bits()
                            == b.oxygen_saturation_fraction.to_bits()))
        })
}

fn run_arm(
    executable: &Path,
    root: &Path,
    plan: &Plan,
    preset: &'static str,
    native: &NativeProbeInfo,
    limit: Duration,
) -> Result<(u32, Arm), SimulationError> {
    let profile = plan.course.profile;
    let sex = if profile.sex_model == SexModel::Male {
        "male"
    } else {
        "female"
    };
    let (initial, event) = plan.course.shapes();
    let mut probe = Command::new(executable);
    probe
        .current_dir(root)
        .arg(if plan.withdrawal_ms.is_some() {
            "--copd-support-window"
        } else {
            "--copd-support"
        })
        .arg(root)
        .arg(sex)
        .arg(profile.age_years.to_string())
        .arg(profile.height_m.to_string())
        .arg(profile.weight_kg.to_string())
        .arg("event")
        .arg(plan.course.onset_ms().to_string())
        .args(initial.into_iter().chain(event).map(|x| x.to_string()))
        .arg(plan.onset_ms.to_string())
        .args(plan.withdrawal_ms.map(|x| x.to_string()))
        .arg(preset)
        .args(plan.course.grid.iter().map(u32::to_string))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("LC_ALL", "C");
    let raw = run_bounded_with_cap(probe, limit, 8192)?;
    decode(&raw, plan, preset, native)
}

fn finish_study(
    plan: &Plan,
    native: NativeProbeInfo,
    [
        (step_ms, reference),
        (oxygen_step, oxygen),
        (vendor_step, vendor),
    ]: [(u32, Arm); 3],
) -> Result<Study, WindowFailure> {
    if step_ms != oxygen_step
        || step_ms != vendor_step
        || !matches_reference(&reference, &oxygen, plan.onset_ms)
        || !matches_reference(&reference, &vendor, plan.onset_ms)
    {
        return Err(WindowFailure::UnmatchedBaseline);
    }
    Ok(Study {
        revision: native.revision,
        step_ms,
        arms: [reference, oxygen, vendor],
    })
}

// Python's operator wrapper verifies every asset against a pinned manifest,
// before and after the batch. This extra guard refuses aliased/nested roots or
// conflicting manifests before any native process can use those roots.
fn distinct_roots(roots: &[PathBuf; 3]) -> bool {
    (1..roots.len()).all(|i| {
        (0..i).all(|j| !roots[i].starts_with(&roots[j]) && !roots[j].starts_with(&roots[i]))
    })
}

fn manifest(root: &Path) -> Result<Vec<u8>, WindowFailure> {
    const LIMIT: u64 = 2 * 1024 * 1024;
    let path = root.join("technical-data-manifest.json");
    let fail = |_| WindowFailure::InvalidParallelRoots;
    let stat = fs::symlink_metadata(&path).map_err(fail)?;
    if !stat.file_type().is_file() || stat.len() == 0 || stat.len() > LIMIT {
        return Err(WindowFailure::InvalidParallelRoots);
    }
    let mut raw = Vec::new();
    fs::File::open(path)
        .map_err(fail)?
        .take(LIMIT + 1)
        .read_to_end(&mut raw)
        .map_err(fail)?;
    if raw.len() as u64 != stat.len() {
        return Err(WindowFailure::InvalidParallelRoots);
    }
    Ok(raw)
}

fn remaining(deadline: Instant) -> Result<Duration, WindowFailure> {
    let time = deadline.saturating_duration_since(Instant::now());
    if time.is_zero() {
        return Err(SimulationError::Timeout.into());
    }
    Ok(time)
}

fn joined_arms<T: Send>(
    deadline: Instant,
    run: impl Fn(usize, Duration) -> Result<T, WindowFailure> + Sync,
) -> Result<[T; 3], WindowFailure> {
    remaining(deadline)?;
    thread::scope(|scope| {
        let run = &run;
        let mut handles = Vec::with_capacity(3);
        for i in 0..3 {
            let worker = thread::Builder::new()
                .spawn_scoped(scope, move || run(i, remaining(deadline)?))
                .map_err(|_| SimulationError::ProviderUnavailable)?;
            handles.push(worker);
        }
        // Always join all three bounded workers before selecting the first
        // error in canonical arm order. Never publish a partial result.
        let mut output = handles
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .map_err(|_| WindowFailure::from(SimulationError::ProviderUnavailable))?
            })
            .collect::<Vec<_>>()
            .into_iter();
        let a = output
            .next()
            .ok_or(SimulationError::ProviderUnavailable)??;
        let b = output
            .next()
            .ok_or(SimulationError::ProviderUnavailable)??;
        let c = output
            .next()
            .ok_or(SimulationError::ProviderUnavailable)??;
        remaining(deadline)?;
        Ok([a, b, c])
    })
}

impl Pulse440 {
    pub fn run_copd_support(&self, plan: &Plan) -> Result<Study, SimulationError> {
        self.run_copd_support_classified(plan)
            .map_err(WindowFailure::legacy)
    }

    pub fn run_copd_support_classified(&self, plan: &Plan) -> Result<Study, WindowFailure> {
        let native = if plan.withdrawal_ms.is_some() {
            let study = self.inspect_study_drivers()?;
            if !study.advertises(WINDOW_DRIVER) {
                return Err(SimulationError::UnsupportedAction.into());
            }
            study.identity
        } else {
            let native = self.inspect_native()?;
            self.check_upstream_showcase(&native.revision)?;
            native
        };
        let execute = |preset| {
            run_arm(
                &self.executable,
                &self.data_root,
                plan,
                preset,
                &native,
                RUN_TIMEOUT,
            )
        };
        let reference = execute(REFERENCE)?;
        let oxygen = execute(VIRTUAL_SUPPORT)?;
        let other = execute(if plan.withdrawal_ms.is_some() {
            ALTERNATE_SUPPORT
        } else {
            SHOWCASE_SUPPORT
        })?;
        finish_study(plan, native, [reference, oxygen, other])
    }

    /// Explicit operator experiment requiring three distinct preverified
    /// technical copies. The serial and ordinary request routes never call it.
    pub fn run_copd_support_parallel(
        executable: &Path,
        roots: [&Path; 3],
        plan: &Plan,
    ) -> Result<Study, WindowFailure> {
        if !cfg!(target_os = "linux") || plan.withdrawal_ms.is_none() {
            return Err(SimulationError::UnsupportedAction.into());
        }
        let deadline = Instant::now() + RUN_TIMEOUT;
        let [a, b, c] = roots;
        let [a, b, c] = [
            Self::from_local_install(executable, a)?,
            Self::from_local_install(executable, b)?,
            Self::from_local_install(executable, c)?,
        ];
        let roots = [a.data_root.clone(), b.data_root, c.data_root];
        if !distinct_roots(&roots) {
            return Err(WindowFailure::InvalidParallelRoots);
        }
        let first = manifest(&roots[0])?;
        if manifest(&roots[1])? != first || manifest(&roots[2])? != first {
            return Err(WindowFailure::InvalidParallelRoots);
        }
        let study = a.inspect_study_drivers()?;
        let executable = a.executable;
        if !study.advertises(WINDOW_DRIVER) {
            return Err(SimulationError::UnsupportedAction.into());
        }
        let identity = study.identity;
        let arms = joined_arms(deadline, |i, limit| {
            run_arm(
                &executable,
                &roots[i],
                plan,
                WINDOW_PRESETS[i],
                &identity,
                limit,
            )
            .map_err(WindowFailure::from)
        })?;
        finish_study(plan, identity, arms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copd_window_failure_classes_do_not_echo_native_data() {
        for (error, code) in [
            (SimulationError::Timeout, "native-window-deadline"),
            (
                SimulationError::InvalidProviderOutput,
                "native-window-invalid-output",
            ),
            (
                SimulationError::ProviderUnavailable,
                "native-window-unavailable",
            ),
            (
                SimulationError::UnsupportedAction,
                "native-window-unavailable",
            ),
            (SimulationError::UnexpectedProvider, "native-failure"),
        ] {
            assert_eq!(WindowFailure::from(error).code(), code);
        }
        assert_eq!(
            WindowFailure::UnmatchedBaseline.code(),
            "native-window-unmatched-baseline"
        );
    }
    #[test]
    fn copd_parallel_workers_join_in_canonical_order_and_reject_expired_budget() {
        use std::sync::atomic::{AtomicU8, Ordering};
        let started = AtomicU8::new(0);
        let execution = |i, _| {
            started.fetch_add(1, Ordering::SeqCst);
            Ok(i)
        };
        assert!(matches!(
            joined_arms(Instant::now(), execution),
            Err(WindowFailure::Native(SimulationError::Timeout))
        ));
        assert_eq!(started.load(Ordering::SeqCst), 0);
        assert_eq!(
            joined_arms(Instant::now() + Duration::from_secs(5), execution).unwrap(),
            [0, 1, 2]
        );
        assert_eq!(started.load(Ordering::SeqCst), 3);
        let failed = |i, _| {
            started.fetch_add(1, Ordering::SeqCst);
            if i == 1 {
                Err(WindowFailure::UnmatchedBaseline)
            } else {
                Ok(i)
            }
        };
        assert!(matches!(
            joined_arms(Instant::now() + Duration::from_secs(5), failed),
            Err(WindowFailure::UnmatchedBaseline)
        ));
        assert_eq!(started.load(Ordering::SeqCst), 6);
    }

    #[test]
    fn copd_parallel_technical_roots_refuse_aliases_and_nested_directories() {
        let paths = |a, b, c| [PathBuf::from(a), PathBuf::from(b), PathBuf::from(c)];
        assert!(distinct_roots(&paths("data/a", "data/b", "data/c")));
        assert!(!distinct_roots(&paths("data/a", "data/a", "data/c")));
        assert!(!distinct_roots(&paths("data/a", "data/a/inside", "data/c")));
        assert!(!distinct_roots(&paths("data/a/inside", "data/b", "data/a")));
    }

    const DOC: &str = "simumonde-synthetic-copd-support-v1\nprofile\tfemale\t43\t1.68\t65\ninitial-shape\t0.1\t0.08\t0.06\nexacerbation\t1000\t0.35\t0.22\t0.18\nsupport\t2000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t3000\n";
    const NATIVE: &str = "simumonde-native-copd-support-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tevent\t1000\t20\t4\t0.1\t0.08\t0.06\t0.35\t0.22\t0.18\tsample-before-exacerbation\t2000\tpulse-default-virtual-support-v1\nobservation\t0\t0\t72\t12\t500\t2\noxygen\t0\t0.97\nobservation\t1000\t1\t72\t12\t500\t2\noxygen\t1000\t0.97\nevent\t1000\tapplied\nobservation\t2000\t2\t73\t13\t509\t2.2\noxygen\t2000\t0.96\nsupport\t2000\tpulse-default-virtual-support-v1\nobservation\t3000\t3\t74\t13\t502\t2.3\noxygen\t3000\t0.98\ncomplete\t3000\tsample-before-exacerbation\toxygen-action-accepted\n";

    #[test]
    fn copd_support_pairs_distinct_confirmed_actions_and_rejects_bad_oxygen_or_prefix() {
        let native = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let plan = Plan::parse(DOC.as_bytes()).unwrap();
        let parse = |raw: &str| decode(raw.as_bytes(), &plan, VIRTUAL_SUPPORT, &native);
        let (_, trial) = parse(NATIVE).unwrap();
        assert_eq!(trial.rows[3].oxygen_saturation_fraction, 0.98);
        let (_, changed) = parse(&NATIVE.replace("1000\t0.97", "1000\t0.96")).unwrap();
        assert!(!matches_reference(&trial, &changed, 2000));
        for bad in [
            NATIVE.replace("3000\t0.98", "3000\tNaN"),
            NATIVE.replace("2000\t0.96", "2000\t1.1"),
            NATIVE.replace("oxygen-action-accepted", "inhaler-observed"),
            NATIVE.replace("support\t2000", "support\t1000"),
        ] {
            assert!(parse(&bad).is_err());
        }
        assert!(Plan::parse(DOC.replace("support\t2000", "support\t3000").as_bytes()).is_err());
    }

    #[test]
    fn copd_support_window_requires_selection_on_each_sample_and_then_withdrawal() {
        let doc = DOC
            .replace(SCHEMA, WINDOW_SCHEMA)
            .replace("support\t2000\n", "support-window\t2000\t4000\n")
            + "sample\t4000\nsample\t5000\n";
        let plan = Plan::parse(doc.as_bytes()).unwrap();
        assert_eq!(plan.withdrawal_ms(), Some(4000));
        for candidate in [2000, 2500, 5000] {
            assert!(
                Plan::parse(
                    doc.replace("2000\t4000", &format!("2000\t{candidate}"))
                        .as_bytes()
                )
                .is_err()
            );
        }
        let info = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "test",
        };
        let build = |preset| {
            let mut trace = format!(
                "simumonde-native-copd-support-window-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tevent\t1000\t20\t6\t0.1\t0.08\t0.06\t0.35\t0.22\t0.18\tsample-before-exacerbation\t2000\t4000\t{preset}\n"
            );
            for t in (0..=5000).step_by(1000) {
                let mode = if (3000..=4000).contains(&t) {
                    preset
                } else {
                    REFERENCE
                };
                writeln!(trace, "observation\t{t}\t{}\t72\t12\t500\t2\noxygen\t{t}\t0.9\nselection\t{t}\t{mode}", t/1000).unwrap();
                match t {
                    1000 => trace.push_str("event\t1000\tapplied\n"),
                    2000 => writeln!(trace, "support\t2000\t{preset}").unwrap(),
                    4000 => writeln!(trace, "withdraw\t4000\t{preset}").unwrap(),
                    _ => {}
                }
            }
            writeln!(
                trace,
                "complete\t5000\t{BOUNDARY}\t{}",
                if preset == REFERENCE {
                    "no-support-window"
                } else {
                    "selection-observed-start-and-withdrawal"
                }
            )
            .unwrap();
            trace
        };
        let alt = build(ALTERNATE_SUPPORT);
        let parse = |raw: &str| decode(raw.as_bytes(), &plan, ALTERNATE_SUPPORT, &info);
        assert!(parse(&alt).is_ok());
        let (_, control) = decode(build(REFERENCE).as_bytes(), &plan, REFERENCE, &info).unwrap();
        assert!(matches_reference(&control, &parse(&alt).unwrap().1, 2000));
        for bad in [
            alt.replace(
                "selection\t5000\tno-support",
                &format!("selection\t5000\t{ALTERNATE_SUPPORT}"),
            ),
            alt.replace("selection\t3000", "selection\t2000"),
            alt.replace("withdraw\t4000", "withdraw\t3000"),
            alt.replace("oxygen\t5000\t0.9", "oxygen\t5000\t1.2"),
        ] {
            assert!(parse(&bad).is_err());
        }
    }
}
