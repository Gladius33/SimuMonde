use simumonde_core::{
    scheduler::Config,
    scheduler_checkpoint::{
        ClockReceiptQuery, PersistentClock, ReviewedClockScript, ReviewedScriptError,
    },
};
use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-review-script-{}-{}",
                std::process::id(),
                NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => panic!("cannot create test directory: {error}"),
            }
        }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const COMMANDS: [ClockReceiptQuery<'static>; 3] = [
    ClockReceiptQuery {
        key: "clock-original-step",
        elapsed_ms: 100.0,
        paused: false,
    },
    ClockReceiptQuery {
        key: "clock-lost-pause",
        elapsed_ms: 200.0,
        paused: true,
    },
    ClockReceiptQuery {
        key: "clock-subsequent-step",
        elapsed_ms: 100.0,
        paused: false,
    },
];

#[test]
fn reviewed_clock_script_reconstructs_exact_native_prefix_from_pre_script_origin() {
    let dir = Scratch::new();
    let origin = dir.0.join("origin");
    let live = dir.0.join("live");
    PersistentClock::create(&origin, Config::default()).unwrap();
    let bytes = fs::read(&origin).unwrap();
    PersistentClock::backup(&origin, &live).unwrap();
    let mut clock = PersistentClock::open(&live).unwrap();
    clock
        .advance(COMMANDS[0].key, COMMANDS[0].elapsed_ms)
        .unwrap();
    clock
        .advance_paused(COMMANDS[1].key, COMMANDS[1].elapsed_ms)
        .unwrap();
    let plan = ReviewedClockScript::from_origin(&origin, 2, &COMMANDS).unwrap();
    assert_eq!(plan.expected_prefix(), 2);
    assert_eq!(plan.expected_prefix_bytes(), fs::read(&live).unwrap());
    assert_eq!(plan.predicted_ticks_per_row(), &[1, 0, 1]);
    assert_eq!(plan.predicted_final().unwrap().counters.ticks, 2);
    assert!(matches!(
        ReviewedClockScript::from_origin(&live, 2, &COMMANDS),
        Err(ReviewedScriptError::KeyInOrigin { index: 0 })
    ));
    assert!(matches!(
        ReviewedClockScript::from_origin(&origin, 4, &COMMANDS),
        Err(ReviewedScriptError::PrefixOutOfRange)
    ));
    assert_eq!(fs::read(&origin).unwrap(), bytes);
}

#[test]
fn reviewed_clock_script_completes_only_the_exact_prefix_and_confirms_exact_retry() {
    use simumonde_core::command_checkpoint::{CheckpointError, ExactReplacement};
    let d = Scratch::new();
    let origin = d.0.join("original");
    let live = d.0.join("live");
    let intervened = d.0.join("intervened");
    PersistentClock::create(&origin, Config::default()).unwrap();
    let original = fs::read(&origin).unwrap();
    assert!(matches!(
        ReviewedClockScript::from_origin(&origin, 0, &COMMANDS)
            .unwrap()
            .publish(&origin),
        Err(ReviewedScriptError::OriginIsDestination)
    ));
    PersistentClock::backup(&origin, &live).unwrap();
    let mut clock = PersistentClock::open(&live).unwrap();
    clock
        .advance(COMMANDS[0].key, COMMANDS[0].elapsed_ms)
        .unwrap();
    clock
        .advance_paused(COMMANDS[1].key, COMMANDS[1].elapsed_ms)
        .unwrap();

    PersistentClock::backup(&live, &intervened).unwrap();
    let mut copy = PersistentClock::open(&intervened).unwrap();
    copy.advance_paused("clock-intervening-pause", 0.0).unwrap();
    let changed = fs::read(&intervened).unwrap();
    let p = ReviewedClockScript::from_origin(&origin, 2, &COMMANDS).unwrap();
    assert!(matches!(
        p.publish(&intervened),
        Err(ReviewedScriptError::Storage(
            CheckpointError::StalePublication
        ))
    ));
    assert_eq!(fs::read(&intervened).unwrap(), changed);
    assert_eq!(p.publish(&live).unwrap(), ExactReplacement::Published);
    let completed = fs::read(&live).unwrap();
    assert_eq!(p.publish(&live).unwrap(), ExactReplacement::AlreadyExact);
    assert_eq!(fs::read(&live).unwrap(), completed);
    assert_eq!(fs::read(&origin).unwrap(), original);
    assert_eq!(
        PersistentClock::open(&live)
            .unwrap()
            .counters()
            .unwrap()
            .ticks,
        2
    );
}

#[test]
fn clock_cli_reviews_a_lost_pause_receipt_and_finishes_only_the_original_suffix() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let dir = Scratch::new();
    let origin = dir.0.join("origin");
    let active = dir.0.join("live");
    PersistentClock::create(&origin, Config::default()).unwrap();
    PersistentClock::backup(&origin, &active).unwrap();
    let mut clock = PersistentClock::open(&active).unwrap();
    clock
        .advance(COMMANDS[0].key, COMMANDS[0].elapsed_ms)
        .unwrap();
    clock
        .advance_paused(COMMANDS[1].key, COMMANDS[1].elapsed_ms)
        .unwrap();
    let before = fs::read(&active).unwrap();

    let script=b"advance clock-original-step 100\npause clock-lost-pause 200\nadvance clock-subsequent-step 100\n";
    let run = |operation: &str, prefix: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_simumonde-clock"))
            .arg(operation)
            .arg(&active)
            .arg(&origin)
            .arg(prefix)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(script).unwrap();
        c.wait_with_output().unwrap()
    };
    let preview = run("script-reviewed-preview", "2");
    assert!(preview.status.success());
    assert!(String::from_utf8_lossy(&preview.stdout).contains(r#""outcome":"exact-prefix""#));
    assert_eq!(fs::read(&active).unwrap(), before);
    let rejected = run("script-reviewed-resume", "1");
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert_eq!(fs::read(&active).unwrap(), before);
    let completed = run("script-reviewed-resume", "2");
    assert!(completed.status.success());
    assert!(String::from_utf8_lossy(&completed.stdout).contains(r#""outcome":"published""#));
    let bytes = fs::read(&active).unwrap();
    let retried = run("script-reviewed-resume", "2");
    assert!(retried.status.success());
    assert!(String::from_utf8_lossy(&retried.stdout).contains(r#""outcome":"already-exact""#));
    assert_eq!(fs::read(&active).unwrap(), bytes);
}
