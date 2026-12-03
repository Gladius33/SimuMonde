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
