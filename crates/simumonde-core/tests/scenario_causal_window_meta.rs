use simumonde_core::causal_trace::{Capability, CausalTrace, EventInput, TraceTime};
use simumonde_core::command_checkpoint::CommandSession;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..64 {
            let suffix = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simumonde-scenario-window-meta-{}-{nonce}-{suffix}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(error) => panic!("create test scratch: {error}"),
            }
        }
        panic!("no available test scratch")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scenario(command: &str, path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-scenario"))
        .arg(command)
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

fn run(command: &str, path: &Path, args: &[&str]) -> String {
    let result = scenario(command, path, args);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap().trim().to_owned()
}

fn publish(path: &Path, times: &[(u64, u64)], malformed_last: bool) {
    let caps = (1..=5)
        .map(|kind| Capability { producer: 1, kind })
        .collect();
    let mut trace = CausalTrace::new(71, caps).unwrap();
    let mut payload = [0; 15];
    payload[0] = 1;
    payload[11] = 1;
    for (index, &(tick, simulation_ns)) in times.iter().enumerate() {
        let skip = usize::from(malformed_last && index == times.len() - 1);
        trace
            .producer(1)
            .unwrap()
            .append(
                TraceTime {
                    tick,
                    simulation_ns,
                },
                &[EventInput {
                    kind: 1,
                    subject: 1,
                    caused_by: (index > 0).then_some(index as u64),
                    payload: &payload[skip..],
                }],
            )
            .unwrap();
    }
    CommandSession::create(path, trace.encode_v1()).unwrap();
}

#[test]
fn empty_restart_and_suffix_report_absolute_metadata_only() {
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let source = dir.0.join("clock.chk");
    let empty = dir.0.join("empty");
    let full = dir.0.join("full");
    let suffix = dir.0.join("suffix");
    fs::write(&plan, "add 0 42\n").unwrap();
    run("init", &source, &["50", "1", plan.to_str().unwrap()]);
    run("export-causal", &source, &[empty.to_str().unwrap(), "71"]);
    assert_eq!(
        run("inspect-causal", &empty, &[]),
        r#"{"scope":"scenario-causal-window-v1","stream":71,"events":0,"coverage":"empty","first_tick":null,"last_tick":null,"first_elapsed_ns":null,"last_elapsed_ns":null,"tick_ms":null}"#
    );
    run("advance", &source, &["window-meta-command-01", "100"]);
    run("export-causal", &source, &[full.to_str().unwrap(), "71"]);
    let original = fs::read(&full).unwrap();
    assert_eq!(
        run("inspect-causal", &full, &[]),
        r#"{"scope":"scenario-causal-window-v1","stream":71,"events":2,"coverage":"starts-at-tick-one","first_tick":1,"last_tick":2,"first_elapsed_ns":50000000,"last_elapsed_ns":100000000,"tick_ms":50}"#
    );
    assert_eq!(fs::read(&full).unwrap(), original);
    publish(&suffix, &[(10, 500_000_000), (11, 550_000_000)], false);
    assert_eq!(
        run("inspect-causal", &suffix, &[]),
        r#"{"scope":"scenario-causal-window-v1","stream":71,"events":2,"coverage":"retained-suffix","first_tick":10,"last_tick":11,"first_elapsed_ns":500000000,"last_elapsed_ns":550000000,"tick_ms":50}"#
    );
}

#[test]
fn refuses_late_typed_error_tick_gap_and_invalid_scaling_without_writes() {
    let dir = Scratch::new();
    for (name, times, malformed) in [
        ("bad-payload", [(2, 100_000_000), (3, 150_000_000)], true),
        ("bad-gap", [(2, 100_000_000), (4, 200_000_000)], false),
        ("bad-scale", [(2, 100_000_000), (3, 151_000_000)], false),
        (
            "different-quantum",
            [(2, 100_000_000), (3, 153_000_000)],
            false,
        ),
        (
            ".simumonde-stage-5-0",
            [(2, 100_000_000), (3, 150_000_000)],
            false,
        ),
    ] {
        let path = dir.0.join(name);
        publish(&path, &times, malformed);
        let original = fs::read(&path).unwrap();
        let out = scenario("inspect-causal", &path, &[]);
        assert!(!out.status.success(), "{name}");
        assert!(out.stdout.is_empty(), "{name}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let reason = match name {
            "bad-payload" => "payload",
            "bad-gap" => "noncontiguous",
            "bad-scale" => "time scaling",
            "different-quantum" => "changes its tick duration",
            _ => "InvalidPath",
        };
        assert!(stderr.contains(reason), "{name}: {stderr}");
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}

#[test]
fn direct_checkpoint_resume_matches_published_suffix_and_rejects_stale_overlap_read_only() {
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let other_plan = dir.0.join("other-plan");
    let source = dir.0.join("scenario");
    let other = dir.0.join("other-scenario");
    let previous = dir.0.join("prior");
    let wrong = dir.0.join("alternate-prior");
    let suffix = dir.0.join("published");
    fs::write(&plan, "add 0 2\nset 1 77\n").unwrap();
    fs::write(&other_plan, "add 0 3\nset 1 77\n").unwrap();
    for (checkpoint, plan, window) in [(&source, &plan, &previous), (&other, &other_plan, &wrong)] {
        run("init", checkpoint, &["50", "1", plan.to_str().unwrap()]);
        run("advance", checkpoint, &["first-clock-command-01", "200"]);
        run(
            "export-causal-window",
            checkpoint,
            &[window.to_str().unwrap(), "804", "2"],
        );
    }
    run("advance", &source, &["next-clock-command-01", "100"]);
    run(
        "export-causal-window",
        &source,
        &[suffix.to_str().unwrap(), "804", "3"],
    );
    let snapshot = || {
        let mut files: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (entry.file_name(), fs::read(entry.path()).unwrap())
            })
            .collect();
        files.sort();
        files
    };
    let before = snapshot();
    let reference = run(
        "resume-causal-window",
        &previous,
        &[suffix.to_str().unwrap(), "4", "set"],
    );
    let direct = run(
        "resume-causal-checkpoint",
        &source,
        &[previous.to_str().unwrap(), "4", "3", "set"],
    );
    assert_eq!(
        direct,
        reference.replace(
            "neutral-verified-causal-window-resume-v1",
            "neutral-checkpoint-causal-window-resume-v1",
        )
    );
    assert!(direct.contains(r#""verified_overlap_first_tick":3"#));
    assert!(direct.contains(r#""verified_overlap_through_tick":4"#));
    assert!(direct.contains(r#""new_tail_tick":6,"delivered":1"#));
    for args in [
        [wrong.to_str().unwrap(), "4", "3", "set"],
        [previous.to_str().unwrap(), "4", "5", "set"],
        [previous.to_str().unwrap(), "5", "3", "set"],
        [previous.to_str().unwrap(), "4", "3", "unknown"],
    ] {
        let out = scenario("resume-causal-checkpoint", &source, &args);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    assert_eq!(snapshot(), before);
}

#[test]
fn authoritative_checkpoint_prefix_recovers_without_replaying_and_refuses_a_truncated_history() {
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let other_plan = dir.0.join("other-plan");
    let source = dir.0.join("scenario");
    let other = dir.0.join("other-scenario");
    let previous = dir.0.join("prior");
    let wrong = dir.0.join("alternate-prior");
    let partial = dir.0.join("cut-prior");
    let full = dir.0.join("full-current");
    fs::write(&plan, "add 0 2\nset 1 77\n").unwrap();
    fs::write(&other_plan, "add 0 3\nset 1 77\n").unwrap();
    for (checkpoint, plan, history) in [(&source, &plan, &previous), (&other, &other_plan, &wrong)]
    {
        run("init", checkpoint, &["50", "1", plan.to_str().unwrap()]);
        run("advance", checkpoint, &["first-clock-command-01", "200"]);
        run(
            "export-causal",
            checkpoint,
            &[history.to_str().unwrap(), "804"],
        );
    }
    run(
        "export-causal-window",
        &source,
        &[partial.to_str().unwrap(), "804", "2"],
    );
    run("advance", &source, &["next-clock-command-01", "100"]);
    run("export-causal", &source, &[full.to_str().unwrap(), "804"]);
    let inputs = [&source, &previous, &partial, &wrong, &full];
    let before = inputs.map(|p| fs::read(p).unwrap());
    let expected = run(
        "resume-causal",
        &previous,
        &[full.to_str().unwrap(), "4", "set"],
    );
    let actual = run(
        "resume-causal-prefix-checkpoint",
        &source,
        &[previous.to_str().unwrap(), "4", "set"],
    );
    assert_eq!(
        actual,
        expected.replace(
            "neutral-verified-causal-resume-v1",
            "neutral-checkpoint-causal-prefix-v1"
        )
    );
    assert!(actual.contains(r#""verified_prefix":4,"through":6,"delivered":1"#));
    for args in [
        [wrong.to_str().unwrap(), "4", "set"],
        [partial.to_str().unwrap(), "3", "set"],
        [previous.to_str().unwrap(), "0", "set"],
        [previous.to_str().unwrap(), "5", "set"],
    ] {
        let out = scenario("resume-causal-prefix-checkpoint", &source, &args);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    assert_eq!(inputs.map(|p| fs::read(p).unwrap()), before);
}

#[test]
fn paired_checkpoints_recover_only_after_the_proven_native_committed_tail() {
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let other_plan = dir.0.join("alternate-plan");
    let older = dir.0.join("older");
    let current = dir.0.join("current");
    let unrelated = dir.0.join("unrelated");
    let prefix = dir.0.join("prefix");
    fs::write(&plan, "add 0 2\nset 1 77\n").unwrap();
    fs::write(&other_plan, "add 0 3\nset 1 77\n").unwrap();
    for (checkpoint, plan) in [(&older, &plan), (&unrelated, &other_plan)] {
        run("init", checkpoint, &["50", "1", plan.to_str().unwrap()]);
        run("advance", checkpoint, &["first-clock-command-01", "200"]);
    }
    fs::copy(&older, &current).unwrap();
    run("advance", &current, &["next-clock-command-01", "100"]);
    run("export-causal", &older, &[prefix.to_str().unwrap(), "804"]);
    let inputs = [&older, &current, &unrelated, &prefix];
    let before = inputs.map(|p| fs::read(p).unwrap());
    let expected = run(
        "resume-causal-prefix-checkpoint",
        &current,
        &[prefix.to_str().unwrap(), "4", "set"],
    );
    let actual = run(
        "resume-causal-paired-checkpoints",
        &older,
        &[current.to_str().unwrap(), "804", "4", "set"],
    );
    assert_eq!(
        actual,
        expected.replace(
            "neutral-checkpoint-causal-prefix-v1",
            "neutral-paired-checkpoint-causal-v1"
        )
    );
    for (checkpoint, target, tick) in [
        (&older, &current, "3"),
        (&older, &current, "5"),
        (&unrelated, &current, "4"),
        (&current, &older, "6"),
    ] {
        let out = scenario(
            "resume-causal-paired-checkpoints",
            checkpoint,
            &[target.to_str().unwrap(), "804", tick, "set"],
        );
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    assert_eq!(inputs.map(|p| fs::read(p).unwrap()), before);
}
