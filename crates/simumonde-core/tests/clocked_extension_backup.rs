use simumonde_core::{
    command_checkpoint::{CommandSession, read_published_v2},
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ClockedExtensionError,
        ClockedExtensionReceipt, ExtensionProcessor, ExtensionSchema, ExtensionSection,
        ExtensionSpec,
    },
    scheduler::Config,
};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const PHASE: u32 = 8;
const SCHEMA: ExtensionSchema = ExtensionSchema {
    namespace: "neutral.byte",
    version: 1,
};
const SPECS: [ExtensionSpec; 1] = [ExtensionSpec {
    schema: SCHEMA,
    max_payload: 1,
    validate: |bytes| bytes.len() == 1,
}];
const PROCESSORS: [ExtensionProcessor<()>; 1] = [ExtensionProcessor {
    schema: SCHEMA,
    process: |view, output| {
        output
            .extend(&[view.get(SCHEMA).ok_or(())?[0] + 1])
            .map_err(|_| ())
    },
}];
const REQUEST: ClockedExtensionCommand<'static> = ClockedExtensionCommand {
    key: "neutral-backup-key-0001",
    phase_id: PHASE,
    expected_revision: 0,
    elapsed_ms: 650.0,
    paused: false,
};
const RECEIPT: ClockedExtensionReceipt = ClockedExtensionReceipt {
    revision: 1,
    clock_ticks: 4,
    batch: 4,
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        // Windows clock granularity can give several parallel tests the
        // same timestamp. Reserve names atomically, never reopen an existing directory.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "neutral-backup-{}-{nonce}-{sequence}",
                std::process::id()
            ));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("cannot create isolated backup test directory: {error}"),
            }
        }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "subprocess entry point"]
fn reopen_backup_in_independent_process() {
    let path = PathBuf::from(std::env::var_os("SIMUMONDE_CLOCKED_BACKUP_CHILD").unwrap());
    let mut copy = ClockedExtensionCheckpoint::open(&path, &SPECS, PHASE, &PROCESSORS).unwrap();
    let before = std::fs::read(&path).unwrap();
    assert_eq!(copy.revision(), 1);
    assert_eq!(copy.clock_status().unwrap().counters.debt_ms, 250.0);
    assert_eq!(copy.get(SCHEMA), Some(&[7][..]));
    assert_eq!(
        copy.submit(REQUEST).unwrap(),
        CommandOutcome::Replayed(RECEIPT)
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn exact_validated_backup_reopens_with_debt_and_replays_without_clobbering() {
    let dir = Scratch::new();
    let live = dir.0.join("live");
    let backup = dir.0.join("backup");
    let wrong = dir.0.join("wrong-profile");
    let bad = dir.0.join("bad-history");
    let unused = dir.0.join("unused");
    let seed = [ExtensionSection {
        schema: SCHEMA,
        payload: &[3],
    }];
    let mut owner = ClockedExtensionCheckpoint::create(
        &live,
        &SPECS,
        &seed,
        PHASE,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap();
    assert_eq!(
        owner.submit(REQUEST).unwrap(),
        CommandOutcome::Applied(RECEIPT)
    );
    let (bytes, record) = read_published_v2(&live).unwrap();
    ClockedExtensionCheckpoint::create(
        &wrong,
        &SPECS,
        &seed,
        PHASE + 1,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap();
    CommandSession::create(&bad, record.state).unwrap();
    assert!(matches!(
        ClockedExtensionCheckpoint::backup(&wrong, &unused, &SPECS, PHASE, &PROCESSORS),
        Err(ClockedExtensionError::WrongPhase)
    ));
    assert!(matches!(
        ClockedExtensionCheckpoint::backup(&bad, &unused, &SPECS, PHASE, &PROCESSORS),
        Err(ClockedExtensionError::InvalidReceipt)
    ));
    assert!(!unused.exists());
    ClockedExtensionCheckpoint::backup(&live, &backup, &SPECS, PHASE, &PROCESSORS).unwrap();
    assert_eq!(std::fs::read(&backup).unwrap(), bytes);
    std::fs::write(&unused, b"preserve me").unwrap();
    assert!(
        ClockedExtensionCheckpoint::backup(&live, &unused, &SPECS, PHASE, &PROCESSORS).is_err()
    );
    assert_eq!(std::fs::read(&unused).unwrap(), b"preserve me");
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "reopen_backup_in_independent_process",
        ])
        .env("SIMUMONDE_CLOCKED_BACKUP_CHILD", &backup)
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
    assert_eq!(std::fs::read(&live).unwrap(), bytes);
    assert_eq!(std::fs::read(&backup).unwrap(), bytes);
}

#[test]
fn export_snapshot_refuses_stale_owner_and_preserves_receipted_bytes() {
    let dir = Scratch::new();
    let live = dir.0.join("export-source");
    let seed = [ExtensionSection {
        schema: SCHEMA,
        payload: &[3],
    }];
    let mut owner = ClockedExtensionCheckpoint::create(
        &live,
        &SPECS,
        &seed,
        PHASE,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap();
    let stale = ClockedExtensionCheckpoint::open(&live, &SPECS, PHASE, &PROCESSORS).unwrap();
    owner.submit(REQUEST).unwrap();
    let bytes = owner.export_snapshot().unwrap();
    assert_eq!(bytes, std::fs::read(&live).unwrap());
    assert_eq!(read_published_v2(&live).unwrap().1.receipts.len(), 1);
    assert!(matches!(
        stale.export_snapshot(),
        Err(ClockedExtensionError::StaleOwner)
    ));
    assert_eq!(std::fs::read(&live).unwrap(), bytes);
}

#[test]
fn receive_exact_snapshot_without_source_and_resume_to_identical_bytes() {
    let dir = Scratch::new();
    let live = dir.0.join("sender");
    let recipient = dir.0.join("receiver");
    let seed = [ExtensionSection {
        schema: SCHEMA,
        payload: &[3],
    }];
    let mut sender = ClockedExtensionCheckpoint::create(
        &live,
        &SPECS,
        &seed,
        PHASE,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap();
    sender.submit(REQUEST).unwrap();
    let bytes = sender.export_snapshot().unwrap();
    let next = ClockedExtensionCommand {
        key: "neutral-transfer-next-0002",
        expected_revision: 1,
        elapsed_ms: 50.0,
        ..REQUEST
    };
    let expected = sender.submit(next).unwrap();
    let expected_bytes = sender.export_snapshot().unwrap();
    drop(sender);
    std::fs::remove_file(&live).unwrap();

    let mut malformed = bytes.clone();
    *malformed.last_mut().unwrap() ^= 1;
    assert!(
        ClockedExtensionCheckpoint::receive_snapshot(
            &recipient,
            &malformed,
            &SPECS,
            PHASE,
            &PROCESSORS,
        )
        .is_err()
    );
    assert!(matches!(
        ClockedExtensionCheckpoint::receive_snapshot(
            &recipient,
            &bytes,
            &SPECS,
            PHASE + 1,
            &PROCESSORS,
        ),
        Err(ClockedExtensionError::WrongPhase)
    ));
    assert!(!recipient.exists());
    let owner = ClockedExtensionCheckpoint::receive_snapshot(
        &recipient,
        &bytes,
        &SPECS,
        PHASE,
        &PROCESSORS,
    )
    .unwrap();
    assert_eq!(owner.export_snapshot().unwrap(), bytes);
    drop(owner);
    let mut resumed =
        ClockedExtensionCheckpoint::open(&recipient, &SPECS, PHASE, &PROCESSORS).unwrap();
    assert_eq!(
        resumed.submit(REQUEST).unwrap(),
        CommandOutcome::Replayed(RECEIPT)
    );
    assert_eq!(resumed.export_snapshot().unwrap(), bytes);
    assert_eq!(resumed.submit(next).unwrap(), expected);
    assert_eq!(resumed.export_snapshot().unwrap(), expected_bytes);
    assert!(
        ClockedExtensionCheckpoint::receive_snapshot(
            &recipient,
            &bytes,
            &SPECS,
            PHASE,
            &PROCESSORS,
        )
        .is_err()
    );
    assert_eq!(std::fs::read(&recipient).unwrap(), expected_bytes);
}

#[test]
fn receive_checked_rejects_valid_older_snapshot_and_wrong_host_state() {
    let dir = Scratch::new();
    let live = dir.0.join("checked-source");
    let recipient = dir.0.join("checked-target");
    let seed = [ExtensionSection {
        schema: SCHEMA,
        payload: &[3],
    }];
    let mut sender = ClockedExtensionCheckpoint::create(
        &live,
        &SPECS,
        &seed,
        PHASE,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap();
    let old = sender.export_snapshot().unwrap();
    sender.submit(REQUEST).unwrap();
    let now = sender.export_snapshot().unwrap();
    let expected =
        |revision,
         clock: simumonde_core::scheduler::SchedulerSnapshot,
         extensions: simumonde_core::extension_checkpoint::ExtensionSnapshot<'_>| {
            revision == 1
                && clock.counters.ticks == 4
                && clock.counters.debt_ms == 250.0
                && extensions.get(SCHEMA) == Some(&[7][..])
                && extensions.step().is_none()
        };
    assert!(matches!(
        ClockedExtensionCheckpoint::receive_snapshot_checked(
            &recipient,
            &old,
            &SPECS,
            PHASE,
            &PROCESSORS,
            expected,
        ),
        Err(ClockedExtensionError::RejectedApplicationState)
    ));
    assert!(matches!(
        ClockedExtensionCheckpoint::receive_snapshot_checked(
            &recipient,
            &now,
            &SPECS,
            PHASE,
            &PROCESSORS,
            |_, _, view| view.get(SCHEMA) == Some(&[8][..]),
        ),
        Err(ClockedExtensionError::RejectedApplicationState)
    ));
    assert!(!recipient.exists());
    let owner = ClockedExtensionCheckpoint::receive_snapshot_checked(
        &recipient,
        &now,
        &SPECS,
        PHASE,
        &PROCESSORS,
        expected,
    )
    .unwrap();
    assert_eq!(owner.export_snapshot().unwrap(), now);
}

#[test]
fn immutable_snapshot_derivation_matches_live_commit_and_preserves_receipt_replay() {
    let dir = Scratch::new();
    let live = dir.0.join("live");
    let seed = [ExtensionSection {
        schema: SCHEMA,
        payload: &[3],
    }];
    let mut owner = ClockedExtensionCheckpoint::create(
        &live,
        &SPECS,
        &seed,
        PHASE,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap();
    let before = owner.export_snapshot().unwrap();
    let derive = |bytes: &[u8], command, cap| {
        ClockedExtensionCheckpoint::derive_snapshot_checked(
            bytes,
            &SPECS,
            PHASE,
            &PROCESSORS,
            command,
            |_, _, view| view.get(SCHEMA).is_some_and(|values| values[0] <= cap),
        )
    };
    assert!(matches!(
        derive(&before, REQUEST, 6),
        Err(ClockedExtensionError::RejectedApplicationState)
    ));
    assert!(matches!(
        derive(
            &before,
            ClockedExtensionCommand {
                expected_revision: 1,
                ..REQUEST
            },
            7
        ),
        Err(ClockedExtensionError::StaleRevision)
    ));
    let next = derive(&before, REQUEST, 7).unwrap();
    assert_eq!(next.outcome, CommandOutcome::Applied(RECEIPT));
    assert_eq!(owner.export_snapshot().unwrap(), before);
    assert_eq!(owner.submit(REQUEST).unwrap(), next.outcome);
    assert_eq!(owner.export_snapshot().unwrap(), next.bytes);
    let replay = derive(&next.bytes, REQUEST, 7).unwrap();
    assert_eq!(replay.outcome, CommandOutcome::Replayed(RECEIPT));
    assert_eq!(replay.bytes, next.bytes);
    assert!(matches!(
        derive(
            &next.bytes,
            ClockedExtensionCommand {
                elapsed_ms: 651.0,
                ..REQUEST
            },
            7
        ),
        Err(ClockedExtensionError::Receipt(_))
    ));
}
