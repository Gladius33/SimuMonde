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
                "simumonde-central-scale-cli-{}-{}",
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
    Command::new(env!("CARGO_BIN_EXE_simumonde-central-scale"))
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
    let line = String::from_utf8(output.stdout).unwrap();
    assert_eq!(line.lines().count(), 1);
    line
}

fn reject(command: &str, path: &Path, args: &[&str]) {
    let output = invoke(command, path, args);
    assert!(
        !output.status.success() && output.stdout.is_empty() && !output.stderr.is_empty(),
        "{output:?}"
    );
}

fn number(json: &str, key: &str) -> f64 {
    json.split_once(&format!("\"{key}\":"))
        .unwrap_or_else(|| panic!("missing '{key}' in {json}"))
        .1
        .split([',', '}'])
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn actual_250_and_1000_cli_processes_split_and_resume_identically() {
    let temp = Temp::new();
    for count in ["250", "1000"] {
        let source = temp.0.join(format!("{count} start.sim"));
        let branch = temp.0.join(format!("{count} split.sim"));
        let direct = temp.0.join(format!("{count} direct.sim"));
        let branch_name = branch.to_str().unwrap();
        let initial = run("init", &source, &[count]);
        assert_eq!(initial, run("init", &direct, &[count, "351"]));
        assert_eq!(number(&initial, "residents"), count.parse().unwrap());
        assert_eq!(number(&initial, "central_stock"), 0.0);
        assert_eq!(number(&initial, "x"), 829.5);
        let source_bytes = fs::read(&source).unwrap();
        assert_eq!(run("status", &source, &[count]), initial);
        assert_eq!(fs::read(&source).unwrap(), source_bytes);

        let first = run("split", &source, &[branch_name, count, "1"]);
        assert_eq!(number(&first, "tick"), 1.0);
        assert_eq!(number(&first, "regional_period"), 86_400.0);
        assert!(number(&first, "x") > 830.0);
        assert!(number(&first, "moving_slots") > 8.0);
        assert_eq!(number(&first, "farm_wages_paid"), 4.0);
        assert_eq!(number(&first, "essential_wages"), 4.0);
        assert!(number(&first, "procured") > 0.0);
        assert!(number(&first, "served") > 0.0);
        assert_eq!(number(&first, "sales"), number(&first, "served"));
        assert_eq!(fs::read(&source).unwrap(), source_bytes);

        run("advance", &branch, &[count, "59"]);
        run("advance", &direct, &[count, "60"]);
        assert_eq!(fs::read(&branch).unwrap(), fs::read(&direct).unwrap());
        let status = run("status", &branch, &[count]);
        assert_eq!(status, run("status", &direct, &[count]));
        assert_eq!(number(&status, "tick"), 60.0);
        assert_eq!(number(&status, "sales"), 8.0);
        assert_eq!(number(&status, "served"), 0.0);
        assert_eq!(number(&status, "farm_wages_paid"), 4.0);
    }
}

#[test]
fn invalid_counts_bounds_and_existing_destinations_never_publish() {
    let temp = Temp::new();
    let first = temp.0.join("first");
    let other = temp.0.join("other");
    for count in ["1", "1001", "+250", "250.0", "9999999999999999999999999"] {
        reject("init", &first, &[count]);
        assert!(!first.exists());
    }
    reject("init", &first, &["250", "0"]);
    assert!(!first.exists());
    run("init", &first, &["250"]);
    let bytes = fs::read(&first).unwrap();
    reject("init", &first, &["1000"]);
    reject("advance", &first, &["1000", "1"]);
    reject("advance", &first, &["250", "241"]);
    reject("status", &first, &["251"]);
    reject("split", &first, &[other.to_str().unwrap(), "249", "1"]);
    assert!(!other.exists());
    fs::write(&other, b"sentinel").unwrap();
    reject("split", &first, &[other.to_str().unwrap(), "250", "1"]);
    assert_eq!(fs::read(&other).unwrap(), b"sentinel");
    assert_eq!(fs::read(&first).unwrap(), bytes);
}
