use simumonde_core::extension_checkpoint::{
    ExtensionCheckpoint, ExtensionCheckpointError as Error, ExtensionDraft, ExtensionPhaseError,
    ExtensionProcessor, ExtensionSchema, ExtensionSection, ExtensionSnapshot, ExtensionSpec,
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
const CHILD_PATH: &str = "SIMUMONDE_NEUTRAL_EXTENSION_PHASE_TEST_PATH";
const COUNTER: ExtensionSchema = ExtensionSchema {
    namespace: "demo.counter",
    version: 3,
};
const SIGNAL: ExtensionSchema = ExtensionSchema {
    namespace: "demo.moving-signal",
    version: 1,
};
const NOTE: ExtensionSchema = ExtensionSchema {
    namespace: "demo.note",
    version: 5,
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-extension-phase-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("extension phase temp directory: {error}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn spec() -> [ExtensionSpec; 3] {
    [
        ExtensionSpec {
            schema: SIGNAL,
            max_payload: 4,
            validate: |s| s.len() == 4 && s[2..] != [0, 0],
        },
        ExtensionSpec {
            schema: NOTE,
            max_payload: 8,
            validate: |s| !s.is_empty(),
        },
        ExtensionSpec {
            schema: COUNTER,
            max_payload: 2,
            validate: |s| s.len() == 2,
        },
    ]
}

fn seed() -> [ExtensionSection<'static>; 3] {
    [
        ExtensionSection {
            schema: NOTE,
            payload: b"neutral",
        },
        ExtensionSection {
            schema: SIGNAL,
            payload: &[1, 0, 2, 0],
        },
        ExtensionSection {
            schema: COUNTER,
            payload: &[5, 0],
        },
    ]
}

fn counter_read(view: ExtensionSnapshot<'_>, row: &mut ExtensionDraft) -> Result<(), &'static str> {
    let count = u16::from_le_bytes(view.get(COUNTER).unwrap().try_into().unwrap());
    let signal = view.get(SIGNAL).unwrap();
    let previous_sample = u16::from_le_bytes(signal[2..].try_into().unwrap());
    let changed = count
        .checked_add(previous_sample)
        .ok_or("counter overflow")?;
    row.extend(&changed.to_le_bytes())
        .map_err(|_| "counter length")
}

fn shift_signal(view: ExtensionSnapshot<'_>, row: &mut ExtensionDraft) -> Result<(), &'static str> {
    let signal = view.get(SIGNAL).unwrap();
    row.extend(&signal[2..]).map_err(|_| "signal length")?;
    row.extend(view.get(COUNTER).unwrap())
        .map_err(|_| "signal length")
}

fn processors() -> [ExtensionProcessor<&'static str>; 2] {
    [
        ExtensionProcessor {
            schema: SIGNAL,
            process: shift_signal,
        },
        ExtensionProcessor {
            schema: COUNTER,
            process: counter_read,
        },
    ]
}

#[test]
fn subprocess_extends_an_explicit_native_owner() {
    // When run by Cargo normally this does nothing; the parent test
    // provides the exact, fresh fixture path to two separate child processes.
    if let Some(path) = std::env::var_os(CHILD_PATH) {
        let mut owner = ExtensionCheckpoint::open(&PathBuf::from(path), &spec()).unwrap();
        assert!(owner.process(&processors()).unwrap());
    }
}

#[test]
fn same_snapshot_phase_is_exact_across_fresh_processes_and_registration_orders() {
    let dir = Temp::new();
    let split = dir.0.join("split");
    let direct = dir.0.join("direct");
    ExtensionCheckpoint::create(&split, &spec(), &seed()).unwrap();
    let mut reversed_manifest = spec();
    reversed_manifest.reverse();
    let mut owner = ExtensionCheckpoint::create(&direct, &reversed_manifest, &seed()).unwrap();
    let mut reversed_processors = processors();
    reversed_processors.reverse();
    for (count, samples) in [(7u16, [2, 0, 5, 0]), (12, [5, 0, 7, 0])] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "subprocess_extends_an_explicit_native_owner"])
            .env(CHILD_PATH, &split)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "stdout: {:?}; stderr: {:?}",
            output.stdout,
            output.stderr
        );
        assert!(owner.process(&reversed_processors).unwrap());
        assert_eq!(fs::read(&direct).unwrap(), fs::read(&split).unwrap());
        let reopened = ExtensionCheckpoint::open(&split, &spec()).unwrap();
        assert_eq!(reopened.get(COUNTER), Some(count.to_le_bytes().as_slice()));
        assert_eq!(reopened.get(SIGNAL), Some(samples.as_slice()));
        assert_eq!(reopened.get(NOTE), Some(b"neutral".as_slice()));
    }
}

fn fail_counter(_: ExtensionSnapshot<'_>, _: &mut ExtensionDraft) -> Result<(), &'static str> {
    Err("first in canonical phase")
}

fn fail_signal(_: ExtensionSnapshot<'_>, row: &mut ExtensionDraft) -> Result<(), &'static str> {
    row.extend(&[2, 0]).unwrap();
    Err("later component failed")
}

fn invalid_signal(_: ExtensionSnapshot<'_>, row: &mut ExtensionDraft) -> Result<(), &'static str> {
    row.extend(&[1, 0, 0, 0]).unwrap();
    Ok(())
}

fn oversized_signal(
    _: ExtensionSnapshot<'_>,
    row: &mut ExtensionDraft,
) -> Result<(), &'static str> {
    row.extend(&[1, 0, 2, 0]).unwrap();
    let _ignored = row.extend(&[0]); // a valid prefix is not a valid complete draft
    Ok(())
}

#[test]
fn later_error_validator_rejection_and_ignored_overflow_leave_all_bytes_unchanged() {
    let dir = Temp::new();
    let path = dir.0.join("owner");
    let mut owner = ExtensionCheckpoint::create(&path, &spec(), &seed()).unwrap();
    let before = fs::read(&path).unwrap();

    let mut rows = processors();
    rows[0].process = fail_signal;
    assert!(matches!(
        owner.process(&rows),
        Err(ExtensionPhaseError::Source {
            schema: SIGNAL,
            error: "later component failed"
        })
    ));
    rows[1].process = fail_counter;
    assert!(matches!(
        owner.process(&rows),
        Err(ExtensionPhaseError::Source {
            schema: COUNTER,
            error: "first in canonical phase"
        })
    ));
    rows[1].process = counter_read;
    rows[0].process = invalid_signal;
    assert!(matches!(
        owner.process(&rows),
        Err(ExtensionPhaseError::Checkpoint(Error::InvalidPayload))
    ));
    rows[0].process = oversized_signal;
    assert!(matches!(
        owner.process(&rows),
        Err(ExtensionPhaseError::Checkpoint(Error::TooLarge))
    ));
    assert_eq!(owner.get(COUNTER), Some(&[5, 0][..]));
    assert_eq!(owner.get(SIGNAL), Some(&[1, 0, 2, 0][..]));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(owner.process(&processors()).unwrap());
}

fn must_not_run(_: ExtensionSnapshot<'_>, _: &mut ExtensionDraft) -> Result<(), &'static str> {
    panic!("preflight refusal must not run a processor")
}

#[test]
fn foreign_duplicate_schema_mismatch_and_stale_owner_refuse_before_callbacks() {
    let dir = Temp::new();
    let path = dir.0.join("owner");
    let mut owner = ExtensionCheckpoint::create(&path, &spec(), &seed()).unwrap();
    let mut stale = ExtensionCheckpoint::open(&path, &spec()).unwrap();
    let mut rows = processors();
    rows[1].process = must_not_run;
    rows[0].schema = ExtensionSchema {
        namespace: "other.component",
        version: 1,
    };
    assert!(matches!(
        owner.process(&rows),
        Err(ExtensionPhaseError::Checkpoint(Error::UnknownNamespace))
    ));
    rows[0].schema = ExtensionSchema {
        version: 2,
        ..SIGNAL
    };
    assert!(matches!(
        owner.process(&rows),
        Err(ExtensionPhaseError::Checkpoint(Error::SchemaMismatch))
    ));
    rows[0].schema = COUNTER;
    assert!(matches!(
        owner.process(&rows),
        Err(ExtensionPhaseError::Checkpoint(Error::DuplicateNamespace))
    ));

    owner.process(&processors()).unwrap();
    let published = fs::read(&path).unwrap();
    rows[0].schema = SIGNAL;
    assert!(matches!(
        stale.process(&rows),
        Err(ExtensionPhaseError::Checkpoint(Error::StaleOwner))
    ));
    assert_eq!(stale.get(COUNTER), Some(&[5, 0][..]));
    assert_eq!(fs::read(&path).unwrap(), published);
}

#[test]
fn individually_valid_drafts_can_still_fail_the_combined_budget_atomically() {
    use simumonde_core::extension_checkpoint::MAX_SECTION_BYTES;
    let dir = Temp::new();
    let path = dir.0.join("owner");
    let schemas = ["demo.a", "demo.b", "demo.c", "demo.d"].map(|namespace| ExtensionSchema {
        namespace,
        version: 1,
    });
    let specs = schemas.map(|schema| ExtensionSpec {
        schema,
        max_payload: MAX_SECTION_BYTES,
        validate: |_| true,
    });
    let initial = schemas.map(|schema| ExtensionSection {
        schema,
        payload: &[1],
    });
    let mut owner = ExtensionCheckpoint::create(&path, &specs, &initial).unwrap();
    let before = fs::read(&path).unwrap();
    let processors = schemas.map(|schema| ExtensionProcessor {
        schema,
        // Small slices fill each draft to the individual cap.
        process: |_, draft| {
            for _ in 0..MAX_SECTION_BYTES / 1024 {
                draft.extend(&[0; 1024])?;
            }
            Ok::<_, Error>(())
        },
    });
    assert!(matches!(
        owner.process(&processors),
        Err(ExtensionPhaseError::Checkpoint(Error::TooLarge))
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
    for schema in schemas {
        assert_eq!(owner.get(schema), Some(&[1][..]));
    }
}
