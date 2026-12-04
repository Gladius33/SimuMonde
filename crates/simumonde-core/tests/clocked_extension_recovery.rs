use simumonde_core::{
    command_checkpoint::{CommandSession, TypedRecoveryFile, read_published_v2},
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ClockedExtensionError,
        ExtensionProcessor, ExtensionSchema, ExtensionSection, ExtensionSpec,
    },
    scheduler::Config,
};
use std::path::PathBuf;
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

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("neutral-recovery-{}-{nonce}", std::process::id()));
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
