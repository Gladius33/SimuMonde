use simumonde_core::scheduler_checkpoint::{
    ClockReceiptListError, ClockReceiptQuery, PersistentClock,
};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const KEY: &str = "receipt-list-applied-001";
const UNSEEN: &str = "receipt-list-unknown-001";

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..64 {
            let suffix = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "simumonde-receipt-list-{}-{nonce}-{suffix}",
                std::process::id()
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(error) => panic!("create test scratch: {error}"),
            }
        }
        panic!("no available test scratch")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn batch(path: &Path, input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-clock"))
        .arg("receipt-check-list")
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
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn mixed_ordered_results_share_the_published_window_and_do_not_write() {
    let dir = Scratch::new();
    let path = dir.0.join("clock.chk");
    let mut clock = PersistentClock::create(&path, Default::default()).unwrap();
    clock.advance(KEY, 300.0).unwrap();
    clock.advance("receipt-list-second-001", 100.0).unwrap();
    let saved = std::fs::read(&path).unwrap();
    let commands =
        format!("advance {KEY} 300\npause {KEY} 300\nadvance {UNSEEN} 1\nadvance {KEY} 300.0\n");
    let run = batch(&path, &commands);
    assert!(run.status.success(), "{:?}", run.stderr);
    assert_eq!(
        String::from_utf8(run.stdout).unwrap().trim(),
        r#"{"scope":"clock-receipt-list-v2","results":[{"index":0,"outcome":"matched","ticks":3},{"index":1,"outcome":"conflict"},{"index":2,"outcome":"unknown-or-evicted"},{"index":3,"outcome":"matched","ticks":3}]}"#
    );
    let malformed = format!("{commands}advance short 300\n");
    let run = batch(&path, &malformed);
    assert!(!run.status.success());
    assert!(run.stdout.is_empty());
    assert!(String::from_utf8_lossy(&run.stderr).contains("line 5"));
    let over_count = format!("advance {KEY} 300\n").repeat(129);
    let run = batch(&path, &over_count);
    assert!(!run.status.success());
    assert!(run.stdout.is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), saved);
}

#[test]
fn library_preflights_every_row_before_attempting_to_read_the_path() {
    let dir = Scratch::new();
    let missing = dir.0.join("absent.chk");
    let valid = ClockReceiptQuery {
        key: KEY,
        elapsed_ms: 300.0,
        paused: false,
    };
    let invalid = ClockReceiptQuery {
        key: "short",
        ..valid
    };
    assert!(matches!(
        PersistentClock::check_receipt_list(&missing, &[valid, invalid]),
        Err(ClockReceiptListError::InvalidRow { index: 1, .. })
    ));
    assert!(!missing.exists());
}
