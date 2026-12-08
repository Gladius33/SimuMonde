use simumonde_core::{
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ClockedExtensionError,
        ClockedExtensionUpgradeError as UpgradeError, ClockedUpgradeDisposition,
        ExtensionConverter, ExtensionProcessor, ExtensionSchema, ExtensionSection, ExtensionSpec,
        ExtensionUpgradeError,
    },
    scheduler::Config,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const PHASE: u32 = 7;
const OLD: ExtensionSchema = ExtensionSchema {
    namespace: "demo.counter",
    version: 1,
};
const NEW: ExtensionSchema = ExtensionSchema { version: 2, ..OLD };
const KEPT: ExtensionSchema = ExtensionSchema {
    namespace: "demo.kept",
    version: 1,
};

const fn spec(schema: ExtensionSchema) -> ExtensionSpec {
    ExtensionSpec {
        schema,
        max_payload: 1,
        validate: |s| s.len() == 1,
    }
}

const SOURCE: [ExtensionSpec; 2] = [spec(OLD), spec(KEPT)];
const TARGET: [ExtensionSpec; 2] = [spec(KEPT), spec(NEW)];
const PROCESSORS: [ExtensionProcessor<&'static str>; 1] = [ExtensionProcessor {
    schema: OLD,
    process: |snapshot, draft| {
        let value = snapshot.get(OLD).ok_or("missing source")?[0];
        draft.extend(&[value + 1]).map_err(|_| "draft")
    },
}];
const TARGET_PROCESSORS: [ExtensionProcessor<&'static str>; 1] = [ExtensionProcessor {
    schema: NEW,
    process: |snapshot, draft| {
        let value = snapshot.get(NEW).ok_or("missing upgraded source")?[0];
        draft.extend(&[value + 1]).map_err(|_| "draft")
    },
}];
const CONVERT: [ExtensionConverter<&'static str>; 1] = [ExtensionConverter {
    from: OLD,
    to: NEW,
    convert: |snapshot, draft| {
        assert!(snapshot.step().is_none());
        let value = snapshot.get(OLD).ok_or("missing source")?[0];
        draft.extend(&[value + 10]).map_err(|_| "draft")
    },
}];
const BAD: [ExtensionConverter<&'static str>; 1] = [ExtensionConverter {
    from: OLD,
    to: NEW,
    convert: |_, _| Err("deliberate conversion refusal"),
}];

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
                "clocked-preview-{}-{nonce}-{suffix}",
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
fn rehearsal_matches_real_upgrade_clock_and_namespace_actions_without_publication() {
    let dir = Scratch::new();
    let live_path = dir.0.join("live");
    let new_path = dir.0.join("next");
    let mut live = ClockedExtensionCheckpoint::create(
        &live_path,
        &SOURCE,
        &[
            ExtensionSection {
                schema: OLD,
                payload: &[3],
            },
            ExtensionSection {
                schema: KEPT,
                payload: &[91],
            },
        ],
        PHASE,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap();
    let command = ClockedExtensionCommand {
        key: "neutral-preview-01",
        phase_id: PHASE,
        expected_revision: 0,
        elapsed_ms: 650.0,
        paused: false,
    };
    live.submit(command).unwrap();
    let before = std::fs::read(&live_path).unwrap();

    let preview = live
        .preview_upgrade(&TARGET, PHASE + 1, &TARGET_PROCESSORS, &CONVERT)
        .unwrap();
    assert_eq!(preview.target_phase, PHASE + 1);
    assert_eq!(preview.next_revision, 0);
    assert_eq!(preview.clock.counters.ticks, 4);
    assert_eq!(preview.clock.counters.debt_ms, 250.0);
    assert_eq!(
        preview
            .sections
            .iter()
            .map(|section| (section.schema, section.disposition))
            .collect::<Vec<_>>(),
        [
            (NEW, ClockedUpgradeDisposition::Converted),
            (KEPT, ClockedUpgradeDisposition::Kept)
        ]
    );
    let mut names: Vec<_> = std::fs::read_dir(&dir.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, [".simumonde-writer-lock", "live"]);
    let lease = std::fs::symlink_metadata(dir.0.join(".simumonde-writer-lock")).unwrap();
    assert!(lease.is_file() && lease.len() == 0);
    assert_eq!(std::fs::read(&live_path).unwrap(), before);
    assert!(matches!(
        live.preview_upgrade(&TARGET, PHASE, &TARGET_PROCESSORS, &CONVERT),
        Err(UpgradeError::NonIncreasingPhase)
    ));
    assert!(matches!(
        live.preview_upgrade(&[spec(NEW)], PHASE + 1, &TARGET_PROCESSORS, &CONVERT),
        Err(UpgradeError::Sections(
            ExtensionUpgradeError::DifferentNamespaces
        ))
    ));
    assert!(matches!(
        live.preview_upgrade(&TARGET, PHASE + 1, &TARGET_PROCESSORS, &BAD),
        Err(UpgradeError::Sections(ExtensionUpgradeError::Converter {
            error: "deliberate conversion refusal",
            ..
        }))
    ));
    assert!(matches!(
        live.upgrade_to(&new_path, &TARGET, PHASE + 1, &TARGET_PROCESSORS, &BAD),
        Err(UpgradeError::Sections(ExtensionUpgradeError::Converter {
            error: "deliberate conversion refusal",
            ..
        }))
    ));
    assert!(!new_path.exists());
    let upgraded = live
        .upgrade_to(&new_path, &TARGET, PHASE + 1, &TARGET_PROCESSORS, &CONVERT)
        .unwrap();
    assert_eq!(upgraded.revision(), preview.next_revision);
    assert_eq!(
        upgraded.clock_status().unwrap().counters,
        preview.clock.counters
    );
    assert_eq!(upgraded.get(NEW), Some(&[17][..]));
    assert_eq!(upgraded.get(KEPT), Some(&[91][..]));
    assert_eq!(std::fs::read(&live_path).unwrap(), before);

    let stale = ClockedExtensionCheckpoint::open(&live_path, &SOURCE, PHASE, &PROCESSORS).unwrap();
    live.submit(ClockedExtensionCommand {
        key: "neutral-preview-02",
        expected_revision: 1,
        ..command
    })
    .unwrap();
    let newer = std::fs::read(&live_path).unwrap();
    assert!(matches!(
        stale.preview_upgrade(&TARGET, PHASE + 1, &TARGET_PROCESSORS, &CONVERT),
        Err(UpgradeError::Clocked(ClockedExtensionError::StaleOwner))
    ));
    assert_eq!(std::fs::read(&live_path).unwrap(), newer);
}
