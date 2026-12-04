use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

const PROGRAM: &str = concat!(
    "p01-boundary-program-v1\nduration_ms\tairway_cmh2o\tinflow_ml_per_s\n",
    "1000\t0\t5.545177444479562\n1000\t-0.5\t5.545177444479562\n",
    "1000\t0.5\t5.545177444479562\n1000\t0.25\t5.545177444479562\n"
);
static UID: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        loop {
            let uid = UID.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simumonde-trigger-restart-{}-{uid}",
                std::process::id()
            ));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("test directory: {error}"),
            }
        }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(
    name: &str,
    threshold: &str,
    completed: Option<&str>,
    file: Option<&Path>,
    source: &str,
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_simumonde-medical"));
    command.args([name, threshold]);
    if let Some(completed) = completed {
        command.arg(completed);
    }
    if let Some(file) = file {
        command.arg(file);
    }
    let mut child = command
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

fn good(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn refused(output: Output) {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}

#[test]
fn separate_processes_resume_before_and_after_the_single_caused_change() {
    let scratch = Scratch::new();
    let full = good(run("authored-trigger-run", "0.1", None, None, PROGRAM));
    let observed = full.lines().skip(5).collect::<Vec<_>>();
    assert_eq!(observed.len(), 4);
    // The trigger fires from the second committed observation (negative
    // excursion), changes the third command only, and the fourth stays authored.
    let commands = observed
        .iter()
        .map(|line| line.split('\t').nth(3).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(commands, ["0", "-0.5", "0", "0.25"]);
    for split in ["1", "3"] {
        let path = scratch.0.join(format!("state {split}.bin"));
        let prefix = good(run(
            "authored-trigger-save",
            "0.1",
            Some(split),
            Some(&path),
            PROGRAM,
        ));
        let before = std::fs::read(&path).unwrap();
        let suffix = good(run(
            "authored-trigger-resume",
            "0.1",
            None,
            Some(&path),
            PROGRAM,
        ));
        let suffix_data = suffix.split_inclusive('\n').skip(5).collect::<String>();
        assert_eq!(format!("{prefix}{suffix_data}"), full);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        refused(run(
            "authored-trigger-save",
            "0.1",
            Some(split),
            Some(&path),
            PROGRAM,
        ));
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[test]
fn resume_binds_exact_input_threshold_and_record_format() {
    let scratch = Scratch::new();
    let path = scratch.0.join("original.bin");
    good(run(
        "authored-trigger-save",
        "0.1",
        Some("1"),
        Some(&path),
        PROGRAM,
    ));
    let before = std::fs::read(&path).unwrap();
    // Same selected step for both thresholds; exact threshold still matters.
    refused(run(
        "authored-trigger-resume",
        "0.125",
        None,
        Some(&path),
        PROGRAM,
    ));
    let lexical_only = PROGRAM.replace("1000\t0\t", "1000\t0.0\t");
    refused(run(
        "authored-trigger-resume",
        "0.1",
        None,
        Some(&path),
        &lexical_only,
    ));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let appended = scratch.0.join("trailing.bin");
    let mut damaged = before.clone();
    damaged.push(0);
    std::fs::write(&appended, &damaged).unwrap();
    refused(run(
        "authored-trigger-resume",
        "0.1",
        None,
        Some(&appended),
        PROGRAM,
    ));
}
