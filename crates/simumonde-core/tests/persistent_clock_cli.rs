use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-clock-cli-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(action: &str, path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-clock"))
        .arg(action)
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

fn successful(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end_matches(['\r', '\n'])
        .to_owned()
}

fn unsuccessful(output: Output) -> String {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn cli_reopens_and_replays_while_conflict_leaves_checkpoint_unchanged() {
    const KEY: &str = "clock-command-01";
    let dir = Scratch::new();
    let path = dir.0.join("clock state");
    assert_eq!(
        successful(run("init", &path, &[])),
        concat!(
            r#"{"config":{"tick_ms":100,"max_catch_up":4,"max_gap_ms":1000,"max_debt_ms":2000},"#,
            r#""counters":{"ticks":0,"last_batch":0,"debt_ms":0,"dropped_ms":0,"gap_events":0,"catch_up_events":0}}"#,
        )
    );
    assert_eq!(
        successful(run("advance", &path, &[KEY, "650"])),
        r#"{"outcome":"applied","ticks":4}"#
    );
    let status = successful(run("status", &path, &[]));
    assert_eq!(
        status,
        concat!(
            r#"{"config":{"tick_ms":100,"max_catch_up":4,"max_gap_ms":1000,"max_debt_ms":2000},"#,
            r#""counters":{"ticks":4,"last_batch":4,"debt_ms":250,"dropped_ms":0,"gap_events":0,"catch_up_events":1}}"#,
        )
    );
    let before = fs::read(&path).unwrap();
    assert_eq!(
        successful(run("advance", &path, &[KEY, "650.0"])),
        r#"{"outcome":"replayed","ticks":4}"#
    );
    assert!(unsuccessful(run("advance", &path, &[KEY, "651"])).contains("ConflictingPayload"));
    assert!(unsuccessful(run("init", &path, &[])).contains("AlreadyExists"));
    assert_eq!(successful(run("status", &path, &[])), status);
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn rejected_inputs_write_diagnostics_only_and_do_not_create_a_checkpoint() {
    let dir = Scratch::new();
    let path = dir.0.join("missing");
    assert!(
        unsuccessful(run("advance", &path, &["clock-command-01", "NaN"]))
            .contains("finite nonnegative")
    );
    assert!(unsuccessful(run("status", &path, &[])).contains("NotFound"));
    assert!(unsuccessful(run("advance", &path, &[])).contains("Usage:"));
    assert!(!path.exists());
}
