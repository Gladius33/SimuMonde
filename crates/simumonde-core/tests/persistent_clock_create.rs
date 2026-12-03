use simumonde_core::command_checkpoint::{CheckpointError, CommandSession};
use simumonde_core::command_transaction::CommandOutcome;
use simumonde_core::scheduler::{Config, Counters, Error};
use simumonde_core::scheduler_checkpoint::{ClockError, PersistentClock};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-clock-create-{}-{}",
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

#[test]
fn no_clobber_clock_preserves_configuration_phase_and_receipts() {
    const KEY: &str = "clock-command-01";
    let dir = Scratch::new();
    let path = dir.0.join("clock");
    let config = Config {
        tick_ms: 50.0,
        max_catch_up: 2,
        max_gap_ms: 500.0,
        max_debt_ms: 200.0,
    };
    {
        let mut clock = PersistentClock::create(&path, config).unwrap();
        let initial = clock.status().unwrap();
        assert_eq!(initial.config.tick_ms, 50.0);
        assert_eq!(initial.config.max_catch_up, 2);
        assert_eq!(initial.config.max_gap_ms, 500.0);
        assert_eq!(initial.config.max_debt_ms, 200.0);
        assert_eq!(initial.counters, Counters::default());
        assert_eq!(
            clock.advance(KEY, 175.0).unwrap(),
            CommandOutcome::Applied(2)
        );
        assert_eq!(clock.status().unwrap().counters.debt_ms, 75.0);
    }
    let before = fs::read(&path).unwrap();
    assert!(matches!(PersistentClock::create(&path, Config::default()),
        Err(ClockError::Storage(CheckpointError::Io(e))) if e.kind() == ErrorKind::AlreadyExists));
    let mut clock = PersistentClock::open(&path).unwrap();
    let status = clock.status().unwrap();
    assert_eq!(status.config.tick_ms, 50.0);
    assert_eq!(status.counters.ticks, 2);
    assert_eq!(status.counters.debt_ms, 75.0);
    assert_eq!(
        clock.advance(KEY, 175.0).unwrap(),
        CommandOutcome::Replayed(2)
    );
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn invalid_config_or_unrelated_checkpoint_cannot_replace_a_file() {
    let dir = Scratch::new();
    let path = dir.0.join("clock");
    let invalid = Config {
        tick_ms: f64::NAN,
        ..Config::default()
    };
    assert!(matches!(
        PersistentClock::create(&path, invalid),
        Err(ClockError::Scheduler(Error::InvalidConfig))
    ));
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);

    CommandSession::create(&path, b"other simulation state".to_vec()).unwrap();
    let before = fs::read(&path).unwrap();
    assert!(matches!(
        PersistentClock::create(&path, invalid),
        Err(ClockError::Scheduler(Error::InvalidConfig))
    ));
    assert!(matches!(PersistentClock::create(&path, Config::default()),
        Err(ClockError::Storage(CheckpointError::Io(e))) if e.kind() == ErrorKind::AlreadyExists));
    assert!(matches!(
        PersistentClock::open(&path),
        Err(ClockError::InvalidState)
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
}
