use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

const PROGRAM: &str = concat!(
    "p01-boundary-program-v1\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\n",
    "1000\t0\t5.545177444479562\n1000\t-0.5\t5.545177444479562\n",
    "1000\t0.5\t5.545177444479562\n"
);
static UID: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        loop {
            let uid = UID.fetch_add(1, Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!(
                "simumonde-authored-restart-{}-{uid}",
                std::process::id()
            ));
            match std::fs::create_dir(&p) {
                Ok(()) => return Self(p),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(name: &str, count: Option<&str>, file: Option<&Path>, source: &str) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"));
    cmd.arg(name);
    if let Some(count) = count {
        cmd.arg(count);
    }
    if let Some(file) = file {
        cmd.arg(file);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn successful(result: Output) -> String {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn rejected(result: Output) {
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(!result.stderr.is_empty());
}

#[test]
fn separate_processes_match_each_intermediate_split_exactly() {
    let scratch = Scratch::new();
    let full = successful(run("authored-run", None, None, PROGRAM));
    for (count, split) in [("1", 1_usize), ("2", 2)] {
        let path = scratch.0.join(format!("state {count}.bin"));
        let prefix = successful(run("authored-save", Some(count), Some(&path), PROGRAM));
        let before = std::fs::read(&path).unwrap();
        let suffix = successful(run("authored-resume", None, Some(&path), PROGRAM));
        assert_eq!(prefix.lines().count(), 5 + split);
        assert_eq!(
            format!(
                "{prefix}{}",
                suffix.split_inclusive('\n').skip(5).collect::<String>()
            ),
            full
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        rejected(run("authored-save", Some(count), Some(&path), PROGRAM));
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[test]
fn altered_source_and_state_or_invalid_future_fail_without_output_or_publication() {
    let scratch = Scratch::new();
    let path = scratch.0.join("original.bin");
    successful(run("authored-save", Some("1"), Some(&path), PROGRAM));
    let before = std::fs::read(&path).unwrap();
    let same_values = PROGRAM.replace("1000\t0\t", "1000\t0.0\t");
    rejected(run("authored-resume", None, Some(&path), &same_values));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let invalid_future = PROGRAM.replace("1000\t0.5\t", "1000\t-100\t");
    for (file, split, source) in [
        ("late", "1", invalid_future.as_str()),
        ("at-end", "3", PROGRAM),
    ] {
        let dest = scratch.0.join(file);
        rejected(run("authored-save", Some(split), Some(&dest), source));
        assert!(!dest.exists());
    }
    let bad = scratch.0.join("bad.bin");
    std::fs::write(&bad, &before[..before.len() - 1]).unwrap();
    rejected(run("authored-resume", None, Some(&bad), PROGRAM));
}
