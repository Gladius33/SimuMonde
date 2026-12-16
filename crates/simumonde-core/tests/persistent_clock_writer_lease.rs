use simumonde_core::command_checkpoint::CheckpointWriter;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "simumonde-writer-cli-{}-{now}-{sequence}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("cannot create isolated writer test directory: {error}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn invoke(action: &str, path: &Path, args: &[&str], input: Option<&[u8]>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_simumonde-clock"));
    command.arg(action).arg(path).args(args);
    let Some(input) = input else {
        return command.output().unwrap();
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn successful(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn cli_mutations_share_one_lease_without_blocking_read_only_status() {
    let temp = Scratch::new();
    let path = temp.0.join("clock.chk");
    successful(invoke("init", &path, &[], None));
    let before = fs::read(&path).unwrap();

    let lease = CheckpointWriter::acquire(&path).unwrap();
    let read = successful(invoke("status", &path, &[], None));
    assert!(read.contains(r#""ticks":0"#));
    let commands = b"advance leased-script-command 100\n";
    for denied in [
        invoke("advance", &path, &["leased-single-command", "100"], None),
        invoke("script", &path, &[], Some(commands)),
        invoke("script-atomic", &path, &[], Some(commands)),
    ] {
        assert!(!denied.status.success());
        assert!(denied.stdout.is_empty());
        let message = String::from_utf8(denied.stderr).unwrap();
        assert!(
            message.contains("clock writer busy") || message.contains("WriterBusy"),
            "{message}"
        );
    }
    assert_eq!(fs::read(&path).unwrap(), before);
    drop(lease);

    let apply = successful(invoke(
        "advance",
        &path,
        &["leased-single-command", "100"],
        None,
    ));
    assert!(apply.contains(r#""outcome":"applied","ticks":1"#));
    let more = successful(invoke("script", &path, &[], Some(commands)));
    assert!(more.contains(r#""outcome":"applied","ticks":1"#));
    let committed = fs::read(&path).unwrap();
    let replay = successful(invoke("script-atomic", &path, &[], Some(commands)));
    assert!(replay.contains(r#""outcome":"replayed","ticks":1"#));
    assert_eq!(fs::read(&path).unwrap(), committed);
    let status = successful(invoke("status", &path, &[], None));
    assert!(status.contains(r#""ticks":2"#));
    assert_eq!(
        fs::read(temp.0.join(".simumonde-writer-lock")).unwrap(),
        b""
    );
}

const CHILD_CHECKPOINT: &str = "SIMUMONDE_CLOCK_LEASE_CHILD_CHECKPOINT";
const AFTER_KILL_KEY: &str = "reference-neutral-lock-01";

#[test]
#[ignore = "subprocess holder used by the crash boundary test"]
fn child_holds_native_lease_after_committed_cli_advance() {
    let path = PathBuf::from(std::env::var_os(CHILD_CHECKPOINT).unwrap());
    assert!(
        successful(invoke("advance", &path, &[AFTER_KILL_KEY, "300"], None))
            .contains(r#""outcome":"applied","ticks":3"#)
    );
    let _lease = CheckpointWriter::acquire(&path).unwrap();
    let dir = path.parent().unwrap();
    let pending = dir.join("held.tmp");
    fs::write(&pending, b"held").unwrap();
    fs::rename(pending, dir.join("held")).unwrap();
    if std::env::var_os("SIMUMONDE_CLOCK_LEASE_CHILD_CLEAN").is_some() {
        let mut signal = [0];
        std::io::stdin().read_exact(&mut signal).unwrap();
        assert_eq!(signal, [1]);
    } else {
        loop {
            std::thread::park_timeout(std::time::Duration::from_secs(60));
        }
    }
}

struct ChildGuard(std::process::Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn competing_native_writers_are_excluded_until_clean_owner_exit() {
    use std::time::{Duration, Instant};

    let dir = Scratch::new();
    let live = dir.0.join("live");
    successful(invoke("init", &live, &[], None));
    let mut child = ChildGuard(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "child_holds_native_lease_after_committed_cli_advance",
            ])
            .env(CHILD_CHECKPOINT, &live)
            .env("SIMUMONDE_CLOCK_LEASE_CHILD_CLEAN", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::read(dir.0.join("held")).as_deref().ok() != Some(b"held") {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "owner exited before ready"
        );
        assert!(Instant::now() < deadline, "owner did not reach ready");
        std::thread::sleep(Duration::from_millis(5));
    }
    let bytes = fs::read(&live).unwrap();
    let command = ["native-clean-lease-next", "100"];
    let busy = invoke("advance", &live, &command, None);
    assert!(!busy.status.success() && busy.stdout.is_empty());
    assert!(String::from_utf8_lossy(&busy.stderr).contains("clock writer busy"));
    assert!(successful(invoke("status", &live, &[], None)).contains(r#""ticks":3"#));
    assert_eq!(fs::read(&live).unwrap(), bytes);

    child.0.stdin.take().unwrap().write_all(&[1]).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success(), "not a clean writer exit");
            break;
        }
        assert!(Instant::now() < deadline, "writer did not exit cleanly");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(fs::read(&live).unwrap(), bytes);
    assert!(
        successful(invoke("advance", &live, &command, None))
            .contains(r#""outcome":"applied","ticks":1"#)
    );
    let after = fs::read(&live).unwrap();
    assert!(
        successful(invoke("advance", &live, &command, None))
            .contains(r#""outcome":"replayed","ticks":1"#)
    );
    assert!(successful(invoke("status", &live, &[], None)).contains(r#""ticks":4"#));
    assert_eq!(fs::read(&live).unwrap(), after);
}

#[test]
fn killed_lease_holder_preserves_exact_reviewed_backup_and_receipt() {
    use std::time::{Duration, Instant};

    let dir = Scratch::new();
    let live = dir.0.join("live");
    let reviewed = dir.0.join("reviewed");
    let backup = dir.0.join("backup");
    successful(invoke("init", &live, &[], None));
    let mut child = ChildGuard(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "child_holds_native_lease_after_committed_cli_advance",
            ])
            .env(CHILD_CHECKPOINT, &live)
            .env_remove("SIMUMONDE_CLOCK_LEASE_CHILD_CLEAN")
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::read(dir.0.join("held")).as_deref().ok() != Some(b"held") {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "lease child exited before ready"
        );
        assert!(Instant::now() < deadline, "lease child did not reach ready");
        std::thread::sleep(Duration::from_millis(5));
    }
    let bytes = fs::read(&live).unwrap();
    fs::write(&reviewed, &bytes).unwrap();
    let denied = invoke(
        "advance",
        &live,
        &["reference-neutral-lock-02", "100"],
        None,
    );
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("clock writer busy"));
    assert_eq!(fs::read(&live).unwrap(), bytes);

    child.0.kill().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "killed child did not exit");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(!status.success());
    assert_eq!(fs::read(&live).unwrap(), bytes);
    successful(
        Command::new(env!("CARGO_BIN_EXE_simumonde-clock"))
            .arg("backup-reviewed")
            .args([&live, &reviewed, &backup])
            .output()
            .unwrap(),
    );
    assert_eq!(fs::read(&backup).unwrap(), bytes);
    for path in [&live, &backup] {
        assert!(
            successful(invoke("advance", path, &[AFTER_KILL_KEY, "300"], None))
                .contains(r#""outcome":"replayed","ticks":3"#)
        );
        assert_eq!(fs::read(path).unwrap(), bytes);
        successful(invoke(
            "advance",
            path,
            &["reference-neutral-lock-02", "100"],
            None,
        ));
        assert!(successful(invoke("status", path, &[], None)).contains(r#""ticks":4"#));
    }
    assert_eq!(fs::read(&live).unwrap(), fs::read(&backup).unwrap());
    assert_eq!(fs::read(&reviewed).unwrap(), bytes);
}
