use simumonde_core::extension_checkpoint::{
    ExtensionCheckpoint, ExtensionCheckpointError as Error, ExtensionConverter, ExtensionDraft,
    ExtensionSchema, ExtensionSection, ExtensionSnapshot, ExtensionSpec,
    ExtensionUpgradeError as UpgradeError,
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
const CHILD: &str = "SIMUMONDE_EXTENSION_UPGRADE_TEST_PATH";

const COUNTER1: ExtensionSchema = ExtensionSchema {
    namespace: "demo.counter",
    version: 1,
};
const COUNTER2: ExtensionSchema = ExtensionSchema {
    version: 2,
    ..COUNTER1
};
const HISTORY1: ExtensionSchema = ExtensionSchema {
    namespace: "demo.history",
    version: 1,
};
const HISTORY4: ExtensionSchema = ExtensionSchema {
    version: 4,
    ..HISTORY1
};
const NOTE: ExtensionSchema = ExtensionSchema {
    namespace: "demo.note",
    version: 1,
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-extension-upgrade-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("extension upgrade fixture: {error}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn old_specs() -> [ExtensionSpec; 3] {
    [
        ExtensionSpec {
            schema: NOTE,
            max_payload: 8,
            validate: |s| !s.is_empty(),
        },
        ExtensionSpec {
            schema: COUNTER1,
            max_payload: 2,
            validate: |s| s.len() == 2,
        },
        ExtensionSpec {
            schema: HISTORY1,
            max_payload: 2,
            validate: |s| s.len() == 2,
        },
    ]
}

fn new_specs() -> [ExtensionSpec; 3] {
    [
        ExtensionSpec {
            schema: HISTORY4,
            max_payload: 4,
            validate: |s| s.len() == 4 && s[0] == 2,
        },
        old_specs()[0],
        ExtensionSpec {
            schema: COUNTER2,
            max_payload: 4,
            validate: |s| s.len() == 4,
        },
    ]
}

fn row(schema: ExtensionSchema, payload: &[u8]) -> ExtensionSection<'_> {
    ExtensionSection { schema, payload }
}

fn seed() -> [ExtensionSection<'static>; 3] {
    [
        row(HISTORY1, &[7, 9]),
        row(NOTE, b"neutral"),
        row(COUNTER1, &[5, 0]),
    ]
}

fn counter(old: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), &'static str> {
    let count = u32::from(u16::from_le_bytes(
        old.get(COUNTER1).unwrap().try_into().unwrap(),
    ));
    assert!(old.get(COUNTER2).is_none());
    output
        .extend(&count.to_le_bytes())
        .map_err(|_| "counter length")
}

fn history(old: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), &'static str> {
    let prior = old.get(HISTORY1).ok_or("missing history")?;
    let count = old.get(COUNTER1).ok_or("missing old counter")?;
    output
        .extend(&[2, prior[0], prior[1], count[0]])
        .map_err(|_| "history length")
}

fn converters() -> [ExtensionConverter<&'static str>; 2] {
    [
        ExtensionConverter {
            from: HISTORY1,
            to: HISTORY4,
            convert: history,
        },
        ExtensionConverter {
            from: COUNTER1,
            to: COUNTER2,
            convert: counter,
        },
    ]
}

#[test]
fn fresh_process_opens_only_the_approved_new_manifest() {
    if let Some(path) = std::env::var_os(CHILD) {
        let path = PathBuf::from(path);
        assert!(matches!(
            ExtensionCheckpoint::open(&path, &old_specs()),
            Err(Error::SchemaMismatch)
        ));
        let opened = ExtensionCheckpoint::open(&path, &new_specs()).unwrap();
        assert_eq!(opened.get(COUNTER2), Some(&[5, 0, 0, 0][..]));
        assert_eq!(opened.get(HISTORY4), Some(&[2, 7, 9, 5][..]));
        assert_eq!(opened.get(NOTE), Some(&b"neutral"[..]));
        assert_eq!(opened.get(HISTORY1), None);
    }
}

#[test]
fn explicit_upgrade_creates_byte_identical_owner_and_preserves_every_source_byte() {
    let tmp = Temp::new();
    let source = tmp.0.join("old");
    let destination = tmp.0.join("new");
    let direct = tmp.0.join("direct");
    let permuted = tmp.0.join("permuted");
    let old = ExtensionCheckpoint::create(&source, &old_specs(), &seed()).unwrap();
    let old_bytes = fs::read(&source).unwrap();
    assert!(matches!(
        ExtensionCheckpoint::open(&source, &new_specs()),
        Err(Error::SchemaMismatch)
    ));
    assert_eq!(fs::read(&source).unwrap(), old_bytes);

    let upgraded = old
        .upgrade_to(&destination, &new_specs(), &converters())
        .unwrap();
    assert_eq!(upgraded.get(NOTE), old.get(NOTE));
    assert_eq!(old.get(COUNTER1), Some(&[5, 0][..]));
    assert_eq!(fs::read(&source).unwrap(), old_bytes);
    let canonical = fs::read(&destination).unwrap();
    drop(upgraded);

    let mut reversed = converters();
    reversed.reverse();
    let mut manifest = new_specs();
    manifest.reverse();
    old.upgrade_to(&permuted, &manifest, &reversed).unwrap();
    ExtensionCheckpoint::create(
        &direct,
        &new_specs(),
        &[
            row(COUNTER2, &[5, 0, 0, 0]),
            row(NOTE, b"neutral"),
            row(HISTORY4, &[2, 7, 9, 5]),
        ],
    )
    .unwrap();
    assert_eq!(fs::read(&permuted).unwrap(), canonical);
    assert_eq!(fs::read(&direct).unwrap(), canonical);

    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "fresh_process_opens_only_the_approved_new_manifest",
        ])
        .env(CHILD, &destination)
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "stdout: {:?}; stderr: {:?}",
        child.stdout,
        child.stderr
    );
    assert_eq!(fs::read(&destination).unwrap(), canonical);
    assert_eq!(fs::read(&source).unwrap(), old_bytes);
}

fn missing_approval_must_not_run(
    _: ExtensionSnapshot<'_>,
    _: &mut ExtensionDraft,
) -> Result<(), &'static str> {
    panic!("invalid or stale manifest must fail before invoking converter")
}

fn fail_history(_: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), &'static str> {
    output.extend(&[2]).unwrap();
    Err("later converter rejected state")
}

#[test]
fn later_converter_or_retained_section_failure_publishes_neither_source_nor_target() {
    let tmp = Temp::new();
    let source = tmp.0.join("old");
    let output = tmp.0.join("not-created");
    let old = ExtensionCheckpoint::create(&source, &old_specs(), &seed()).unwrap();
    let before = fs::read(&source).unwrap();
    let mut approved = converters();
    approved[0].convert = fail_history;
    assert!(matches!(
        old.upgrade_to(&output, &new_specs(), &approved),
        Err(UpgradeError::Converter {
            from: HISTORY1,
            to: HISTORY4,
            error: "later converter rejected state"
        })
    ));
    assert!(!output.exists());

    let mut invalid_note = new_specs();
    invalid_note[1].validate = |s| s == b"other";
    assert!(matches!(
        old.upgrade_to(&output, &invalid_note, &converters()),
        Err(UpgradeError::Checkpoint(Error::InvalidPayload))
    ));
    assert!(!output.exists());
    assert_eq!(fs::read(&source).unwrap(), before);
    assert_eq!(old.get(NOTE), Some(&b"neutral"[..]));
    assert_eq!(old.get(HISTORY1), Some(&[7, 9][..]));
}

#[test]
fn missing_foreign_mismatch_downgrade_and_existing_destination_refuse_before_callbacks() {
    let tmp = Temp::new();
    let source = tmp.0.join("source");
    let missing = tmp.0.join("missing");
    let occupied = tmp.0.join("occupied");
    fs::write(&occupied, b"other-owner").unwrap();
    let old = ExtensionCheckpoint::create(&source, &old_specs(), &seed()).unwrap();
    let before = fs::read(&source).unwrap();
    let mut approved = converters();
    approved[0].convert = missing_approval_must_not_run;
    approved[1].convert = missing_approval_must_not_run;

    assert!(matches!(
        old.upgrade_to(&missing, &new_specs(), &approved[1..]),
        Err(UpgradeError::MissingConverter(HISTORY4))
    ));
    assert!(matches!(
        old.upgrade_to(&missing, &new_specs()[1..], &approved),
        Err(UpgradeError::DifferentNamespaces)
    ));
    assert!(matches!(
        old.upgrade_to(&missing, &old_specs(), &approved),
        Err(UpgradeError::NoSchemaChange)
    ));
    assert!(old.upgrade_to(&source, &new_specs(), &approved).is_err());
    assert!(old.upgrade_to(&occupied, &new_specs(), &approved).is_err());
    assert_eq!(fs::read(&occupied).unwrap(), b"other-owner");

    approved[0].to = COUNTER2;
    assert!(matches!(
        old.upgrade_to(&missing, &new_specs(), &approved),
        Err(UpgradeError::UnapprovedPair { .. })
    ));
    approved[0].to = HISTORY4;
    approved[0].from = ExtensionSchema {
        namespace: "foreign.history",
        ..HISTORY1
    };
    assert!(matches!(
        old.upgrade_to(&missing, &new_specs(), &approved),
        Err(UpgradeError::Checkpoint(Error::UnknownNamespace))
    ));
    assert!(!missing.exists());
    assert_eq!(fs::read(&source).unwrap(), before);
    let new_file = tmp.0.join("genuine-new");
    let upgraded = old
        .upgrade_to(&new_file, &new_specs(), &converters())
        .unwrap();
    assert!(matches!(
        upgraded.upgrade_to(&missing, &old_specs(), &approved),
        Err(UpgradeError::InvalidVersionOrder)
    ));
    assert!(!missing.exists());
}

#[test]
fn a_new_source_owner_invalidates_outstanding_migration_arguments() {
    let tmp = Temp::new();
    let source = tmp.0.join("source");
    let missing = tmp.0.join("missing");
    let mut current = ExtensionCheckpoint::create(&source, &old_specs(), &seed()).unwrap();
    let stale = ExtensionCheckpoint::open(&source, &old_specs()).unwrap();
    current
        .replace(&[
            row(NOTE, b"updated"),
            row(COUNTER1, &[5, 0]),
            row(HISTORY1, &[7, 9]),
        ])
        .unwrap();
    let published = fs::read(&source).unwrap();
    let mut approved = converters();
    approved[0].convert = missing_approval_must_not_run;
    approved[1].convert = missing_approval_must_not_run;
    assert!(matches!(
        stale.upgrade_to(&missing, &new_specs(), &approved),
        Err(UpgradeError::Checkpoint(Error::StaleOwner))
    ));
    assert!(!missing.exists());
    assert_eq!(fs::read(&source).unwrap(), published);
}
