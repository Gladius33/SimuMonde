use simumonde_core::{
    command_checkpoint,
    command_receipts::{CommandReceipts, ReceiptError},
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ExtensionCheckpoint, ExtensionCheckpointError, ExtensionDraft, ExtensionPhaseCommand,
        ExtensionPhaseReceipt, ExtensionProcessor, ExtensionSchema, ExtensionSection,
        ExtensionSnapshot, ExtensionSpec, ReceiptedExtensionCheckpoint, ReceiptedPhaseError,
    },
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
const CHILD_PATH: &str = "SIMUMONDE_EXTENSION_RECEIPT_TEST_PATH";
const CHILD_MODE: &str = "SIMUMONDE_EXTENSION_RECEIPT_TEST_MODE";
const KEY: &str = "neutral-phase-0001";
const OTHER: &str = "neutral-phase-0002";
const PHASE: u32 = 41;
const COUNTER: ExtensionSchema = ExtensionSchema {
    namespace: "demo.counter",
    version: 3,
};
const SIGNAL: ExtensionSchema = ExtensionSchema {
    namespace: "demo.signal",
    version: 1,
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-extension-receipt-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("extension receipt fixture: {error}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn specs() -> [ExtensionSpec; 2] {
    [
        ExtensionSpec {
            schema: SIGNAL,
            max_payload: 4,
            validate: |s| s.len() == 4,
        },
        ExtensionSpec {
            schema: COUNTER,
            max_payload: 2,
            validate: |s| s.len() == 2,
        },
    ]
}

fn seed() -> [ExtensionSection<'static>; 2] {
    [
        ExtensionSection {
            schema: COUNTER,
            payload: &[5, 0],
        },
        ExtensionSection {
            schema: SIGNAL,
            payload: &[1, 0, 2, 0],
        },
    ]
}

fn signal(snapshot: ExtensionSnapshot<'_>, draft: &mut ExtensionDraft) -> Result<(), &'static str> {
    draft
        .extend(&snapshot.get(SIGNAL).unwrap()[2..])
        .map_err(|_| "signal length")?;
    draft
        .extend(snapshot.get(COUNTER).unwrap())
        .map_err(|_| "signal length")
}
fn counter(
    snapshot: ExtensionSnapshot<'_>,
    draft: &mut ExtensionDraft,
) -> Result<(), &'static str> {
    let count = u16::from_le_bytes(snapshot.get(COUNTER).unwrap().try_into().unwrap());
    let last = u16::from_le_bytes(snapshot.get(SIGNAL).unwrap()[2..].try_into().unwrap());
    let next = count.checked_add(last).ok_or("count overflow")?;
    draft
        .extend(&next.to_le_bytes())
        .map_err(|_| "counter length")
}
fn must_not_run(_: ExtensionSnapshot<'_>, _: &mut ExtensionDraft) -> Result<(), &'static str> {
    panic!("retained replay or stale command called a processor")
}
fn processors() -> [ExtensionProcessor<&'static str>; 2] {
    [
        ExtensionProcessor {
            schema: SIGNAL,
            process: signal,
        },
        ExtensionProcessor {
            schema: COUNTER,
            process: counter,
        },
    ]
}
fn command(key: &str, expected_revision: u64) -> ExtensionPhaseCommand<'_> {
    ExtensionPhaseCommand {
        key,
        phase_id: PHASE,
        expected_revision,
    }
}

#[test]
fn subprocess_handles_an_explicit_native_lost_reply_fixture() {
    let Some(path) = std::env::var_os(CHILD_PATH) else {
        return;
    };
    let path = PathBuf::from(path);
    let mut plan = processors();
    let mode = std::env::var(CHILD_MODE).unwrap();
    if mode == "retry" {
        for processor in &mut plan {
            processor.process = must_not_run;
        }
    }
    let mut owner = ReceiptedExtensionCheckpoint::open(&path, &specs(), PHASE, &plan).unwrap();
    let receipt = ExtensionPhaseReceipt {
        revision: 1,
        changed: true,
    };
    if mode == "retry" {
        assert_eq!(
            owner.submit(command(KEY, 0)).unwrap(),
            CommandOutcome::Replayed(receipt)
        );
        assert!(matches!(
            owner.submit(command(KEY, 1)),
            Err(ReceiptedPhaseError::Receipt(
                ReceiptError::ConflictingPayload
            ))
        ));
        assert!(matches!(
            owner.submit(command(OTHER, 0)),
            Err(ReceiptedPhaseError::StaleRevision)
        ));
    } else {
        assert_eq!(
            owner.submit(command(KEY, 0)).unwrap(),
            CommandOutcome::Applied(receipt)
        );
        // No user-facing receipt is delivered; the next process must recover it.
    }
}

#[test]
fn native_restart_returns_exact_retained_result_without_reapplying_either_component() {
    let dir = Temp::new();
    let source = dir.0.join("lost-reply");
    let direct = dir.0.join("direct");
    let plan = processors();
    let old =
        ReceiptedExtensionCheckpoint::create(&source, &specs(), &seed(), PHASE, &plan).unwrap();
    let mut direct =
        ReceiptedExtensionCheckpoint::create(&direct, &specs(), &seed(), PHASE, &plan).unwrap();
    assert!(matches!(
        ExtensionCheckpoint::open(&source, &specs()),
        Err(ExtensionCheckpointError::Malformed)
    ));

    let child = |mode: &str| {
        let result = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "subprocess_handles_an_explicit_native_lost_reply_fixture",
            ])
            .env(CHILD_PATH, &source)
            .env(CHILD_MODE, mode)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "stdout: {:?}; stderr: {:?}",
            result.stdout,
            result.stderr
        );
    };
    child("apply");
    let committed = fs::read(&source).unwrap();
    assert_eq!(
        direct.submit(command(KEY, 0)).unwrap(),
        CommandOutcome::Applied(ExtensionPhaseReceipt {
            revision: 1,
            changed: true
        })
    );
    assert_eq!(command_checkpoint::load(&source).unwrap().receipts.len(), 1);
    // A session that was already open before the child cannot write now.
    let mut stale = old;
    assert!(matches!(
        stale.submit(command(OTHER, 0)),
        Err(ReceiptedPhaseError::Checkpoint(
            ExtensionCheckpointError::StaleOwner
        ))
    ));
    child("retry");
    assert_eq!(fs::read(&source).unwrap(), committed);
    let mut reopened = ReceiptedExtensionCheckpoint::open(&source, &specs(), PHASE, &plan).unwrap();
    assert_eq!(reopened.revision(), 1);
    assert_eq!(reopened.get(COUNTER), Some(&[7, 0][..]));
    assert_eq!(reopened.get(SIGNAL), Some(&[2, 0, 5, 0][..]));

    let second = ExtensionPhaseReceipt {
        revision: 2,
        changed: true,
    };
    assert_eq!(
        reopened.submit(command(OTHER, 1)).unwrap(),
        CommandOutcome::Applied(second)
    );
    assert_eq!(
        direct.submit(command(OTHER, 1)).unwrap(),
        CommandOutcome::Applied(second)
    );
    let before_replay = fs::read(&source).unwrap();
    assert_eq!(
        reopened.submit(command(KEY, 0)).unwrap(),
        CommandOutcome::Replayed(ExtensionPhaseReceipt {
            revision: 1,
            changed: true
        })
    );
    assert_eq!(before_replay, fs::read(&source).unwrap());
    assert_eq!(reopened.get(COUNTER), Some(&[12, 0][..]));
    assert_eq!(reopened.get(SIGNAL), Some(&[5, 0, 7, 0][..]));
    let direct_path = dir.0.join("direct");
    assert_eq!(fs::read(&direct_path).unwrap(), before_replay);
}

fn fail_signal(_: ExtensionSnapshot<'_>, _: &mut ExtensionDraft) -> Result<(), &'static str> {
    Err("later component")
}

#[test]
fn typed_history_and_phase_registration_refuse_foreign_or_failed_candidates() {
    let dir = Temp::new();
    let source = dir.0.join("source");
    let plain = dir.0.join("plain");
    let bad = dir.0.join("bad-history");
    let mut plan = processors();
    plan[0].process = fail_signal;
    let mut owner =
        ReceiptedExtensionCheckpoint::create(&source, &specs(), &seed(), PHASE, &plan).unwrap();
    let original = fs::read(&source).unwrap();
    assert!(matches!(
        owner.submit(command(KEY, 0)),
        Err(ReceiptedPhaseError::Phase(_))
    ));
    assert_eq!(owner.revision(), 0);
    assert_eq!(owner.get(COUNTER), Some(&[5, 0][..]));
    assert_eq!(fs::read(&source).unwrap(), original);
    assert!(
        command_checkpoint::load(&source)
            .unwrap()
            .receipts
            .is_empty()
    );
    assert!(matches!(
        ReceiptedExtensionCheckpoint::open(&source, &specs(), PHASE + 1, &plan),
        Err(ReceiptedPhaseError::WrongPhase)
    ));
    assert!(matches!(
        ReceiptedExtensionCheckpoint::open(&source, &specs(), PHASE, &plan[..1]),
        Err(ReceiptedPhaseError::WrongPhase)
    ));
    ExtensionCheckpoint::create(&plain, &specs(), &seed()).unwrap();
    assert!(ReceiptedExtensionCheckpoint::open(&plain, &specs(), PHASE, &plan).is_err());
    let candidate = command_checkpoint::load(&source).unwrap();
    let mut generic = CommandReceipts::default();
    generic.record_success(KEY, [7; 32], vec![1]).unwrap();
    let mut wrong_history = candidate.state;
    wrong_history[16..24].copy_from_slice(&1u64.to_le_bytes());
    command_checkpoint::save(&bad, &wrong_history, &generic).unwrap();
    assert!(matches!(
        ReceiptedExtensionCheckpoint::open(&bad, &specs(), PHASE, &plan),
        Err(ReceiptedPhaseError::InvalidReceipt)
    ));
}

fn keep_counter(
    snapshot: ExtensionSnapshot<'_>,
    draft: &mut ExtensionDraft,
) -> Result<(), &'static str> {
    draft
        .extend(snapshot.get(COUNTER).unwrap())
        .map_err(|_| "counter length")
}
fn keep_signal(
    snapshot: ExtensionSnapshot<'_>,
    draft: &mut ExtensionDraft,
) -> Result<(), &'static str> {
    draft
        .extend(snapshot.get(SIGNAL).unwrap())
        .map_err(|_| "signal length")
}

#[test]
fn unchanged_success_still_has_a_receipt_and_forgotten_old_revisions_never_apply() {
    use simumonde_core::command_receipts::RECEIPT_LIMIT;
    let dir = Temp::new();
    let source = dir.0.join("owner");
    let far = dir.0.join("bounded-retention");
    let mut plan = processors();
    plan[0].process = keep_signal;
    plan[1].process = keep_counter;
    let mut owner =
        ReceiptedExtensionCheckpoint::create(&source, &specs(), &seed(), PHASE, &plan).unwrap();
    let empty = command_checkpoint::load(&source).unwrap().state;
    let unchanged = ExtensionPhaseReceipt {
        revision: 1,
        changed: false,
    };
    assert_eq!(
        owner.submit(command(KEY, 0)).unwrap(),
        CommandOutcome::Applied(unchanged)
    );
    assert_eq!(
        owner.submit(command(KEY, 0)).unwrap(),
        CommandOutcome::Replayed(unchanged)
    );

    // Construct an exact V2 checkpoint representing a quiescent window of
    // unchanged phases; use the actual native bounded receipt store to evict.
    let mut state = empty;
    let final_revision = RECEIPT_LIMIT as u64 + 1;
    state[16..24].copy_from_slice(&final_revision.to_le_bytes());
    let mut receipts = CommandReceipts::default();
    for previous in 0..final_revision {
        let key = if previous == 0 {
            KEY.to_owned()
        } else {
            format!("neutral-history-{previous:04}")
        };
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(b"SMEXREQ1");
        digest[8..12].copy_from_slice(&PHASE.to_le_bytes());
        digest[12..20].copy_from_slice(&previous.to_le_bytes());
        let mut reply = (previous + 1).to_le_bytes().to_vec();
        reply.push(0);
        receipts.record_success(&key, digest, reply).unwrap();
    }
    assert_eq!(receipts.len(), RECEIPT_LIMIT);
    command_checkpoint::save(&far, &state, &receipts).unwrap();
    let before = fs::read(&far).unwrap();
    let mut plan = processors();
    for processor in &mut plan {
        processor.process = must_not_run;
    }
    let mut reopened = ReceiptedExtensionCheckpoint::open(&far, &specs(), PHASE, &plan).unwrap();
    assert!(matches!(
        reopened.submit(command(KEY, 0)),
        Err(ReceiptedPhaseError::StaleRevision)
    ));
    assert_eq!(
        reopened.submit(command("neutral-history-0001", 1)).unwrap(),
        CommandOutcome::Replayed(ExtensionPhaseReceipt {
            revision: 2,
            changed: false
        })
    );
    assert_eq!(fs::read(&far).unwrap(), before);
}
