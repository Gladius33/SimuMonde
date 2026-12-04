use simumonde_core::{
    command_checkpoint::{CommandSession, TypedRecoveryFile, read_published_v2},
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ClockedExtensionError,
        ExtensionProcessor, ExtensionSchema, ExtensionSection, ExtensionSpec,
    },
    scheduler::Config,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const PHASE: u32 = 6;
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

static SCRATCH_ID: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let serial = SCRATCH_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "neutral-recovery-{}-{nonce}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn explicit_stage_requires_full_typed_validation_and_never_gains_authority() {
    let dir = Scratch::new();
    let live = dir.0.join("live");
    let missing = dir.0.join("missing");
    let stage = dir.0.join(".simumonde-stage-1-0");
    let foreign = dir.0.join("foreign");
    let unreceipted = dir.0.join("unreceipted");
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
    owner
        .submit(ClockedExtensionCommand {
            key: "neutral-recovery-key-0001",
            phase_id: PHASE,
            expected_revision: 0,
            elapsed_ms: 150.0,
            paused: false,
        })
        .unwrap();
    let (published, record) = read_published_v2(&live).unwrap();
    ClockedExtensionCheckpoint::create(
        &foreign,
        &SPECS,
        &seed,
        PHASE + 1,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap();
    // Equal valid state bytes but no receipts for nonzero revision: V2 is
    // checksum-valid yet inadmissible under the clocked extension history.
    CommandSession::create(&unreceipted, record.state).unwrap();
    assert!(matches!(
        ClockedExtensionCheckpoint::open(&unreceipted, &SPECS, PHASE, &PROCESSORS),
        Err(ClockedExtensionError::InvalidReceipt)
    ));

    let valid = TypedRecoveryFile::ValidState;
    for (candidate, expected) in [
        (&live, valid),
        (&foreign, TypedRecoveryFile::RejectedState),
        (&unreceipted, TypedRecoveryFile::RejectedState),
    ] {
        let staged_bytes = std::fs::read(candidate).unwrap();
        std::fs::write(&stage, &staged_bytes).unwrap();
        let inspected =
            ClockedExtensionCheckpoint::inspect_recovery(&live, &stage, &SPECS, PHASE, &PROCESSORS)
                .unwrap();
        assert_eq!((inspected.committed, inspected.staging), (valid, expected));
        let orphan = ClockedExtensionCheckpoint::inspect_recovery(
            &missing,
            &stage,
            &SPECS,
            PHASE,
            &PROCESSORS,
        )
        .unwrap();
        assert_eq!(
            (orphan.committed, orphan.staging),
            (TypedRecoveryFile::Missing, expected)
        );
        assert!(!missing.exists());
        assert_eq!(std::fs::read(&live).unwrap(), published);
        assert_eq!(std::fs::read(&stage).unwrap(), staged_bytes);
    }
}

#[test]
fn clocked_recovery_checks_application_invariant_on_the_same_decoded_bytes() {
    let dir = Scratch::new();
    let live = dir.0.join("live");
    let other = dir.0.join("other");
    let stage = dir.0.join(".simumonde-stage-22-0");
    let create = |path, value| {
        ClockedExtensionCheckpoint::create(
            path,
            &SPECS,
            &[ExtensionSection {
                schema: SCHEMA,
                payload: &[value],
            }],
            PHASE,
            &PROCESSORS,
            Config::default(),
        )
        .unwrap()
    };
    let mut live_owner = create(&live, 3);
    live_owner
        .submit(ClockedExtensionCommand {
            key: "neutral-recovery-binding-001",
            phase_id: PHASE,
            expected_revision: 0,
            elapsed_ms: 100.0,
            paused: false,
        })
        .unwrap();
    create(&other, 8);
    let stable = std::fs::read(&live).unwrap();
    let mismatched = std::fs::read(&other).unwrap();
    std::fs::write(&stage, &mismatched).unwrap();
    let report = ClockedExtensionCheckpoint::inspect_recovery_checked(
        &live,
        &stage,
        &SPECS,
        PHASE,
        &PROCESSORS,
        |clock, view| {
            assert!(view.step().is_none());
            u8::try_from(clock.counters.ticks + 3)
                .is_ok_and(|expected| view.get(SCHEMA) == Some(&[expected]))
        },
    )
    .unwrap();
    assert_eq!(report.committed, TypedRecoveryFile::ValidState);
    assert_eq!(report.staging, TypedRecoveryFile::RejectedState);
    assert_eq!(std::fs::read(&live).unwrap(), stable);
    assert_eq!(std::fs::read(&stage).unwrap(), mismatched);
}

#[test]
fn clocked_backup_checked_never_copies_an_application_mismatch() {
    let dir = Scratch::new();
    let source = dir.0.join("source");
    let destination = dir.0.join("destination");
    ClockedExtensionCheckpoint::create(
        &source,
        &SPECS,
        &[ExtensionSection {
            schema: SCHEMA,
            payload: &[9],
        }],
        PHASE,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap();
    let original = std::fs::read(&source).unwrap();
    let denied = ClockedExtensionCheckpoint::backup_checked(
        &source,
        &destination,
        &SPECS,
        PHASE,
        &PROCESSORS,
        |clock, view| {
            assert_eq!(clock.counters.ticks, 0);
            assert!(view.step().is_none());
            view.get(SCHEMA) == Some(&[3])
        },
    );
    assert!(matches!(
        denied,
        Err(ClockedExtensionError::RejectedApplicationState)
    ));
    assert!(!destination.exists());
    ClockedExtensionCheckpoint::backup_checked(
        &source,
        &destination,
        &SPECS,
        PHASE,
        &PROCESSORS,
        |clock, view| clock.counters.ticks == 0 && view.get(SCHEMA) == Some(&[9]),
    )
    .unwrap();
    assert_eq!(std::fs::read(source).unwrap(), original);
    assert_eq!(std::fs::read(destination).unwrap(), original);
}

#[test]
fn clocked_preview_returns_the_same_draft_without_a_write_or_receipt_reservation() {
    let dir = Scratch::new();
    let live = dir.0.join("live");
    let mut owner = ClockedExtensionCheckpoint::create(
        &live,
        &SPECS,
        &[ExtensionSection {
            schema: SCHEMA,
            payload: &[3],
        }],
        PHASE,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap();
    let initial = std::fs::read(&live).unwrap();
    let first = ClockedExtensionCommand {
        key: "preview-one-interval-001",
        expected_revision: 0,
        phase_id: PHASE,
        elapsed_ms: 150.0,
        paused: false,
    };
    let preview = owner.preview(first).unwrap();
    assert!(preview.would_publish);
    assert_eq!(preview.get(SCHEMA), Some(&[4][..]));
    assert_eq!(preview.clock.counters.debt_ms, 50.0);
    assert_eq!(std::fs::read(&live).unwrap(), initial);
    assert_eq!(owner.revision(), 0);
    use simumonde_core::command_transaction::CommandOutcome;
    assert_eq!(
        owner.submit(first).unwrap(),
        CommandOutcome::Applied(preview.receipt)
    );
    let second = ClockedExtensionCommand {
        key: "preview-one-interval-002",
        expected_revision: 1,
        elapsed_ms: 100.0,
        ..first
    };
    owner.submit(second).unwrap();
    let current = std::fs::read(&live).unwrap();
    let replay = owner.preview(first).unwrap();
    assert!(!replay.would_publish);
    assert_eq!(replay.receipt, preview.receipt);
    assert_eq!(replay.state_revision, 2);
    assert_eq!(replay.get(SCHEMA), Some(&[5][..]));
    assert!(
        owner
            .preview(ClockedExtensionCommand {
                elapsed_ms: 151.0,
                ..first
            })
            .is_err()
    );
    assert_eq!(std::fs::read(&live).unwrap(), current);
}
