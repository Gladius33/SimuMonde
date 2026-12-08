//! Two independent fictional profiles, both evaluated at both authored
//! exercise controls. This is not a dosage, disease or treatment API.
use crate::{
    SimulationError,
    exercise_course::{Course, MODEL_SCHEMA, Trace},
    scenario::ScenarioError,
};

use std::fmt::Write as _;

pub const SCHEMA: &str = "simumonde-fictional-exercise-panel-v1";
pub const MAX_DOCUMENT: usize = 2048;

pub enum Provider {
    Pulse,
    BioGears,
}

impl Provider {
    pub fn id(&self) -> &'static str {
        match self {
            Self::Pulse => "pulse-4.4.0",
            Self::BioGears => "biogears-8.2.0",
        }
    }
}

pub struct Subject<'a> {
    pub label: &'a str,
    pub courses: [Course; 2],
}

pub struct Panel<'a> {
    pub provider: Provider,
    pub subjects: [Subject<'a>; 2],
    pub sample_count: usize,
}

fn subject(row: &str) -> Option<(&str, &str)> {
    let (label, profile) = row.strip_prefix("subject\t")?.split_once('\t')?;
    if !(1..=24).contains(&label.len())
        || !label.as_bytes()[0].is_ascii_lowercase()
        || !label.as_bytes().last()?.is_ascii_alphanumeric()
        || !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    Some((label, profile))
}

fn level(row: &str) -> Option<(&str, f64)> {
    let value = row.strip_prefix("level\t")?;
    let parsed = value.parse::<f64>().ok()?;
    if !(0.0 < parsed && parsed <= 0.3) {
        return None;
    }
    Some((value, parsed))
}

impl<'a> Panel<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if raw.len() > MAX_DOCUMENT {
            return Err(TooLarge);
        }
        let body = std::str::from_utf8(raw)
            .ok()
            .filter(|s| {
                s.is_ascii()
                    && !s
                        .bytes()
                        .any(|b| b.is_ascii_control() && !matches!(b, b'\t' | b'\n'))
            })
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?;
        let mut rows = body.split('\n');
        if rows.next() != Some(SCHEMA) {
            return Err(BadSchema);
        }
        let provider = match rows.next() {
            Some("engine\tpulse-4.4.0") => Provider::Pulse,
            Some("engine\tbiogears-8.2.0") => Provider::BioGears,
            _ => return Err(BadValue),
        };
        let left = subject(rows.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        let right = subject(rows.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        if left.0 == right.0 {
            return Err(BadValue);
        }
        let span = rows
            .next()
            .and_then(|row| row.strip_prefix("window-ms\t"))
            .ok_or(BadSchema)?;
        let (start, stop) = span.split_once('\t').ok_or(BadSchema)?;
        let low = level(rows.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        let high = level(rows.next().ok_or(BadSchema)?).ok_or(BadValue)?;
        if low.1 >= high.1 {
            return Err(BadValue);
        }
        let mut samples = String::new();
        let mut sample_count = 0;
        for row in rows {
            let time = row.strip_prefix("sample-ms\t").ok_or(BadSchema)?;
            sample_count += 1;
            if sample_count > 16 {
                return Err(BadValue);
            }
            samples.push_str("sample\t");
            samples.push_str(time);
            samples.push('\n');
        }
        let convert = |(label, profile)| {
            let build = |strength| {
                Course::parse(
                    format!(
                        "{MODEL_SCHEMA}\nprofile\t{profile}\nexercise\t{start}\t{stop}\t{strength}\n{samples}"
                    )
                    .as_bytes(),
                )
            };
            Ok::<_, ScenarioError>(Subject {
                label,
                courses: [build(low.0)?, build(high.0)?],
            })
        };
        Ok(Self {
            provider,
            subjects: [convert(left)?, convert(right)?],
            sample_count,
        })
    }
}

/// Consume four already validated native time series. A repeat of each
/// subject's independent control must match exactly before any result
/// crosses the caller boundary; no pairing is allowed across subjects.
pub fn run(
    plan: &Panel<'_>,
    mut execute: impl FnMut(&Course) -> Result<Trace, SimulationError>,
) -> Result<String, SimulationError> {
    let mut branches = Vec::with_capacity(2);
    for subject in &plan.subjects {
        branches.push(evaluate_subject(subject, plan.sample_count, &mut execute)?);
    }
    render(plan, &branches)
}

/// Run exactly two independent subject workers and commit no output unless
/// both complete. Each worker still runs both reference/case pairs; checks
/// and output order are shared with the serial path.
pub fn run_two_workers(
    plan: &Panel<'_>,
    left: impl FnMut(&Course) -> Result<Trace, SimulationError> + Send,
    right: impl FnMut(&Course) -> Result<Trace, SimulationError> + Send,
) -> Result<String, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let [a, b] = &plan.subjects;
    let samples = plan.sample_count;
    let traces = std::thread::scope(|scope| {
        let first = std::thread::Builder::new()
            .spawn_scoped(scope, move || evaluate_subject(a, samples, left))
            .map_err(|_| Invalid)?;
        let second = std::thread::Builder::new()
            .spawn_scoped(scope, move || evaluate_subject(b, samples, right));
        let one = first.join().map_err(|_| Invalid);
        let two = second.map_err(|_| Invalid)?.join().map_err(|_| Invalid);
        Ok::<_, SimulationError>([one??, two??])
    })?;
    render(plan, &traces)
}

/// Run four independently installed course workers and retain the same
/// matched-control and canonical output contract as the sequential panel.
pub fn run_four_workers<F>(plan: &Panel<'_>, workers: [F; 4]) -> Result<String, SimulationError>
where
    F: FnOnce(&Course) -> Result<Trace, SimulationError> + Send,
{
    use SimulationError::InvalidProviderOutput as Invalid;
    let [a, b] = &plan.subjects;
    let courses = [&a.courses[0], &a.courses[1], &b.courses[0], &b.courses[1]];
    let [a_low, a_high, b_low, b_high] = std::thread::scope(|scope| {
        let launched = courses
            .into_iter()
            .zip(workers)
            .map(|(course, work)| {
                std::thread::Builder::new().spawn_scoped(scope, move || work(course))
            })
            .collect::<Vec<_>>();
        let finished = launched
            .into_iter()
            .map(|one| one.map_err(|_| Invalid)?.join().map_err(|_| Invalid)?)
            .collect::<Vec<_>>();
        let traces = finished.into_iter().collect::<Result<Vec<_>, _>>()?;
        <[Trace; 4]>::try_from(traces).map_err(|_| Invalid)
    })?;
    render(
        plan,
        &[
            validated_pair(a_low, a_high, plan.sample_count)?,
            validated_pair(b_low, b_high, plan.sample_count)?,
        ],
    )
}

fn evaluate_subject(
    subject: &Subject<'_>,
    sample_count: usize,
    mut execute: impl FnMut(&Course) -> Result<Trace, SimulationError>,
) -> Result<(Trace, Trace), SimulationError> {
    let low = execute(&subject.courses[0])?;
    let high = execute(&subject.courses[1])?;
    validated_pair(low, high, sample_count)
}

fn validated_pair(
    low: Trace,
    high: Trace,
    sample_count: usize,
) -> Result<(Trace, Trace), SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    if low.revision != high.revision
        || low.native_step_ms != high.native_step_ms
        || [
            &low.reference,
            &low.exercise,
            &high.reference,
            &high.exercise,
        ]
        .iter()
        .any(|rows| rows.len() != sample_count)
        || low.reference.iter().zip(&high.reference).any(|(a, b)| {
            a.offset_ms != b.offset_ms
                || a.native_clock_s.to_bits() != b.native_clock_s.to_bits()
                || a.values.map(f64::to_bits) != b.values.map(f64::to_bits)
        })
    {
        return Err(Invalid);
    }
    // Existing native readers verify every branch on the same requested
    // grid, independent of the model's absolute clock origin.
    if low
        .reference
        .iter()
        .zip(&low.exercise)
        .zip(&high.exercise)
        .any(|((base, low), high)| {
            base.offset_ms != low.offset_ms || base.offset_ms != high.offset_ms
        })
    {
        return Err(Invalid);
    }
    Ok((low, high))
}

fn render(plan: &Panel<'_>, traces: &[(Trace, Trace)]) -> Result<String, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    if traces.len() != plan.subjects.len() {
        return Err(Invalid);
    }
    let first = &traces[0].0;
    let second = &traces[1].0;
    if first.revision != second.revision || first.native_step_ms != second.native_step_ms {
        return Err(Invalid);
    }
    let mut out = format!(
        "simumonde-fictional-exercise-panel-result-v1\t{}\t{}\t{}\tboundary-observed-before-control\n",
        plan.provider.id(),
        first.revision,
        first.native_step_ms
    );
    let (start, stop, low) = plan.subjects[0].courses[0].command();
    let (_, _, high) = plan.subjects[0].courses[1].command();
    writeln!(out, "controls\t{start}\t{stop}\t{low}\t{high}").map_err(|_| Invalid)?;
    out.push_str(concat!(
        "columns\toffset-ms\tclock-s\t",
        "reference-hr:1/min\treference-rr:1/min\treference-map:mmHg\t",
        "low-hr:1/min\tlow-rr:1/min\tlow-map:mmHg\t",
        "high-hr:1/min\thigh-rr:1/min\thigh-map:mmHg\t",
        "low-delta-hr:1/min\tlow-delta-rr:1/min\tlow-delta-map:mmHg\t",
        "high-delta-hr:1/min\thigh-delta-rr:1/min\thigh-delta-map:mmHg\n"
    ));
    for (subject, (low, high)) in plan.subjects.iter().zip(traces) {
        writeln!(out, "case\t{}", subject.label).map_err(|_| Invalid)?;
        for ((base, low), high) in low.reference.iter().zip(&low.exercise).zip(&high.exercise) {
            write!(out, "sample\t{}\t{}", base.offset_ms, base.native_clock_s)
                .map_err(|_| Invalid)?;
            for v in [base.values, low.values, high.values] {
                for value in v {
                    write!(out, "\t{value}").map_err(|_| Invalid)?;
                }
            }
            for arm in [low, high] {
                for (value, reference) in arm.values.iter().zip(base.values) {
                    write!(out, "\t{}", value - reference).map_err(|_| Invalid)?;
                }
            }
            out.push('\n');
        }
    }
    writeln!(
        out,
        "complete\t2\t{}\twithin-profile-only-no-clinical-inference",
        plan.sample_count
    )
    .map_err(|_| Invalid)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(crate) const REQUEST: &str = concat!(
        "simumonde-fictional-exercise-panel-v1\n",
        "engine\tpulse-4.4.0\n",
        "subject\tplum\tmale\t37\t1.81\t78\n",
        "subject\tlavender\tfemale\t48\t1.68\t65\n",
        "window-ms\t1000\t5000\nlevel\t0.09\nlevel\t0.25\n",
        "sample-ms\t0\nsample-ms\t1000\nsample-ms\t4000\nsample-ms\t5000\nsample-ms\t10000\n",
    );

    #[test]
    fn two_panel_workers_preserve_serial_bytes_and_reject_a_failed_subject() {
        use crate::exercise_course::Row;
        use std::{sync::mpsc, time::Duration};

        fn trace(base: f64, course: &Course) -> Trace {
            let (_, _, level) = course.command();
            let rows = |effect: f64| {
                [0, 1000, 4000, 5000, 10000]
                    .into_iter()
                    .map(|ms| Row {
                        offset_ms: ms,
                        native_clock_s: f64::from(ms) / 1000.0,
                        values: [base + effect * f64::from(ms > 1000), 11.0, 90.0],
                    })
                    .collect()
            };
            Trace {
                revision: "fixed-revision".into(),
                native_step_ms: 20,
                reference: rows(0.0),
                exercise: rows(level),
            }
        }

        let plan = Panel::parse(REQUEST.as_bytes()).unwrap();
        let mut serial_call = 0;
        let serial = run(&plan, |course| {
            let base = if serial_call < 2 { 70.0 } else { 77.0 };
            serial_call += 1;
            Ok(trace(base, course))
        })
        .unwrap();
        let (a_sender, a_receiver) = mpsc::channel();
        let (b_sender, b_receiver) = mpsc::channel();
        let worker = |base, sender: mpsc::Sender<()>, receiver: mpsc::Receiver<()>| {
            let mut first = true;
            move |course: &Course| {
                if first {
                    sender.send(()).map_err(|_| SimulationError::Timeout)?;
                    receiver
                        .recv_timeout(Duration::from_secs(3))
                        .map_err(|_| SimulationError::Timeout)?;
                    first = false;
                }
                Ok(trace(base, course))
            }
        };
        let observed = run_two_workers(
            &plan,
            worker(70.0, a_sender, b_receiver),
            worker(77.0, b_sender, a_receiver),
        )
        .unwrap();
        assert_eq!(observed, serial);
        assert!(
            run_two_workers(
                &plan,
                |c| Ok(trace(70.0, c)),
                |_| Err(SimulationError::Timeout)
            )
            .is_err()
        );

        let mut attempts = 0;
        assert!(
            run_two_workers(
                &plan,
                |course| Ok(trace(70.0, course)),
                |course| {
                    attempts += 1;
                    Ok(trace(77.0 + f64::from(attempts == 2), course))
                }
            )
            .is_err()
        );
    }

    #[test]
    fn four_panel_workers_preserve_order_and_refuse_any_unmatched_control() {
        use crate::exercise_course::Row;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let plan = Panel::parse(REQUEST.as_bytes()).unwrap();
        let generate = |index: usize, course: &Course| {
            let base = 70.0 + (index / 2) as f64;
            let make = |level: f64| {
                [0, 1000, 4000, 5000, 10000]
                    .into_iter()
                    .map(|ms| Row {
                        offset_ms: ms,
                        native_clock_s: f64::from(ms) / 1000.0,
                        values: [base + level * f64::from(ms > 1000), 11.0, 90.0],
                    })
                    .collect()
            };
            Trace {
                revision: "fixed-revision".into(),
                native_step_ms: 20,
                reference: make(0.0),
                exercise: make(course.command().2),
            }
        };
        let mut i = 0;
        let serial = run(&plan, |course| {
            let trace = generate(i, course);
            i += 1;
            Ok(trace)
        })
        .unwrap();
        let completed = AtomicUsize::new(0);
        let workers = |mode| {
            [0, 1, 2, 3].map(|index| {
                let completed = &completed;
                move |course: &Course| {
                    completed.fetch_add(1, Ordering::Relaxed);
                    if mode == 1 && index == 0 {
                        return Err(SimulationError::Timeout);
                    }
                    let mut trace = generate(index, course);
                    if mode == 2 && index == 3 {
                        trace.reference[4].values[0] += 1.0;
                    }
                    Ok(trace)
                }
            })
        };
        assert_eq!(run_four_workers(&plan, workers(0)).unwrap(), serial);
        assert!(run_four_workers(&plan, workers(1)).is_err());
        assert!(run_four_workers(&plan, workers(2)).is_err());
        assert_eq!(completed.load(Ordering::Relaxed), 12);
    }

    #[test]
    fn exercise_panel_requires_two_valid_fictional_profiles_and_one_explicit_engine() {
        let plan = Panel::parse(REQUEST.as_bytes()).unwrap();
        assert_eq!(plan.provider.id(), "pulse-4.4.0");
        assert_eq!(plan.sample_count, 5);
        assert_eq!(plan.subjects[0].label, "plum");
        assert_eq!(plan.subjects[1].label, "lavender");
        assert_eq!(plan.subjects[1].courses[0].command(), (1000, 5000, 0.09));
        assert_eq!(plan.subjects[0].courses[1].command(), (1000, 5000, 0.25));
        assert!(Panel::parse(REQUEST.replace("pulse-4.4.0", "biogears-8.2.0").as_bytes()).is_ok());
        for malformed in [
            REQUEST.replace("pulse-4.4.0", "automatic"),
            REQUEST.replace("subject\tlavender", "subject\tplum"),
            REQUEST.replace("\tfemale\t48", "\tfemale\t78"),
            REQUEST.replace("level\t0.25", "level\t0.09"),
            REQUEST.replace("level\t0.25", "level\tNaN"),
            REQUEST.replace("sample-ms\t5000\n", ""),
            REQUEST.replace("window-ms", "treatment"),
            REQUEST.replace("sample-ms\t10000", "diagnosis\tfictional"),
            REQUEST.replace("lavender", "bad/label"),
        ] {
            assert!(Panel::parse(malformed.as_bytes()).is_err());
        }
    }
    #[test]
    fn exercise_panel_requires_exact_repeated_control_for_each_profile_before_emitting_results() {
        use crate::exercise_course::Row;
        let input = Panel::parse(REQUEST.as_bytes()).unwrap();
        let simulate = |scenario: usize, altered: bool, mismatched_clock: bool| Trace {
            revision: "fixed-revision".into(),
            native_step_ms: 20,
            reference: [0_u32, 1000, 4000, 5000, 10000]
                .into_iter()
                .map(|t| Row {
                    offset_ms: t,
                    native_clock_s: f64::from(t) / 1000.0 + f64::from(mismatched_clock),
                    values: [
                        70.0 + (scenario / 2) as f64 + f64::from(altered) * f64::from(t == 10000),
                        11.0,
                        90.0,
                    ],
                })
                .collect(),
            exercise: [0_u32, 1000, 4000, 5000, 10000]
                .into_iter()
                .map(|t| Row {
                    offset_ms: t,
                    native_clock_s: f64::from(t) / 1000.0,
                    values: [
                        70.0 + (scenario / 2) as f64
                            + (scenario % 2 + 1) as f64 * f64::from(t > 1000),
                        11.0,
                        90.0,
                    ],
                })
                .collect(),
        };
        let mut call = 0;
        let valid = run(&input, |_| {
            let item = simulate(call, false, false);
            call += 1;
            Ok(item)
        })
        .unwrap();
        assert_eq!(call, 4);
        assert!(
            valid.contains(
                "sample\t10000\t10\t70\t11\t90\t71\t11\t90\t72\t11\t90\t1\t0\t0\t2\t0\t0\n"
            )
        );
        assert!(
            valid.contains(
                "sample\t10000\t10\t71\t11\t90\t72\t11\t90\t73\t11\t90\t1\t0\t0\t2\t0\t0\n"
            )
        );
        for mode in 0..3 {
            let mut call = 0;
            let response = run(&input, |_| {
                let item = if mode == 2 && call == 3 {
                    Err(SimulationError::ProviderUnavailable)
                } else {
                    Ok(simulate(
                        call,
                        mode == 0 && call == 3,
                        mode == 1 && call == 3,
                    ))
                };
                call += 1;
                item
            });
            assert!(response.is_err());
            assert_eq!(call, 4);
        }
    }
}
