#![cfg(feature = "legacy-full")]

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
                "simumonde-native-town-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn invoke(command: &str, path: &Path, values: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-town"))
        .arg(command)
        .arg(path)
        .args(values)
        .output()
        .unwrap()
}

fn run(command: &str, path: &Path, values: &[&str]) -> String {
    let output = invoke(command, path, values);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn actual_town_restarts_with_workplace_closure_and_both_market_sales() {
    let temp = Temp::new();
    let continuous = temp.0.join("continuous");
    let staged = temp.0.join("restart with spaces");
    for path in [&continuous, &staged] {
        let initialized = run("init", path, &[]);
        assert!(initialized.contains(
            r#""workplace_capacity":20,"central":{"stock":1,"sales":0,"cash":0,"waiting":1}"#
        ));
        assert!(initialized.contains(r#"{"id":1,"workplace":0,"activity":1"#));
        let closed = run("workplace", path, &["close"]);
        assert!(closed.contains(r#""tick":1,"sim_time_s":28800,"workplace_capacity":0"#));
        assert!(closed.contains(r#"{"id":1,"workplace":0,"activity":0"#));
    }
    let uninterrupted = run("advance", &continuous, &["11"]);
    let first = run("advance", &staged, &["1"]);
    assert!(first.contains(r#""central":{"stock":0,"sales":1,"cash":3,"waiting":0}"#));
    assert!(first.contains(r#""east":{"stock":1,"sales":0,"cash":0,"waiting":0}"#));
    assert!(first.contains(r#"{"id":1,"workplace":0,"activity":4"#));
    let after_first = fs::read(&staged).unwrap();
    assert_eq!(run("status", &staged, &[]), first);
    assert_eq!(fs::read(&staged).unwrap(), after_first);

    let second = run("advance", &staged, &["9"]);
    assert!(
        second.contains(
            r#""east":{"stock":0,"sales":1,"cash":3,"waiting":0},"household_transfers":3"#
        )
    );
    assert!(second.contains(r#""hunger":38,"wallet":0"#));
    assert_eq!(run("advance", &staged, &["1"]), uninterrupted);
    assert_eq!(run("status", &staged, &[]), uninterrupted);
    assert_eq!(fs::read(&staged).unwrap(), fs::read(&continuous).unwrap());

    let reopened = run("workplace", &staged, &["open"]);
    assert!(reopened.starts_with(r#"{"tick":12,"sim_time_s":"#));
    assert!(reopened.contains(r#""workplace_capacity":20"#));
    assert!(reopened.contains(r#""east":{"stock":0,"sales":1,"cash":3,"waiting":0}"#));
}

#[test]
fn invalid_operation_and_second_initialize_never_reset_the_destination() {
    let temp = Temp::new();
    let path = temp.0.join("town");
    run("init", &path, &[]);
    let saved = fs::read(&path).unwrap();
    for (command, inputs) in [
        ("init", vec![]),
        ("advance", vec!["0"]),
        ("advance", vec!["65"]),
        ("advance", vec!["+2"]),
        ("workplace", vec!["unknown"]),
    ] {
        let result = invoke(command, &path, &inputs);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), saved);
    }
    fs::write(&path, b"intentionally unrelated").unwrap();
    for (command, inputs) in [("init", vec![]), ("status", vec![]), ("advance", vec!["1"])] {
        let result = invoke(command, &path, &inputs);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), b"intentionally unrelated");
    }
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
}
