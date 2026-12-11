use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-scenario-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("test directory: {error}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn invoke(command: &str, path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-scenario"))
        .arg(command)
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

fn run(command: &str, path: &Path, args: &[&str]) -> String {
    let output = invoke(command, path, args);
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    String::from_utf8(output.stdout).unwrap()
}

fn reject(command: &str, path: &Path, args: &[&str]) -> String {
    let output = invoke(command, path, args);
    assert!(
        !output.status.success() && output.stdout.is_empty(),
        "{output:?}"
    );
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn separate_processes_resume_plan_rng_and_scheduler_debt_with_identical_trace() {
    let dir = Temp::new();
    let plan = dir.0.join("workload plan");
    fs::write(&plan, "add 0 2\ndraw 1 100 # seeded work\nmul 0 3\n").unwrap();
    let a = dir.0.join("trial-a");
    let b = dir.0.join("trial-b");
    for checkpoint in [&a, &b] {
        assert!(
            run("init", checkpoint, &["50", "1", plan.to_str().unwrap()])
                .contains(r#""tick_ms":50,"tick":0,"debt_ms":0,"#)
        );
    }
    fs::remove_file(plan).unwrap();
    let early = run("advance", &a, &["scenario-input-first-01", "125"]);
    assert!(early.contains(r#""tick":2,"debt_ms":25,"#));
    assert!(early.contains(r#""registers":["2","69","0","0"],"rng_state":270369"#));
    assert!(early.contains(
        r#"{"tick":1,"instruction":0,"op":"add","register":0,"value":"2","rng_state":1}"#
    ));
    let second = run("advance", &a, &["scenario-input-second-01", "75"]);
    assert!(second.contains(r#""tick":4,"debt_ms":0,"#));
    assert!(second.contains(r#""registers":["8","69","0","0"]"#));
    let third = run("advance", &a, &["scenario-input-third-01", "50"]);
    assert!(third.contains(r#""registers":["8","89","0","0"],"rng_state":67634689"#));
    assert_eq!(
        early,
        run("advance", &b, &["scenario-input-first-01", "125"])
    );
    assert_eq!(
        second,
        run("advance", &b, &["scenario-input-second-01", "75"])
    );
    assert_eq!(
        third,
        run("advance", &b, &["scenario-input-third-01", "50"])
    );
    let bytes = fs::read(&a).unwrap();
    assert_eq!(bytes, fs::read(&b).unwrap());
    assert_eq!(
        run("advance", &a, &["scenario-input-first-01", "125"]),
        early.replacen("\"applied\"", "\"replayed\"", 1)
    );
    assert!(
        reject("advance", &a, &["scenario-input-first-01", "150"]).contains("ConflictingPayload")
    );
    assert!(run("status", &a, &[]).contains(r#""tick":5,"debt_ms":0,"#));
    let trace = run("trace", &a, &[]);
    assert_eq!(trace, run("trace", &b, &[]));
    assert_eq!(trace.matches("\"key\":").count(), 3);
    assert!(
        trace.find("scenario-input-first-01").unwrap()
            < trace.find("scenario-input-third-01").unwrap()
    );
    assert_eq!(fs::read(&a).unwrap(), bytes);
}

#[test]
fn later_failed_instruction_rolls_back_rng_registers_clock_and_receipt() {
    let dir = Temp::new();
    let plan = dir.0.join("reject later");
    fs::write(&plan, "draw 1 100\nrequire 1 70\n").unwrap();
    let path = dir.0.join("scenario");
    run("init", &path, &["100", "1", plan.to_str().unwrap()]);
    let before = fs::read(&path).unwrap();
    assert!(
        reject("advance", &path, &["scenario-rollback-key-01", "200"])
            .contains("require failed at tick 2")
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(run("trace", &path, &[]), "[]\n");
    assert!(run("status", &path, &[]).contains(r#""registers":["0","0","0","0"],"rng_state":1"#));
    assert!(
        run("advance", &path, &["scenario-rollback-key-01", "100"])
            .contains(r#""registers":["0","69","0","0"],"rng_state":270369"#)
    );
    assert_eq!(run("trace", &path, &[]).matches("\"key\":").count(), 1);
}

#[test]
fn invalid_plans_and_no_clobber_never_publish() {
    let dir = Temp::new();
    let raw = dir.0.join("plan");
    let path = dir.0.join("scenario");
    for invalid in [
        "# no operations\n",
        "add 0 1\ndraw 1 0\n",
        "set 4 9\n",
        "set 1 1 extra\n",
    ] {
        fs::write(&raw, invalid).unwrap();
        reject("init", &path, &["100", "1", raw.to_str().unwrap()]);
        assert!(!path.exists());
    }
    fs::write(&raw, "add 0 1\n".repeat(129)).unwrap();
    reject("init", &path, &["100", "1", raw.to_str().unwrap()]);
    fs::write(&raw, "#".repeat(16 * 1024 + 1)).unwrap();
    reject("init", &path, &["100", "1", raw.to_str().unwrap()]);
    assert!(!path.exists());
    fs::write(&raw, "set 0 9223372036854775807\nadd 0 1\n").unwrap();
    run("init", &path, &["100", "1", raw.to_str().unwrap()]);
    let before = fs::read(&path).unwrap();
    assert!(
        reject("advance", &path, &["scenario-overflow-01", "200"]).contains("arithmetic overflow")
    );
    reject("init", &path, &["100", "1", raw.to_str().unwrap()]);
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn authoritative_scenario_history_exports_verified_causal_replay_for_independent_processes() {
    use simumonde_core::causal_trace::CausalTrace;
    let dir = Temp::new();
    let plan = dir.0.join("plan");
    let source = dir.0.join("scenario");
    let trace = dir.0.join("export with spaces");
    let duplicate = dir.0.join("second export");
    fs::write(&plan, "add 0 2\ndraw 1 100\nmul 0 3\n").unwrap();
    run("init", &source, &["50", "1", plan.to_str().unwrap()]);
    let first = run("advance", &source, &["scenario-export-first-01", "125"]);
    let second = run("advance", &source, &["scenario-export-second-01", "75"]);
    run("advance", &source, &["scenario-export-no-ticks-01", "0"]);
    run("advance", &source, &["scenario-export-first-01", "125"]);
    let live = fs::read(&source).unwrap();
    let trace_arg = trace.to_str().unwrap();
    assert_eq!(
        run("export-causal", &source, &[trace_arg, "873"]),
        "{\"stream\":873,\"events\":4}\n"
    );
    let expected = [first, second]
        .iter()
        .map(|report| {
            report
                .split_once("\"events\":[")
                .unwrap()
                .1
                .strip_suffix("]}}\n")
                .unwrap()
        })
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(run("replay-causal", &trace, &[]), format!("[{expected}]\n"));
    let draw = run("replay-causal", &trace, &["draw"]);
    assert_eq!(
        draw,
        concat!(
            r#"[{"tick":2,"instruction":1,"op":"draw","register":1,"value":"69","rng_state":270369}]"#,
            "\n"
        )
    );
    assert_eq!(
        run("verify-causal", &source, &[trace_arg]),
        "{\"verified\":true,\"stream\":873,\"events\":4}\n"
    );
    let wire = CausalTrace::open_file(&trace).unwrap();
    let events = wire
        .replay(wire.start(), wire.capabilities())
        .unwrap()
        .collect::<Vec<_>>();
    assert_eq!(events[0].at.simulation_ns, 50_000_000);
    assert_eq!(events[3].at.simulation_ns, 200_000_000);
    assert_eq!(events[0].caused_by, None);
    assert_eq!(events[3].caused_by, Some(3));
    assert_eq!(events[1].subject, 2);
    let bytes = fs::read(&trace).unwrap();
    run(
        "export-causal",
        &source,
        &[duplicate.to_str().unwrap(), "873"],
    );
    assert_eq!(fs::read(&duplicate).unwrap(), bytes);
    reject("export-causal", &source, &[trace_arg, "874"]);
    assert_eq!(fs::read(&trace).unwrap(), bytes);
    assert_eq!(fs::read(&source).unwrap(), live);

    run("advance", &source, &["scenario-export-third-01", "50"]);
    let after = fs::read(&source).unwrap();
    assert!(
        reject("verify-causal", &source, &[trace_arg])
            .contains("differs from authoritative scenario history")
    );
    assert_eq!(fs::read(&source).unwrap(), after);
    assert_eq!(fs::read(&trace).unwrap(), bytes);
}

#[test]
fn causal_consumer_refuses_alien_capabilities_and_incompatible_payload() {
    use simumonde_core::causal_trace::{Capability, CausalTrace, EventInput, TraceTime};
    let dir = Temp::new();
    let alien = dir.0.join("alien");
    let malformed = dir.0.join("malformed");
    let trace = CausalTrace::new(
        1,
        vec![Capability {
            producer: 77,
            kind: 1,
        }],
    )
    .unwrap();
    trace.save_file(&alien).unwrap();
    let alien_bytes = fs::read(&alien).unwrap();
    assert!(reject("replay-causal", &alien, &[]).contains("incompatible scenario capability"));
    assert_eq!(fs::read(&alien).unwrap(), alien_bytes);

    let mut trace = CausalTrace::new(
        1,
        (1..=5)
            .map(|kind| Capability { producer: 1, kind })
            .collect(),
    )
    .unwrap();
    trace
        .producer(1)
        .unwrap()
        .append(
            TraceTime {
                tick: 1,
                simulation_ns: 1,
            },
            &[EventInput {
                kind: 1,
                subject: 1,
                caused_by: None,
                payload: &[9; 15],
            }],
        )
        .unwrap();
    trace.save_file(&malformed).unwrap();
    let before = fs::read(&malformed).unwrap();
    assert!(
        reject("replay-causal", &malformed, &[]).contains("incompatible scenario event payload")
    );
    assert!(
        reject("replay-causal", &malformed, &["unknown"])
            .contains("incompatible scenario capability")
    );
    assert_eq!(fs::read(&malformed).unwrap(), before);
}

#[test]
fn compares_published_causal_prefixes_and_first_divergence_without_exposing_values() {
    let dir = Temp::new();
    let a = dir.0.join("left");
    let b = dir.0.join("right");
    let pa = dir.0.join("left.plan");
    let pb = dir.0.join("right.plan");
    let ta = dir.0.join("left trace");
    let tb = dir.0.join("right trace");
    let tc = dir.0.join("other stream");
    let td = dir.0.join("longer trace");
    fs::write(&pa, "add 0 2\nset 1 77\n").unwrap();
    fs::write(&pb, "add 0 2\nset 1 88\n").unwrap();
    run("init", &a, &["50", "1", pa.to_str().unwrap()]);
    run("init", &b, &["50", "1", pb.to_str().unwrap()]);
    run("advance", &a, &["causal-compare-base-1", "100"]);
    run("advance", &b, &["causal-compare-base-1", "100"]);
    run("export-causal", &a, &[ta.to_str().unwrap(), "1"]);
    run("export-causal", &b, &[tb.to_str().unwrap(), "1"]);
    run("export-causal", &a, &[tc.to_str().unwrap(), "2"]);
    run("advance", &a, &["causal-compare-base-2", "50"]);
    run("export-causal", &a, &[td.to_str().unwrap(), "1"]);
    let originals = [&ta, &tb, &tc, &td].map(|p| fs::read(p).unwrap());
    assert_eq!(
        run("compare-causal", &ta, &[tb.to_str().unwrap()]).trim(),
        r#"{"scope":"neutral-published-causal-comparison-v1","same_stream":true,"same_events":false,"left_events":2,"right_events":2,"matching_prefix":1,"first_difference":{"ordinal":2,"field":"value"}}"#
    );
    let same = run("compare-causal", &ta, &[tc.to_str().unwrap()]);
    assert!(same.contains(r#""same_stream":false,"same_events":true"#));
    assert!(same.contains(r#""matching_prefix":2,"first_difference":null"#));
    let longer = run("compare-causal", &ta, &[td.to_str().unwrap()]);
    assert!(
        longer.contains(
            r#""matching_prefix":2,"first_difference":{"ordinal":3,"field":"left-ended"}"#
        )
    );
    assert_eq!(
        [&ta, &tb, &tc, &td].map(|p| fs::read(p).unwrap()),
        originals
    );
}

#[test]
fn causal_comparison_rejects_malformed_typed_suffix_even_after_earlier_difference() {
    use simumonde_core::causal_trace::{Capability, CausalTrace, EventInput, TraceTime};
    let dir = Temp::new();
    let a = dir.0.join("left");
    let b = dir.0.join("right trace");
    let plan = dir.0.join("base.plan");
    let ta = dir.0.join("left trace");
    fs::write(&plan, "add 0 2\n").unwrap();
    run("init", &a, &["50", "1", plan.to_str().unwrap()]);
    run("advance", &a, &["causal-compare-base-1", "50"]);
    run("export-causal", &a, &[ta.to_str().unwrap(), "1"]);
    let mut bad = CausalTrace::new(
        1,
        (1..=5)
            .map(|kind| Capability { producer: 1, kind })
            .collect(),
    )
    .unwrap();
    let mut valid = [0u8; 15];
    valid[0] = 1;
    valid[3] = 9;
    valid[11] = 1;
    for (tick, bytes) in [(1, valid.as_slice()), (2, &[0u8; 15][..])] {
        bad.producer(1)
            .unwrap()
            .append(
                TraceTime {
                    tick,
                    simulation_ns: 50_000_000 * tick,
                },
                &[EventInput {
                    kind: 2,
                    subject: 1,
                    caused_by: (tick == 2).then_some(1),
                    payload: bytes,
                }],
            )
            .unwrap();
    }
    bad.save_file(&b).unwrap();
    let original = fs::read(&b).unwrap();
    assert!(
        reject("compare-causal", &ta, &[b.to_str().unwrap()])
            .contains("right trace event 2: incompatible scenario event payload")
    );
    assert_eq!(fs::read(&b).unwrap(), original);
    let stage = dir.0.join(".simumonde-stage-77-0");
    fs::copy(&ta, &stage).unwrap();
    assert!(
        reject("compare-causal", &ta, &[stage.to_str().unwrap()])
            .contains("right trace: InvalidPath")
    );
}

#[test]
fn causal_resume_proves_consumed_prefix_before_emitting_the_filtered_suffix() {
    let dir = Temp::new();
    let plan = dir.0.join("plan");
    let other_plan = dir.0.join("other.plan");
    let source = dir.0.join("source");
    let wrong = dir.0.join("wrong");
    let old = dir.0.join("old.trace");
    let next = dir.0.join("next.trace");
    let altered = dir.0.join("altered.trace");
    let alien = dir.0.join("alien.trace");
    fs::write(&plan, "add 0 2\nset 1 77\n").unwrap();
    fs::write(&other_plan, "add 0 9\nset 1 77\n").unwrap();
    run("init", &source, &["50", "1", plan.to_str().unwrap()]);
    run("init", &wrong, &["50", "1", other_plan.to_str().unwrap()]);
    run("advance", &source, &["causal-resume-first-1", "100"]);
    run("export-causal", &source, &[old.to_str().unwrap(), "56"]);
    run("advance", &source, &["causal-resume-next-01", "100"]);
    run("advance", &wrong, &["causal-resume-first-1", "200"]);
    run("export-causal", &source, &[next.to_str().unwrap(), "56"]);
    run("export-causal", &source, &[alien.to_str().unwrap(), "57"]);
    run("export-causal", &wrong, &[altered.to_str().unwrap(), "56"]);
    let originals = [&old, &next, &alien, &altered].map(|p| fs::read(p).unwrap());

    let result = run("resume-causal", &old, &[next.to_str().unwrap(), "2", "set"]);
    assert!(result.contains(r#""stream":56,"verified_prefix":2,"through":4,"delivered":1"#));
    assert!(result.contains(r#""tick":4,"instruction":1,"op":"set""#));
    assert!(!result.contains(r#""tick":3"#));
    assert!(
        reject("resume-causal", &old, &[altered.to_str().unwrap(), "2"]).contains("PrefixChanged")
    );
    assert!(
        reject("resume-causal", &old, &[alien.to_str().unwrap(), "2"])
            .contains("DifferentStreamOrContract")
    );
    assert!(reject("resume-causal", &old, &[next.to_str().unwrap(), "3"]).contains("Cursor"));
    let empty_prefix = run(
        "resume-causal",
        &old,
        &[altered.to_str().unwrap(), "0", "draw"],
    );
    assert!(empty_prefix.contains(r#""verified_prefix":0,"through":4,"delivered":0,"events":[]}"#));
    assert_eq!(
        [&old, &next, &alien, &altered].map(|p| fs::read(p).unwrap()),
        originals
    );
}

#[test]
fn explicit_causal_windows_rebase_identifiers_and_resume_only_from_verified_overlap() {
    use simumonde_core::causal_trace::CausalTrace;
    let dir = Temp::new();
    let source = dir.0.join("source");
    let changed = dir.0.join("changed");
    let old_ck = dir.0.join("old.ck");
    let old_window = dir.0.join("old.trace");
    let next_window = dir.0.join("next.trace");
    let late_window = dir.0.join("late.trace");
    let wrong_window = dir.0.join("wrong.trace");
    let invalid = dir.0.join("never-created");
    let plan = dir.0.join("plan");
    let alternate = dir.0.join("alternate");
    fs::write(&plan, "add 0 2\nset 1 77\n").unwrap();
    fs::write(&alternate, "add 0 9\nset 1 77\n").unwrap();
    run("init", &source, &["50", "1", plan.to_str().unwrap()]);
    run("init", &changed, &["50", "1", alternate.to_str().unwrap()]);
    run("advance", &source, &["causal-window-base-1", "200"]);
    fs::copy(&source, &old_ck).unwrap();
    let old = run(
        "export-causal-window",
        &source,
        &[old_window.to_str().unwrap(), "56", "2"],
    );
    assert!(old.contains(r#""first_tick":2,"last_tick":4,"events":3"#));
    assert_eq!(
        old,
        run(
            "verify-causal-window",
            &old_ck,
            &[old_window.to_str().unwrap()]
        )
    );
    run("advance", &source, &["causal-window-next-1", "100"]);
    run("advance", &changed, &["causal-window-base-1", "200"]);
    run("advance", &changed, &["causal-window-next-1", "100"]);
    let next = run(
        "export-causal-window",
        &source,
        &[next_window.to_str().unwrap(), "56", "3"],
    );
    assert_eq!(
        next,
        run(
            "verify-causal-window",
            &source,
            &[next_window.to_str().unwrap()]
        )
    );
    run(
        "export-causal-window",
        &source,
        &[late_window.to_str().unwrap(), "56", "5"],
    );
    run(
        "export-causal-window",
        &changed,
        &[wrong_window.to_str().unwrap(), "56", "3"],
    );
    let trace = CausalTrace::open_file(&next_window).unwrap();
    let first = trace
        .replay(trace.start(), trace.capabilities())
        .unwrap()
        .next()
        .unwrap();
    assert_eq!((first.id, first.at.tick, first.caused_by), (1, 3, None));
    let before = [
        &source,
        &changed,
        &old_window,
        &next_window,
        &wrong_window,
        &late_window,
    ]
    .map(|p| fs::read(p).unwrap());
    let suffix = run(
        "resume-causal-window",
        &old_window,
        &[next_window.to_str().unwrap(), "4", "set"],
    );
    assert!(suffix.contains(r#""verified_overlap_first_tick":3,"verified_overlap_through_tick":4,"new_tail_tick":6,"delivered":1"#));
    assert!(suffix.contains(r#""tick":6"#) && !suffix.contains(r#""tick":5"#));
    assert!(
        reject(
            "resume-causal-window",
            &old_window,
            &[wrong_window.to_str().unwrap(), "4"]
        )
        .contains("OverlapChanged")
    );
    assert!(
        reject(
            "resume-causal-window",
            &old_window,
            &[late_window.to_str().unwrap(), "4"]
        )
        .contains("CursorOutsideOverlap")
    );
    assert!(
        reject(
            "verify-causal-window",
            &source,
            &[wrong_window.to_str().unwrap()]
        )
        .contains("differs")
    );
    assert!(
        reject(
            "export-causal-window",
            &source,
            &[invalid.to_str().unwrap(), "56", "7"]
        )
        .contains("after retained")
    );
    assert!(!invalid.exists());
    reject(
        "export-causal-window",
        &source,
        &[next_window.to_str().unwrap(), "56", "1"],
    );
    assert_eq!(
        [
            &source,
            &changed,
            &old_window,
            &next_window,
            &wrong_window,
            &late_window
        ]
        .map(|p| fs::read(p).unwrap()),
        before
    );
}

#[test]
fn native_scenario_observation_export_never_clobbers_live_or_requested_output() {
    use simumonde_core::render_frame::ClockedObservation;
    let dir = Temp::new();
    let plan = dir.0.join("plan");
    fs::write(&plan, "set 0 15\nset 3 -17\n").unwrap();
    let source = dir.0.join("checkpoint");
    run("init", &source, &["50", "1", plan.to_str().unwrap()]);
    run("advance", &source, &["scenario-observation-01", "100"]);
    let published = fs::read(&source).unwrap();
    let frame = dir.0.join("isolated frame");
    let dest = frame.to_str().unwrap();
    assert_eq!(
        run("check-observation", &source, &["18"]),
        run("export-observation", &source, &["18", dest]),
    );
    let bytes = fs::read(&frame).unwrap();
    let decoded = ClockedObservation::read_exact_from(&bytes[..], 18).unwrap();
    assert_eq!((decoded.revision, decoded.frame.tick), (2, 2));
    assert_eq!(decoded.frame.time_seconds.to_bits(), 0.1_f64.to_bits());
    assert_eq!(decoded.frame.agents[0].x, 15.0);
    assert_eq!(decoded.frame.agents[3].x, -17.0);
    assert!(ClockedObservation::read_exact_from(&bytes[..], 17).is_err());
    reject("export-observation", &source, &["18", dest]);
    reject(
        "export-observation",
        &source,
        &["18", source.to_str().unwrap()],
    );
    reject(
        "export-observation",
        &source,
        &["0", dir.0.join("none").to_str().unwrap()],
    );
    assert!(!dir.0.join("none").exists());
    assert_eq!(fs::read(&source).unwrap(), published);
    assert_eq!(fs::read(&frame).unwrap(), bytes);
}

#[test]
fn headless_scenario_producer_and_observer_reopen_without_changing_checkpoint() {
    use simumonde_core::observation_history::ObservationReplica;
    let dir = Temp::new();
    let plan = dir.0.join("plan");
    fs::write(&plan, "add 0 5\nadd 0 3\nadd 0 7\n").unwrap();
    let checkpoint = dir.0.join("authority");
    run("init", &checkpoint, &["50", "1", plan.to_str().unwrap()]);
    let obs = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_simumonde-observer"))
            .current_dir(&dir.0)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        out.stdout
    };
    let export = |name: &str| {
        let frame = dir.0.join(name);
        let authority = fs::read(&checkpoint).unwrap();
        let reply = run(
            "export-observation",
            &checkpoint,
            &["9", frame.to_str().unwrap()],
        );
        assert_eq!(
            run(
                "verify-observation",
                &checkpoint,
                &["9", frame.to_str().unwrap()]
            ),
            reply
        );
        assert_eq!(fs::read(&checkpoint).unwrap(), authority);
    };
    export("zero");
    run(
        "advance",
        &checkpoint,
        &["scenario-producer-part-01", "100"],
    );
    export("two");
    let start = obs(&["archive-clocked", "1", "9", "4", "3", "zero", "two"]);
    fs::write(dir.0.join("first"), start).unwrap();
    fs::write(dir.0.join("replica"), obs(&["resume", "first"])).unwrap();
    run("advance", &checkpoint, &["scenario-producer-part-02", "50"]);
    export("three");
    let authority = fs::read(&checkpoint).unwrap();
    assert!(
        reject(
            "verify-observation",
            &checkpoint,
            &["9", dir.0.join("two").to_str().unwrap()]
        )
        .contains("record differs")
    );
    assert_eq!(fs::read(&checkpoint).unwrap(), authority);
    fs::write(
        dir.0.join("final"),
        obs(&["append-clocked", "1", "9", "first", "three"]),
    )
    .unwrap();
    obs(&["resume-new", "final", "replica", "next"]);
    assert!(
        String::from_utf8_lossy(&obs(&["verify-resume", "final", "replica", "next"]))
            .contains("exact")
    );
    let bytes = fs::read(dir.0.join("next")).unwrap();
    let actual = ObservationReplica::read_snapshot(&bytes[..]).unwrap();
    let (cursor, frame) = actual.current().unwrap();
    assert_eq!(
        (cursor.revision, frame.tick, frame.agents[0].x),
        (4, 3, 15.0)
    );
    assert_eq!(frame.time_seconds.to_bits(), 0.15_f64.to_bits());
    assert_eq!(obs(&["resume", "final"]), bytes);
}

#[test]
fn persisted_rng_state_initializes_only_a_fresh_neutral_checkpoint() {
    let dir = Temp::new();
    let plan = dir.0.join("draw.plan");
    let checkpoint = dir.0.join("candidate");
    fs::write(&plan, "draw 1 4294967295\n").unwrap();
    let plan = plan.to_str().unwrap();
    for state in ["0", "01", "4294967296"] {
        reject("init-rng-state", &checkpoint, &["25", state, plan]);
        assert!(!checkpoint.exists());
    }
    let fresh = run("init-rng-state", &checkpoint, &["25", "4294967295", plan]);
    assert!(fresh.contains(r#""tick":0,"debt_ms":0,"#));
    assert!(fresh.contains(r#""rng_state":4294967295"#));
    let bytes = fs::read(&checkpoint).unwrap();
    reject("init-rng-state", &checkpoint, &["25", "1", plan]);
    assert_eq!(fs::read(&checkpoint).unwrap(), bytes);
    let status = run("advance", &checkpoint, &["persisted-rng-first", "25"]);
    let mut expected = simumonde_core::rng::LegacyRng::from_state(u32::MAX);
    assert!(status.contains(&format!(r#""rng_state":{}"#, expected.next_u32())));
}
