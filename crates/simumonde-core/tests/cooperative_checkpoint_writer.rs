use simumonde_core::command_checkpoint::{CheckpointError, CheckpointWriter};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const LOCK_NAME: &str = ".simumonde-writer-lock";
static COUNTER: AtomicU64 = AtomicU64::new(0);

struct PrivateDirectory(PathBuf);

impl PrivateDirectory {
    fn create() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-cooperative-writer-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("test directory: {error}"),
            }
        }
    }
}

impl Drop for PrivateDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn writer_lock_is_stable_and_busy_until_the_owner_drops() {
    let dir = PrivateDirectory::create();
    let first = dir.0.join("first.sm");
    let other = dir.0.join("other.sm");
    fs::write(&first, [7]).unwrap();
    fs::write(&other, [9]).unwrap();
    let owner = CheckpointWriter::acquire(&first).unwrap();
    assert!(matches!(
        CheckpointWriter::acquire(&dir.0.join(".").join("first.sm")),
        Err(CheckpointError::WriterBusy)
    ));
    assert!(matches!(
        CheckpointWriter::acquire(&other),
        Err(CheckpointError::WriterBusy)
    ));
    assert_eq!(fs::read(&first).unwrap(), [7]);
    assert_eq!(fs::read(&other).unwrap(), [9]);
    let lock = dir.0.join(LOCK_NAME);
    assert_eq!(fs::metadata(&lock).unwrap().len(), 0);
    drop(owner);
    assert!(lock.exists());
    assert!(CheckpointWriter::acquire(&other).is_ok());
}

#[test]
fn writer_refuses_a_foreign_sidecar_without_truncating_it() {
    let dir = PrivateDirectory::create();
    let path = dir.0.join("first.sm");
    fs::write(&path, [7]).unwrap();
    let lock = dir.0.join(LOCK_NAME);
    fs::write(&lock, b"foreign").unwrap();
    assert!(matches!(
        CheckpointWriter::acquire(&path),
        Err(CheckpointError::InvalidPath)
    ));
    assert_eq!(fs::read(&lock).unwrap(), b"foreign");
    assert_eq!(fs::read(&path).unwrap(), [7]);
}

#[cfg(unix)]
#[test]
fn writer_rejects_checkpoint_and_sidecar_links() {
    use std::os::unix::fs::symlink;
    let dir = PrivateDirectory::create();
    let actual = dir.0.join("actual.sm");
    let alias = dir.0.join("alias.sm");
    fs::write(&actual, [7]).unwrap();
    symlink(&actual, &alias).unwrap();
    assert!(matches!(
        CheckpointWriter::acquire(&alias),
        Err(CheckpointError::InvalidPath)
    ));
    let lock = dir.0.join(LOCK_NAME);
    assert!(!lock.exists());
    let other = dir.0.join("foreign");
    fs::write(&other, []).unwrap();
    symlink(&other, &lock).unwrap();
    assert!(matches!(
        CheckpointWriter::acquire(&actual),
        Err(CheckpointError::InvalidPath)
    ));
    assert_eq!(fs::read(&actual).unwrap(), [7]);
    assert_eq!(fs::metadata(&other).unwrap().len(), 0);
}

#[test]
fn guarded_update_commits_only_an_explicit_replace() {
    use simumonde_core::command_checkpoint::{CheckpointChange, CommandSession};
    let dir = PrivateDirectory::create();
    let path = dir.0.join("checkpoint.sm");
    CommandSession::create_published(&path, vec![7]).unwrap();
    let original = fs::read(&path).unwrap();
    let mut writer = CheckpointWriter::acquire(&path).unwrap();
    assert_eq!(
        writer
            .update(|candidate| {
                candidate.state.push(9);
                Ok::<_, ()>(CheckpointChange::Keep(candidate.state.len()))
            })
            .unwrap(),
        2
    );
    assert_eq!(fs::read(&path).unwrap(), original);
    writer
        .update(|candidate| {
            candidate.state.push(9);
            candidate
                .receipts
                .record_success("writer-test-0001", [1; 32], vec![1])
                .unwrap();
            Ok::<_, ()>(CheckpointChange::Replace(()))
        })
        .unwrap();
    let restored = CommandSession::open(&path).unwrap();
    assert_eq!(restored.state(), [7, 9]);
    assert_eq!(
        restored.lookup_receipt("writer-test-0001", [1; 32]),
        Ok(Some(&[1][..]))
    );
}

#[test]
fn guarded_update_refuses_invalid_or_observably_replaced_source_and_keeps_failures_unpublished() {
    use simumonde_core::command_checkpoint::{
        CheckpointChange, CheckpointUpdateError, CommandSession, save,
    };
    use simumonde_core::command_receipts::CommandReceipts;
    let dir = PrivateDirectory::create();
    let path = dir.0.join("checkpoint.sm");
    CommandSession::create_published(&path, vec![7]).unwrap();
    let original = fs::read(&path).unwrap();
    let mut writer = CheckpointWriter::acquire(&path).unwrap();
    let declined = writer.update(|candidate| {
        candidate.state.clear();
        Err::<CheckpointChange<()>, _>("declined")
    });
    assert!(matches!(
        declined,
        Err(CheckpointUpdateError::Apply("declined"))
    ));
    assert_eq!(fs::read(&path).unwrap(), original);

    let changed = writer.update(|candidate| {
        // Simulate an existing, older tool which never acquired the lease.
        // Keep the state unchanged, but give that publication a new receipt.
        let mut receipts = CommandReceipts::default();
        receipts
            .record_success("external-test-0001", [1; 32], vec![7])
            .unwrap();
        save(&path, &[7], &receipts).unwrap();
        candidate.state.clear();
        Ok::<_, ()>(CheckpointChange::Replace(()))
    });
    assert!(matches!(
        changed,
        Err(CheckpointUpdateError::Checkpoint(
            CheckpointError::StalePublication
        ))
    ));
    let restored = CommandSession::open(&path).unwrap();
    assert_eq!(restored.state(), [7]);
    assert_eq!(
        restored.lookup_receipt("external-test-0001", [1; 32]),
        Ok(Some(&[7][..]))
    );

    fs::write(&path, b"not a checkpoint").unwrap();
    assert!(matches!(
        writer.update(|_| -> Result<CheckpointChange<()>, ()> {
            panic!("do not apply corrupt source")
        }),
        Err(CheckpointUpdateError::Checkpoint(
            CheckpointError::Malformed
        ))
    ));
    assert_eq!(fs::read(&path).unwrap(), b"not a checkpoint");
}

#[test]
fn guarded_expected_bytes_reject_a_stale_reference_before_staging() {
    use simumonde_core::command_checkpoint::{
        CheckpointChange, CheckpointUpdateError, CommandSession,
    };
    let dir = PrivateDirectory::create();
    let path = dir.0.join("checkpoint.sm");
    CommandSession::create_published(&path, vec![7]).unwrap();
    let before = fs::read(&path).unwrap();
    let mut writer = CheckpointWriter::acquire(&path).unwrap();
    writer
        .update_if_bytes_match(&before, |candidate| {
            candidate.state.push(9);
            Ok::<_, ()>(CheckpointChange::Replace(()))
        })
        .unwrap();
    let after = fs::read(&path).unwrap();
    let stale = writer.update_if_bytes_match(&before, |_| -> Result<CheckpointChange<()>, ()> {
        panic!("a stale reference must not invoke application")
    });
    assert!(matches!(
        stale,
        Err(CheckpointUpdateError::Checkpoint(
            CheckpointError::StalePublication
        ))
    ));
    assert_eq!(fs::read(&path).unwrap(), after);
    assert_eq!(CommandSession::open(&path).unwrap().state(), [7, 9]);
}

#[test]
fn cooperative_submission_rejects_busy_and_stale_owners_before_application() {
    use simumonde_core::{
        command_checkpoint::CommandSession,
        command_transaction::{CommandError, CommandOutcome},
    };
    let dir = PrivateDirectory::create();
    let path = dir.0.join("owner");
    let mut first = CommandSession::create_published(&path, vec![8]).unwrap();
    let mut stale = CommandSession::open(&path).unwrap();
    let lease = CheckpointWriter::acquire(&path).unwrap();
    let never = |_: &mut Vec<u8>| -> Result<Vec<u8>, ()> { panic!("command applied") };
    let key = "receipt-key-0001";
    assert!(matches!(
        stale.submit_cooperative(key, [1; 32], never),
        Err(CommandError::Persist(CheckpointError::WriterBusy))
    ));
    drop(lease);
    assert_eq!(
        first
            .submit_cooperative(key, [1; 32], |state| {
                state.push(2);
                Ok::<_, ()>(vec![3])
            })
            .unwrap(),
        CommandOutcome::Applied(vec![3]),
    );
    let committed = fs::read(&path).unwrap();
    assert!(matches!(
        stale.submit_cooperative(key, [1; 32], never),
        Err(CommandError::Persist(CheckpointError::StalePublication))
    ));
    assert_eq!(stale.state(), &[8]);
    let mut reopened = CommandSession::open(&path).unwrap();
    assert_eq!(
        reopened.submit_cooperative(key, [1; 32], never).unwrap(),
        CommandOutcome::Replayed(vec![3])
    );
    assert_eq!(fs::read(path).unwrap(), committed);
}

#[test]
fn exact_replacement_confirms_after_reopen_but_refuses_a_receipt_only_change() {
    use simumonde_core::command_checkpoint::{
        CommandSession, ExactReplacement, encode_v2, read_published_v2, save,
    };
    let dir = PrivateDirectory::create();
    let path = dir.0.join("checkpoint.sm");
    CommandSession::create_published(&path, vec![7]).unwrap();
    let (reference, mut replacement) = read_published_v2(&path).unwrap();
    replacement.state.push(9);
    replacement
        .receipts
        .record_success("exact-replace-01", [1; 32], vec![1])
        .unwrap();
    let expected = encode_v2(&replacement).unwrap();

    let mut writer = CheckpointWriter::acquire(&path).unwrap();
    assert_eq!(
        writer
            .replace_exact_or_confirm(&reference, &replacement)
            .unwrap(),
        ExactReplacement::Published
    );
    assert_eq!(fs::read(&path).unwrap(), expected);
    drop(writer);
    let mut writer = CheckpointWriter::acquire(&path).unwrap();
    assert_eq!(
        writer
            .replace_exact_or_confirm(&reference, &replacement)
            .unwrap(),
        ExactReplacement::AlreadyExact
    );
    drop(writer);

    let (_, mut later) = read_published_v2(&path).unwrap();
    later
        .receipts
        .record_success("exact-replace-02", [2; 32], vec![2])
        .unwrap();
    save(&path, &later.state, &later.receipts).unwrap();
    let later_bytes = fs::read(&path).unwrap();
    let mut writer = CheckpointWriter::acquire(&path).unwrap();
    assert!(matches!(
        writer.replace_exact_or_confirm(&reference, &replacement),
        Err(CheckpointError::StalePublication)
    ));
    assert_eq!(fs::read(&path).unwrap(), later_bytes);
}
