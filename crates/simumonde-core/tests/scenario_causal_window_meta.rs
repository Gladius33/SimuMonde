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
