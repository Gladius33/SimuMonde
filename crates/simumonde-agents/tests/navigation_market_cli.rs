#![cfg(all(feature = "navigation", feature = "economy"))]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-navigation-market-cli-{}-{}",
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

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn demo(path: &Path, command: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-navigation-market"))
        .arg(command)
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
    String::from_utf8(output.stdout).unwrap()
}

fn rejected(output: Output) -> String {
    assert!(!output.status.success() && output.stdout.is_empty());
    String::from_utf8(output.stderr).unwrap()
}

fn x(json: &str) -> f32 {
    json.split_once(r#""agent":{"id":1,"x":"#)
        .unwrap()
        .1
        .split(',')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn separate_processes_move_and_pay_only_once_at_a_shared_boundary() {
    let dir = Scratch::new();
    let path = dir.0.join("joint checkpoint");
    let opening = successful(demo(&path, "init", &[]));
    assert!(opening.contains(r#""simulation_second":29099,"tick":0"#));
    assert!(opening.contains(r#""remaining_claims":7"#));
    let before = fs::read(&path).unwrap();
    let error = rejected(demo(&path, "advance", &["29100", "--close-slot", "99"]));
    assert!(error.contains("Market(FoodError)"));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(successful(demo(&path, "status", &[])), opening);

    let applied = successful(demo(&path, "advance", &["29100"]));
    assert!(applied.contains(r#""outcome":"advanced","wages_this_step":7"#));
    assert!(applied.contains(r#""simulation_second":29100,"tick":1"#));
    assert!(applied.contains(r#""period":29100"#));
    assert!(applied.contains(r#""wallets":[0, 7, 0],"wages_paid":7,"remaining_claims":0"#));
    assert!(x(&applied) > x(&opening));
    let committed = fs::read(&path).unwrap();
    let observed = successful(demo(&path, "status", &[]));
    let replayed = successful(demo(&path, "advance", &["29100"]));
    assert!(replayed.contains(r#""outcome":"already-observed","wages_this_step":0"#));
    assert_eq!(x(&replayed), x(&applied));
    assert_eq!(successful(demo(&path, "status", &[])), observed);
    assert_eq!(fs::read(&path).unwrap(), committed);
    assert!(rejected(demo(&path, "init", &[])).contains("already exists"));
    assert_eq!(fs::read(&path).unwrap(), committed);

    let next = successful(demo(&path, "advance", &["29101"]));
    assert!(next.contains(r#""outcome":"advanced","wages_this_step":0"#));
    assert!(next.contains(r#""simulation_second":29101,"tick":2"#));
    assert!(next.contains(r#""wallets":[0, 7, 0],"wages_paid":7"#));
    assert!(x(&next) > x(&observed));
}
