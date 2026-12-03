use simumonde_core::command_checkpoint::{CheckpointError, STATE_LIMIT, load, save};
use simumonde_core::command_receipts::CommandReceipts;
use simumonde_core::command_transaction::{CommandOutcome, execute};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const KEY: &str = "increment-000001";
const DIGEST: [u8; 32] = [3; 32];
static NEXT: AtomicU64 = AtomicU64::new(0);

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-checkpoint-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn replacing_a_checkpoint_and_reopening_replays_without_writes() {
    let tmp = TestDirectory::new();
    let path = tmp.0.join("world.sm");
    let mut state = vec![1];
    let mut receipts = CommandReceipts::default();
    save(&path, &state, &receipts).unwrap();
    let result = execute(
        &mut state,
        &mut receipts,
        KEY,
        DIGEST,
        |s| {
            s[0] += 1;
            Ok::<_, ()>(s.clone())
        },
        |s, r| save(&path, s, r),
    )
    .unwrap();
    assert_eq!(result, CommandOutcome::Applied(vec![2]));
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 1);
    let mut reopened = load(&path).unwrap();
    assert_eq!(reopened.state, [2]);
    let replayed = execute(
        &mut reopened.state,
        &mut reopened.receipts,
        KEY,
        DIGEST,
        |_| -> Result<_, ()> { panic!("do not apply again") },
        |_, _| -> Result<(), ()> { panic!("do not write again") },
    )
    .unwrap();
    assert_eq!(replayed, CommandOutcome::Replayed(vec![2]));
    assert_eq!(reopened.state, [2]);
}

#[test]
fn oversized_save_preserves_previous_file_and_rename_failure_cleans_stage() {
    let tmp = TestDirectory::new();
    let path = tmp.0.join("world.sm");
    let receipts = CommandReceipts::default();
    save(&path, &[5], &receipts).unwrap();
    assert!(matches!(
        save(&path, &vec![0; STATE_LIMIT + 1], &receipts),
        Err(CheckpointError::TooLarge)
    ));
    assert_eq!(load(&path).unwrap().state, [5]);

    let blocked = tmp.0.join("not-a-file");
    fs::create_dir(&blocked).unwrap();
    assert!(matches!(
        save(&blocked, &[7], &receipts),
        Err(CheckpointError::Io(_))
    ));
    assert!(blocked.is_dir());
    assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 2);
}

#[test]
fn a_truncated_receipt_tail_does_not_return_a_partial_checkpoint() {
    let tmp = TestDirectory::new();
    let path = tmp.0.join("world.sm");
    let mut receipts = CommandReceipts::default();
    receipts.record_success(KEY, DIGEST, vec![8]).unwrap();
    save(&path, &[5], &receipts).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    bytes.pop();
    fs::write(&path, bytes).unwrap();
    assert!(matches!(load(&path), Err(CheckpointError::Receipts(_))));
}

// A subprocess executes only this test, then exits before another subprocess
// opens the same file. The parent does not hand over any in-memory state.
#[test]
#[ignore = "child of distinct_processes_replay_the_persisted_result"]
fn checkpoint_process_worker() {
    use simumonde_core::command_checkpoint::CommandSession;
    use simumonde_core::command_receipts::ReceiptError;
    use simumonde_core::command_transaction::CommandError;
    let Some(path) = std::env::var_os("SIMUMONDE_TEST_CHECKPOINT") else {
        return;
    };
    let mut session = CommandSession::open(&PathBuf::from(path)).unwrap();
    if std::env::var_os("SIMUMONDE_TEST_REPLAY").is_none() {
        assert_eq!(session.state(), [1]);
        let result = session
            .submit(KEY, DIGEST, |state| {
                state.push(2);
                Ok::<_, ()>(vec![19])
            })
            .unwrap();
        assert_eq!(result, CommandOutcome::Applied(vec![19]));
    } else {
        assert_eq!(session.state(), [1, 2]);
        let reply = session
            .submit(KEY, DIGEST, |_| -> Result<_, ()> {
                panic!("duplicate must not apply")
            })
            .unwrap();
        assert_eq!(reply, CommandOutcome::Replayed(vec![19]));
        let conflict = session.submit(KEY, [4; 32], |_| -> Result<_, ()> {
            panic!("conflict must not apply")
        });
        assert!(matches!(
            conflict,
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload))
        ));
        assert_eq!(session.state(), [1, 2]);
    }
}

#[test]
fn distinct_processes_replay_the_persisted_result() {
    let tmp = TestDirectory::new();
    let path = tmp.0.join("world.sm");
    save(&path, &[1], &CommandReceipts::default()).unwrap();
    for replay in [false, true] {
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        cmd.args(["--ignored", "--exact", "checkpoint_process_worker"]);
        cmd.env("SIMUMONDE_TEST_CHECKPOINT", &path)
            .env_remove("SIMUMONDE_TEST_REPLAY");
        if replay {
            cmd.env("SIMUMONDE_TEST_REPLAY", "1");
        }
        let output = cmd.output().unwrap();
        let log = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && log.contains("1 passed"), "{log}");
    }
    assert_eq!(load(&path).unwrap().state, [1, 2]);
}

#[test]
fn session_write_failure_does_not_change_live_state_or_consume_the_key() {
    use simumonde_core::command_checkpoint::CommandSession;
    use simumonde_core::command_receipts::RECEIPT_RESPONSE_LIMIT;
    use simumonde_core::command_transaction::CommandError;
    let tmp = TestDirectory::new();
    let path = tmp.0.join("world.sm");
    save(&path, &[1], &CommandReceipts::default()).unwrap();
    let mut session = CommandSession::open(&path).unwrap();
    let reply = session.submit(KEY, DIGEST, |state| {
        state.push(2);
        Ok::<_, ()>(vec![0; RECEIPT_RESPONSE_LIMIT + 1])
    });
    assert!(matches!(
        reply,
        Err(CommandError::Persist(CheckpointError::Receipts(_)))
    ));
    assert_eq!(session.state(), [1]);
    assert_eq!(load(&path).unwrap().state, [1]);
    let valid = session
        .submit(KEY, DIGEST, |state| {
            state.push(3);
            Ok::<_, ()>(vec![0])
        })
        .unwrap();
    assert_eq!(valid, CommandOutcome::Applied(vec![0]));
    assert_eq!(load(&path).unwrap().state, [1, 3]);
}

#[test]
fn persisted_simulation_clock_keeps_debt_without_advancing_twice() {
    use simumonde_core::command_receipts::ReceiptError;
    use simumonde_core::command_transaction::CommandError;
    use simumonde_core::scheduler::Config;
    use simumonde_core::scheduler_checkpoint::PersistentClock;
    let tmp = TestDirectory::new();
    let path = tmp.0.join("clock.sm");
    {
        let mut clock = PersistentClock::reset(&path, Config::default()).unwrap();
        assert_eq!(
            clock.advance(KEY, 650.0).unwrap(),
            CommandOutcome::Applied(4)
        );
        assert_eq!(clock.counters().unwrap().debt_ms, 250.0);
    }
    let mut reopened = PersistentClock::open(&path).unwrap();
    assert_eq!(
        reopened.advance(KEY, 650.0).unwrap(),
        CommandOutcome::Replayed(4)
    );
    assert!(matches!(
        reopened.advance(KEY, 651.0),
        Err(CommandError::Receipt(ReceiptError::ConflictingPayload))
    ));
    assert_eq!(reopened.counters().unwrap().ticks, 4);
    assert_eq!(
        reopened.advance("increment-000002", 50.0).unwrap(),
        CommandOutcome::Applied(3)
    );
    assert_eq!(reopened.counters().unwrap().ticks, 7);
    assert_eq!(reopened.counters().unwrap().debt_ms, 0.0);
}

#[test]
fn persistent_clock_refuses_invalid_state_and_durations() {
    use simumonde_core::scheduler::Config;
    use simumonde_core::scheduler_checkpoint::{ClockError, PersistentClock};
    let tmp = TestDirectory::new();
    let path = tmp.0.join("clock.sm");
    save(&path, b"wrong type", &CommandReceipts::default()).unwrap();
    assert!(matches!(
        PersistentClock::open(&path),
        Err(ClockError::InvalidState)
    ));
    let mut clock = PersistentClock::reset(&path, Config::default()).unwrap();
    let before = fs::read(&path).unwrap();
    assert!(clock.advance(KEY, f64::NAN).is_err());
    assert!(clock.advance(KEY, -1.0).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(
        clock.advance(KEY, -0.0).unwrap(),
        CommandOutcome::Applied(0)
    );
    assert_eq!(
        clock.advance(KEY, 0.0).unwrap(),
        CommandOutcome::Replayed(0)
    );
}

#[test]
fn persisted_pause_preserves_debt_and_resumes_after_reopening() {
    use simumonde_core::command_receipts::ReceiptError;
    use simumonde_core::command_transaction::CommandError;
    use simumonde_core::scheduler::{Config, Counters};
    use simumonde_core::scheduler_checkpoint::PersistentClock;
    const PAUSE: &str = "pause-0000000001";
    const RESUME: &str = "resume-000000001";

    let tmp = TestDirectory::new();
    let path = tmp.0.join("clock.sm");
    let paused;
    {
        let mut clock = PersistentClock::reset(&path, Config::default()).unwrap();
        assert_eq!(
            clock.advance(KEY, 650.0).unwrap(),
            CommandOutcome::Applied(4)
        );
        let before = clock.counters().unwrap();
        assert_eq!(before.debt_ms, 250.0);
        paused = Counters {
            last_batch: 0,
            ..before
        };
        assert_eq!(
            clock.advance_paused(PAUSE, 60_000.0).unwrap(),
            CommandOutcome::Applied(0)
        );
        assert_eq!(clock.counters().unwrap(), paused);
    }

    let mut clock = PersistentClock::open(&path).unwrap();
    assert_eq!(clock.counters().unwrap(), paused);
    let persisted = fs::read(&path).unwrap();
    assert_eq!(
        clock.advance_paused(PAUSE, 60_000.0).unwrap(),
        CommandOutcome::Replayed(0)
    );
    for (key, elapsed, paused) in [
        (PAUSE, 60_000.0, false),
        (PAUSE, 59_999.0, true),
        (KEY, 650.0, true),
    ] {
        let result = if paused {
            clock.advance_paused(key, elapsed)
        } else {
            clock.advance(key, elapsed)
        };
        assert!(matches!(
            result,
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload))
        ));
    }
    assert!(clock.advance_paused(RESUME, f64::INFINITY).is_err());
    assert_eq!(fs::read(&path).unwrap(), persisted);
    assert_eq!(
        clock.advance(RESUME, 50.0).unwrap(),
        CommandOutcome::Applied(3)
    );
    assert_eq!(clock.counters().unwrap().ticks, 7);
    assert_eq!(clock.counters().unwrap().debt_ms, 0.0);
}

#[test]
fn paused_support_keeps_original_advance_receipt_fingerprint() {
    use simumonde_core::scheduler::Config;
    use simumonde_core::scheduler_checkpoint::PersistentClock;
    let tmp = TestDirectory::new();
    let path = tmp.0.join("clock.sm");
    let mut clock = PersistentClock::reset(&path, Config::default()).unwrap();
    assert_eq!(
        clock.advance(KEY, 650.0).unwrap(),
        CommandOutcome::Applied(4)
    );

    let mut original_digest = [0; 32];
    original_digest[..8].copy_from_slice(b"SMCLCK01");
    original_digest[8..16].copy_from_slice(&650.0_f64.to_le_bytes());
    let saved = load(&path).unwrap();
    assert_eq!(
        saved.receipts.lookup(KEY, original_digest),
        Ok(Some(&4_u32.to_le_bytes().to_vec()))
    );
}
