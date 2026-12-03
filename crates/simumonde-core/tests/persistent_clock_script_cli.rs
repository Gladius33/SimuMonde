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
    let mut cmd = command("script", path);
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
