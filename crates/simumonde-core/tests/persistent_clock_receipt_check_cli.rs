use simumonde_core::scheduler_checkpoint::PersistentClock;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const ADVANCE: &str = "receipt-check-advance-01";
const PAUSE: &str = "receipt-check-pause-001";
const UNSEEN: &str = "receipt-check-unknown-01";

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "simumonde-receipt-check-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn clock(command: &str, path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-clock"))
        .arg(command)
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

fn successful(output: Output) -> String {
    assert!(output.status.success(), "{:?}", output.stderr);
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

#[test]
fn separate_process_queries_original_results_without_retrying_or_mutating() {
    let dir = Scratch::new();
    let path = dir.0.join("clock.chk");
    successful(clock("init", &path, &[]));
    successful(clock("advance", &path, &[ADVANCE, "300"]));
    {
        let mut clock = PersistentClock::open(&path).unwrap();
        clock.advance_paused(PAUSE, -0.0).unwrap();
        clock.advance("receipt-check-advance-02", 100.0).unwrap();
    }
    let saved = fs::read(&path).unwrap();
    let check = |args: &[&str]| successful(clock("receipt-check", &path, args));
    assert_eq!(
        check(&["advance", ADVANCE, "300.0"]),
        r#"{"scope":"clock-receipt-v2","outcome":"matched","ticks":3}"#
    );
    assert_eq!(
        check(&["pause", PAUSE, "0"]),
        r#"{"scope":"clock-receipt-v2","outcome":"matched","ticks":0}"#
    );
    for args in [
        ["pause", ADVANCE, "300"],
        ["advance", ADVANCE, "301"],
        ["pause", PAUSE, "1"],
    ] {
        assert_eq!(
            check(&args),
            r#"{"scope":"clock-receipt-v2","outcome":"conflict"}"#
        );
    }
    assert_eq!(
        check(&["advance", UNSEEN, "100"]),
        r#"{"scope":"clock-receipt-v2","outcome":"unknown-or-evicted"}"#
    );

    for args in [
        ["freeze", ADVANCE, "300"],
        ["advance", "short", "300"],
        ["advance", ADVANCE, "NaN"],
    ] {
        let output = clock("receipt-check", &path, &args);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
    }
    let stage = dir.0.join(".simumonde-stage-1-0");
    fs::copy(&path, &stage).unwrap();
    let output = clock("receipt-check", &stage, &["advance", ADVANCE, "300"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(fs::read(&stage).unwrap(), saved);
    assert_eq!(fs::read(&path).unwrap(), saved);

    assert_eq!(
        successful(clock("advance", &path, &[UNSEEN, "100"])),
        r#"{"outcome":"applied","ticks":1}"#
    );
    assert!(successful(clock("status", &path, &[])).contains(r#""ticks":5"#));
}
