use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-needs-cli-{}-{}",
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
    Command::new(env!("CARGO_BIN_EXE_simumonde-gameplay-needs"))
        .arg(command)
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

fn run_batch(path: &Path, data: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-gameplay-needs"))
        .arg("run")
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(data.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn output(result: Output) -> String {
    assert!(
        result.status.success() && result.stderr.is_empty(),
        "{result:?}"
    );
    String::from_utf8(result.stdout).unwrap()
}

fn rejected(result: Output) {
    assert!(
        !result.status.success() && result.stdout.is_empty(),
        "{result:?}"
    );
}

#[test]
fn archived_gameplay_steps_match_float32_bits_after_every_process_restart() {
    let dir = Temp::new();
    let split = dir.0.join("split with spaces");
    let direct = dir.0.join("uninterrupted");
    let init = output(invoke("init", &split, &["28800", "4", "74"]));
    assert_eq!(init, output(invoke("init", &direct, &["28800", "4", "74"])));
    let mut inputs = String::new();
    let mut expected = Vec::new();
    let mut state = String::new();
    for row in include_str!("../../../fixtures/needs-v0.4.126.tsv").lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let activity = if fields[1..3] == ["3", "1"] {
            "rest-at-destination"
        } else {
            "other"
        };
        inputs.push_str(&format!("{} {activity}\n", fields[0]));
        state = format!(
            r#"{{"scope":"historical-gameplay-only","sim_seconds":{},"hunger":{},"energy":{},"hunger_remainder_bits":{},"energy_remainder_bits":{}}}"#,
            fields[0], fields[4], fields[5], fields[7], fields[8]
        );
        let step = format!(
            r#"{{"elapsed":{},"hunger_delta":{},"energy_delta":{},"state":{state}}}"#,
            fields[3], fields[10], fields[11]
        );
        assert_eq!(
            output(invoke("step", &split, &[fields[0], activity])),
            format!("{step}\n")
        );
        let saved = fs::read(&split).unwrap();
        assert_eq!(output(invoke("status", &split, &[])), format!("{state}\n"));
        assert_eq!(fs::read(&split).unwrap(), saved);
        expected.push(step);
    }
    assert_eq!(expected.len(), 13);
    assert_eq!(
        output(run_batch(&direct, &inputs)),
        format!(r#"{{"state":{state},"events":[{}]}}"#, expected.join(",")) + "\n"
    );
    assert_eq!(fs::read(&split).unwrap(), fs::read(&direct).unwrap());
}

#[test]
fn invalid_commands_late_batch_row_and_corrupt_file_never_write() {
    let dir = Temp::new();
    let file = dir.0.join("gameplay");
    let bad = dir.0.join("corrupt");
    for invalid in [
        ["NaN", "4", "74"],
        ["1", "101", "74"],
        ["9007199254740992", "4", "74"],
    ] {
        rejected(invoke("init", &file, &invalid));
        assert!(!file.exists());
    }
    output(invoke("init", &file, &["100", "4", "74"]));
    let before = fs::read(&file).unwrap();
    rejected(invoke("init", &file, &["200", "0", "0"]));
    for args in [["99", "other"], ["inf", "other"], ["150", "invalid"]] {
        rejected(invoke("step", &file, &args));
        assert_eq!(fs::read(&file).unwrap(), before);
    }
    rejected(run_batch(
        &file,
        "1200 rest-at-destination\n1350 other\n99 other\n",
    ));
    rejected(run_batch(&file, &"100 other\n".repeat(129)));
    assert_eq!(fs::read(&file).unwrap(), before);

    for data in [
        [&before[..before.len() - 1], &[0, 0]].concat(),
        before
            .iter()
            .enumerate()
            .map(|(i, b)| if i == 16 { *b ^ 1 } else { *b })
            .collect(),
    ] {
        fs::write(&bad, &data).unwrap();
        rejected(invoke("status", &bad, &[]));
        rejected(invoke("step", &bad, &["120", "other"]));
        rejected(invoke("init", &bad, &["120", "0", "0"]));
        assert_eq!(fs::read(&bad).unwrap(), data);
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}
