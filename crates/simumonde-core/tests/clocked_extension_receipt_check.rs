use simumonde_core::{
    command_checkpoint::{CommandSession, read_published_v2},
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ClockedExtensionError,
        ClockedExtensionReceipt, ClockedExtensionReceiptCheck, ExtensionProcessor, ExtensionSchema,
        ExtensionSection, ExtensionSpec,
    },
    scheduler::{Config, Error},
    scheduler_checkpoint::ClockError,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const PHASE: u32 = 7;
const SCHEMA: ExtensionSchema = ExtensionSchema {
    namespace: "demo.count",
    version: 1,
};
const SPECS: [ExtensionSpec; 1] = [ExtensionSpec {
    schema: SCHEMA,
    max_payload: 1,
    validate: |s| s.len() == 1,
}];
const PROCESSORS: [ExtensionProcessor<()>; 1] = [ExtensionProcessor {
    schema: SCHEMA,
    process: |snapshot, draft| {
        let value = snapshot.get(SCHEMA).ok_or(())?[0];
        draft.extend(&[value + 1]).map_err(|_| ())
    },
}];
const FIRST: ClockedExtensionCommand<'static> = ClockedExtensionCommand {
    phase_id: PHASE,
    expected_revision: 0,
    key: "neutral-check-key-01",
    elapsed_ms: 650.0,
    paused: false,
};
const PAUSED: ClockedExtensionCommand<'static> = ClockedExtensionCommand {
    expected_revision: 1,
    key: "neutral-check-key-02",
    elapsed_ms: 0.0,
    paused: true,
    ..FIRST
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..64 {
            let suffix = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "neutral-receipt-check-{}-{nonce}-{suffix}",
                std::process::id()
            ));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(error) => panic!("create test scratch: {error}"),
            }
        }
        panic!("no available test scratch")
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn query_returns_original_typed_receipt_without_mutating_a_backed_up_owner() {
    use ClockedExtensionReceiptCheck::{Conflict, Matched, UnknownOrEvicted};

    let dir = Scratch::new();
    let live = dir.0.join("live");
    let backup = dir.0.join("backup");
    let bad = dir.0.join("invalid");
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
    let original = ClockedExtensionReceipt {
        revision: 1,
        clock_ticks: 4,
        batch: 4,
    };
    let paused = ClockedExtensionReceipt {
        revision: 2,
        clock_ticks: 4,
        batch: 0,
    };
    assert_eq!(
        owner.submit(FIRST).unwrap(),
        CommandOutcome::Applied(original)
    );
    assert_eq!(
        owner.submit(PAUSED).unwrap(),
        CommandOutcome::Applied(paused)
    );
    drop(owner);
    ClockedExtensionCheckpoint::backup(&live, &backup, &SPECS, PHASE, &PROCESSORS).unwrap();

    let (saved, state) = read_published_v2(&backup).unwrap();
    CommandSession::create(&bad, state.state).unwrap();
    let reopened = ClockedExtensionCheckpoint::open(&backup, &SPECS, PHASE, &PROCESSORS).unwrap();
    assert_eq!(reopened.revision(), 2);
    assert_eq!(reopened.clock_status().unwrap().counters.debt_ms, 250.0);
    let check = |command| {
        ClockedExtensionCheckpoint::check_receipt(&backup, &SPECS, PHASE, &PROCESSORS, command)
    };
    assert_eq!(check(FIRST).unwrap(), Matched(original));
    assert_eq!(check(PAUSED).unwrap(), Matched(paused));
    assert_eq!(
        check(ClockedExtensionCommand {
            elapsed_ms: -0.0,
            ..PAUSED
        })
        .unwrap(),
        Matched(paused)
    );
    for command in [
        ClockedExtensionCommand {
            elapsed_ms: 651.0,
            ..FIRST
        },
        ClockedExtensionCommand {
            expected_revision: 2,
            ..FIRST
        },
        ClockedExtensionCommand {
            paused: true,
            ..FIRST
        },
    ] {
        assert_eq!(check(command).unwrap(), Conflict);
    }
    assert_eq!(
        check(ClockedExtensionCommand {
            key: "neutral-unknown-key-01",
            ..FIRST
        })
        .unwrap(),
        UnknownOrEvicted,
    );
    assert!(matches!(
        check(ClockedExtensionCommand {
            phase_id: PHASE + 1,
            ..FIRST
        }),
        Err(ClockedExtensionError::WrongPhase),
    ));
    assert!(matches!(
        ClockedExtensionCheckpoint::check_receipt(
            &backup,
            &SPECS,
            PHASE + 1,
            &PROCESSORS,
            ClockedExtensionCommand {
                phase_id: PHASE + 1,
                ..FIRST
            },
        ),
        Err(ClockedExtensionError::WrongPhase),
    ));
    assert!(matches!(
        check(ClockedExtensionCommand {
            elapsed_ms: f64::NAN,
            ..FIRST
        }),
        Err(ClockedExtensionError::Clock(ClockError::Scheduler(
            Error::InvalidTimestamp
        ))),
    ));
    assert!(matches!(
        check(ClockedExtensionCommand {
            key: "too-short",
            ..FIRST
        }),
        Err(ClockedExtensionError::Receipt(_)),
    ));
    assert!(matches!(
        ClockedExtensionCheckpoint::check_receipt(&bad, &SPECS, PHASE, &PROCESSORS, FIRST),
        Err(ClockedExtensionError::InvalidReceipt),
    ));
    // Matching phase and processor mask are insufficient; the manifest
    // must validate the actual saved section schema as well.
    let foreign_schema = ExtensionSchema {
        namespace: "demo.foreign",
        ..SCHEMA
    };
    let foreign_specs = [ExtensionSpec {
        schema: foreign_schema,
        ..SPECS[0]
    }];
    let foreign_processors = [ExtensionProcessor {
        schema: foreign_schema,
        process: PROCESSORS[0].process,
    }];
    assert!(matches!(
        ClockedExtensionCheckpoint::check_receipt(
            &backup,
            &foreign_specs,
            PHASE,
            &foreign_processors,
            FIRST,
        ),
        Err(ClockedExtensionError::Checkpoint(_)),
    ));
    assert_eq!(std::fs::read(&live).unwrap(), saved);
    assert_eq!(std::fs::read(&backup).unwrap(), saved);
}
