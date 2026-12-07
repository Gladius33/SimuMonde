use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-clock-script-{}-{}",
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

fn command(action: &str, path: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_simumonde-clock"));
    cmd.arg(action).arg(path);
    cmd
}

fn script(path: &Path, input: &[u8]) -> Output {
    invoke_script("script", path, input)
}

fn invoke_script(action: &str, path: &Path, input: &[u8]) -> Output {
    let mut cmd = command(action, path);
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn error(output: Output) -> String {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn rejects_late_bad_syntax_before_writing_any_command() {
    let root = Scratch::new();
    let path = root.0.join("clock");
    assert!(command("init", &path).output().unwrap().status.success());
    let original = fs::read(&path).unwrap();
    for invalid in [
        "pause short 2",
        "pause clock-command-02 NaN",
        "stop clock-command-02 1",
        "advance clock-command-02 1 trailing",
    ] {
        let input = format!("advance clock-command-01 650\n{invalid}\n");
        assert!(error(script(&path, input.as_bytes())).contains("line 2"));
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    let too_many = "advance clock-command-01 650\n".repeat(1025);
    assert!(error(script(&path, too_many.as_bytes())).contains("1024 commands"));
    assert!(error(script(&path, &vec![b' '; 256 * 1024 + 1])).contains("262144 bytes"));
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn conflict_stops_after_committed_prefix_and_retry_replays_it() {
    let root = Scratch::new();
    let path = root.0.join("clock");
    assert!(command("init", &path).output().unwrap().status.success());
    let failed = script(&path, b"advance clock-command-01 650\npause clock-command-02 1000\nadvance clock-command-01 651\nadvance clock-command-03 50\n");
    let diagnostic = error(failed);
    assert!(diagnostic.contains("line 3:"));
    assert!(diagnostic.contains("ConflictingPayload"));
    assert!(diagnostic.contains("2 prior commands accepted"));

    let retry = script(&path, b"advance clock-command-01 650\n\npause clock-command-02 1000\nadvance clock-command-03 50\n");
    assert!(
        retry.status.success(),
        "{}",
        String::from_utf8_lossy(&retry.stderr)
    );
    let out = String::from_utf8(retry.stdout).unwrap();
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        [
            r#"{"line":1,"mode":"advance","outcome":"replayed","ticks":4}"#,
            r#"{"line":3,"mode":"pause","outcome":"replayed","ticks":0}"#,
            r#"{"line":4,"mode":"advance","outcome":"applied","ticks":3}"#,
        ]
    );
    let status = command("status", &path).output().unwrap();
    let status = String::from_utf8(status.stdout).unwrap();
    assert!(status.contains(r#""ticks":7,"last_batch":3,"debt_ms":0"#));
}

#[test]
fn preview_predicts_atomic_pause_and_receipts_without_a_reservation() {
    let root = Scratch::new();
    let path = root.0.join("atomic");
    let direct = root.0.join("sequential");
    let lock = root.0.join(".simumonde-writer-lock");
    for file in [&path, &direct] {
        assert!(command("init", file).output().unwrap().status.success());
    }
    let input = b"advance clock-command-01 650\n\npause clock-command-02 1000\nadvance clock-command-03 50\n";
    let original = fs::read(&path).unwrap();
    let preview = invoke_script("script-atomic-preview", &path, input);
    assert!(preview.status.success(), "{:?}", preview.stderr);
    let output = String::from_utf8(preview.stdout).unwrap();
    assert!(output.contains(r#""published":false,"would_publish":true"#));
    assert!(output.contains(r#""ticks":7,"last_batch":3,"debt_ms":0"#));
    assert!(output.contains(r#"{"line":3,"mode":"pause","outcome":"applied","ticks":0}"#));
    assert_eq!(fs::read(&path).unwrap(), original);
    assert!(!lock.exists());
    let committed = invoke_script("script-atomic", &path, input);
    assert!(committed.status.success(), "{:?}", committed.stderr);
    assert_eq!(committed.stdout, script(&direct, input).stdout);
    let durable = fs::read(&path).unwrap();
    assert_eq!(durable, fs::read(&direct).unwrap());
    assert!(lock.exists());
    let replayed = invoke_script("script-atomic-preview", &path, input);
    assert!(replayed.status.success());
    let out = String::from_utf8(replayed.stdout).unwrap();
    assert!(out.contains(r#""published":false,"would_publish":false"#));
    assert_eq!(out.matches(r#""outcome":"replayed""#).count(), 3);
    let replayed = invoke_script("script-atomic", &path, input);
    assert!(replayed.status.success());
    assert_eq!(
        String::from_utf8(replayed.stdout)
            .unwrap()
            .matches(r#""outcome":"replayed""#)
            .count(),
        3
    );
    assert_eq!(fs::read(&path).unwrap(), durable);
}

#[test]
fn atomic_cli_never_publishes_a_prefix_on_conflict_mixed_history_or_busy_writer() {
    use simumonde_core::command_checkpoint::CheckpointWriter;
    let root = Scratch::new();
    let path = root.0.join("atomic");
    assert!(command("init", &path).output().unwrap().status.success());
    let first = b"advance clock-command-01 650\n";
    assert!(
        invoke_script("script-atomic", &path, first)
            .status
            .success()
    );
    let original = fs::read(&path).unwrap();

    let conflict = b"advance clock-command-02 50\n\npause clock-command-01 650\n";
    let error_text = error(invoke_script("script-atomic", &path, conflict));
    assert!(error_text.contains("line 3:") && error_text.contains("ConflictingPayload"));
    assert_eq!(fs::read(&path).unwrap(), original);
    let mixed = b"advance clock-command-02 50\nadvance clock-command-01 650\n";
    assert!(error(invoke_script("script-atomic", &path, mixed)).contains("MixedReceiptHistory"));
    assert_eq!(fs::read(&path).unwrap(), original);

    let duplicate = b"advance clock-command-02 50\nadvance clock-command-02 50\n";
    assert!(error(invoke_script("script-atomic-preview", &path, duplicate)).contains("line 2:"));
    assert!(
        error(invoke_script(
            "script-atomic",
            &path,
            &b"advance clock-command-02 50\n".repeat(129),
        ))
        .contains("128 commands")
    );
    let owner = CheckpointWriter::acquire(&path).unwrap();
    let retry = b"advance clock-command-02 50\n";
    assert!(error(invoke_script("script-atomic", &path, retry)).contains("WriterBusy"));
    assert!(
        invoke_script("script-atomic-preview", &path, retry)
            .status
            .success()
    );
    assert_eq!(fs::read(&path).unwrap(), original);
    drop(owner);
    let actual = invoke_script("script-atomic", &path, retry);
    assert!(actual.status.success());
    assert!(
        String::from_utf8(actual.stdout)
            .unwrap()
            .contains(r#""outcome":"applied""#)
    );
}

#[test]
fn late_scheduler_overflow_rolls_back_an_already_staged_interval() {
    use simumonde_core::command_checkpoint::CommandSession;
    let root = Scratch::new();
    let empty = root.0.join("empty");
    let path = root.0.join("near-limit");
    assert!(command("init", &empty).output().unwrap().status.success());
    let owner = CommandSession::open(&empty).unwrap();
    let mut state = owner.state().to_vec();
    assert_eq!(&state[..8], b"SMCLCK01");
    // As a separate recipient, set the exact little-endian tick counter
    // unambiguously after the four configuration fields.
    state[36..44].copy_from_slice(&(u64::MAX - 1).to_le_bytes());
    CommandSession::create_published(&path, state).unwrap();
    let before = fs::read(&path).unwrap();
    let input = b"advance clock-command-01 100\nadvance clock-command-02 100\n";
    for action in ["script-atomic-preview", "script-atomic"] {
        let diagnostic = error(invoke_script(action, &path, input));
        assert!(
            diagnostic.contains("line 2:") && diagnostic.contains("CounterOverflow"),
            "{diagnostic}"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    let retry = invoke_script("script-atomic", &path, b"advance clock-command-01 100\n");
    assert!(retry.status.success(), "{:?}", retry.stderr);
    assert!(
        String::from_utf8(retry.stdout)
            .unwrap()
            .contains(r#""outcome":"applied","ticks":1"#)
    );
}
