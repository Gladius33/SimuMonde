use simumonde_core::{
    scheduler::Config,
    scheduler_checkpoint::{
        ClockReceiptQuery, PersistentClock, ReviewedClockScript, ReviewedScriptError,
    },
};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "simumonde-review-script-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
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
