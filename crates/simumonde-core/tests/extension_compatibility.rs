//! Defensive native compatibility checks, no parser probing beyond these
//! tiny, known neutral fixtures.
use simumonde_core::{
    command_checkpoint,
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ExtensionCheckpoint,
        ExtensionConverter, ExtensionDraft, ExtensionPhaseCommand, ExtensionProcessor,
        ExtensionSchema, ExtensionSection, ExtensionSnapshot, ExtensionSpec,
        ReceiptedExtensionCheckpoint,
    },
    scheduler::Config,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
const CHILD_DIR: &str = "SIMUMONDE_EXTENSION_COMPAT_TEST_DIR";
const OLD_PHASE: u32 = 31;
const NEW_PHASE: u32 = 32;
const LOW: ExtensionSchema = ExtensionSchema {
    namespace: "demo.counter",
    version: 1,
};
const HIGH: ExtensionSchema = ExtensionSchema { version: 2, ..LOW };
const SIGNAL: ExtensionSchema = ExtensionSchema {
    namespace: "demo.signal",
    version: 1,
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-extension-compatibility-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("extension compatibility fixture: {error}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Profile {
    Plain,
    Receipted,
    Clocked,
    Migrated,
}

impl Profile {
    const ALL: [Self; 4] = [Self::Plain, Self::Receipted, Self::Clocked, Self::Migrated];

    fn path(self, root: &Path) -> PathBuf {
        root.join(match self {
            Self::Plain => "plain",
            Self::Receipted => "receipted",
            Self::Clocked => "clocked",
            Self::Migrated => "migrated",
        })
    }

    fn accepts(self, path: &Path) -> bool {
        match self {
            Self::Plain => ExtensionCheckpoint::open(path, &specs(LOW)).is_ok(),
            Self::Receipted => {
                ReceiptedExtensionCheckpoint::open(path, &specs(LOW), OLD_PHASE, &plan(LOW)).is_ok()
            }
            Self::Clocked => {
                ClockedExtensionCheckpoint::open(path, &specs(LOW), OLD_PHASE, &plan(LOW)).is_ok()
            }
            Self::Migrated => {
                ClockedExtensionCheckpoint::open(path, &specs(HIGH), NEW_PHASE, &plan(HIGH)).is_ok()
            }
        }
    }
}

fn specs(schema: ExtensionSchema) -> [ExtensionSpec; 2] {
    [
        ExtensionSpec {
            schema: SIGNAL,
            max_payload: 4,
            validate: |s| s.len() == 4,
        },
        if schema == LOW {
            ExtensionSpec {
                schema,
                max_payload: 2,
                validate: |s| s.len() == 2,
            }
        } else {
            ExtensionSpec {
                schema,
                max_payload: 4,
                validate: |s| s.len() == 4,
            }
        },
    ]
}

fn seed() -> [ExtensionSection<'static>; 2] {
    [
        ExtensionSection {
            schema: LOW,
            payload: &[5, 0],
        },
        ExtensionSection {
            schema: SIGNAL,
            payload: &[1, 0, 2, 0],
        },
    ]
}

fn low(snapshot: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), ()> {
    let count = u16::from_le_bytes(snapshot.get(LOW).unwrap().try_into().unwrap());
    output.extend(&(count + 1).to_le_bytes()).map_err(|_| ())
}
fn high(snapshot: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), ()> {
    let count = u32::from_le_bytes(snapshot.get(HIGH).unwrap().try_into().unwrap());
    output.extend(&(count + 1).to_le_bytes()).map_err(|_| ())
}
fn signal(snapshot: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), ()> {
    output.extend(snapshot.get(SIGNAL).unwrap()).map_err(|_| ())
}

fn plan(schema: ExtensionSchema) -> [ExtensionProcessor<()>; 2] {
    [
        ExtensionProcessor {
            schema,
            process: if schema == LOW { low } else { high },
        },
        ExtensionProcessor {
            schema: SIGNAL,
            process: signal,
        },
    ]
}

fn clock_command(phase: u32, revision: u64) -> ClockedExtensionCommand<'static> {
    ClockedExtensionCommand {
        key: "neutral-compat-001",
        phase_id: phase,
        expected_revision: revision,
        elapsed_ms: 150.0,
        paused: false,
    }
}

fn fixtures(root: &Path) {
    let old_plan = plan(LOW);
    let new_plan = plan(HIGH);
    ExtensionCheckpoint::create(&Profile::Plain.path(root), &specs(LOW), &seed()).unwrap();
    let mut receipted = ReceiptedExtensionCheckpoint::create(
        &Profile::Receipted.path(root),
        &specs(LOW),
        &seed(),
        OLD_PHASE,
        &old_plan,
    )
    .unwrap();
    receipted
        .submit(ExtensionPhaseCommand {
            key: "neutral-compat-001",
            phase_id: OLD_PHASE,
            expected_revision: 0,
        })
        .unwrap();

    let mut clocked = ClockedExtensionCheckpoint::create(
        &Profile::Clocked.path(root),
        &specs(LOW),
        &seed(),
        OLD_PHASE,
        &old_plan,
        Config::default(),
    )
    .unwrap();
    clocked.submit(clock_command(OLD_PHASE, 0)).unwrap();
    let mut migrated = clocked
        .upgrade_to(
            &Profile::Migrated.path(root),
            &specs(HIGH),
            NEW_PHASE,
            &new_plan,
            &[ExtensionConverter {
                from: LOW,
                to: HIGH,
                convert: |snapshot, output| {
                    let value = u16::from_le_bytes(snapshot.get(LOW).unwrap().try_into().unwrap());
                    output
                        .extend(&u32::from(value).to_le_bytes())
                        .map_err(|_| ())
                },
            }],
        )
        .unwrap();
    migrated.submit(clock_command(NEW_PHASE, 0)).unwrap();
}

#[test]
fn fresh_process_reopens_current_profiles_and_only_the_explicit_manifest() {
    let Some(directory) = std::env::var_os(CHILD_DIR).map(PathBuf::from) else {
        return;
    };
    for owner in Profile::ALL {
        let file = owner.path(&directory);
        for reader in Profile::ALL {
            assert_eq!(
                reader.accepts(&file),
                owner == reader,
                "{owner:?} via {reader:?}"
            );
        }
    }
    let old_plan = plan(LOW);
    let new_plan = plan(HIGH);
    let plain = ExtensionCheckpoint::open(&Profile::Plain.path(&directory), &specs(LOW)).unwrap();
    assert_eq!(plain.get(LOW), Some(&[5, 0][..]));
    let receipt = ReceiptedExtensionCheckpoint::open(
        &Profile::Receipted.path(&directory),
        &specs(LOW),
        OLD_PHASE,
        &old_plan,
    )
    .unwrap();
    assert_eq!(receipt.revision(), 1);
    assert_eq!(receipt.get(LOW), Some(&[6, 0][..]));
    let clocked = ClockedExtensionCheckpoint::open(
        &Profile::Clocked.path(&directory),
        &specs(LOW),
        OLD_PHASE,
        &old_plan,
    )
    .unwrap();
    let old = clocked.clock_status().unwrap().counters;
    assert_eq!((old.ticks, old.debt_ms), (1, 50.0));
    let migrated = ClockedExtensionCheckpoint::open(
        &Profile::Migrated.path(&directory),
        &specs(HIGH),
        NEW_PHASE,
        &new_plan,
    )
    .unwrap();
    let new = migrated.clock_status().unwrap().counters;
    assert_eq!((new.ticks, new.debt_ms), (3, 0.0));
    assert_eq!(migrated.get(HIGH), Some(&[8, 0, 0, 0][..]));
}

#[test]
fn bounded_native_and_typed_prefixes_and_unknown_versions_never_replace_the_prior_owner() {
    let dir = Temp::new();
    fixtures(&dir.0);
    let candidate = dir.0.join("candidate");
    for profile in Profile::ALL {
        let owner = profile.path(&dir.0);
        let exact = fs::read(&owner).unwrap();
        let initial = command_checkpoint::load(&owner).unwrap();
        // These are tiny generated fixtures, not a fuzz input or an
        // unbounded scan of an arbitrary user checkpoint.
        assert!(exact.len() < 1024);
        for n in 0..exact.len() {
            fs::write(&candidate, &exact[..n]).unwrap();
            assert!(
                !profile.accepts(&candidate),
                "{profile:?} envelope prefix {n}"
            );
        }
        for n in 0..initial.state.len() {
            command_checkpoint::save(&candidate, &initial.state[..n], &initial.receipts).unwrap();
            assert!(
                !profile.accepts(&candidate),
                "{profile:?} CRC-valid typed prefix {n}"
            );
        }
        let mut invalid_count = initial.state.clone();
        let section_table = initial
            .state
            .windows(8)
            .position(|bytes| bytes == b"SMEXTN01")
            .unwrap();
        invalid_count[section_table + 8..section_table + 10]
            .copy_from_slice(&u16::MAX.to_le_bytes());
        command_checkpoint::save(&candidate, &invalid_count, &initial.receipts).unwrap();
        assert!(
            !profile.accepts(&candidate),
            "{profile:?} impossible section count"
        );

        let mut wrong_receipts = initial.receipts.clone();
        wrong_receipts
            .record_success("neutral-foreign-001", [0; 32], Vec::new())
            .unwrap();
        command_checkpoint::save(&candidate, &initial.state, &wrong_receipts).unwrap();
        assert!(
            !profile.accepts(&candidate),
            "{profile:?} foreign receipt records"
        );
        let mut future = initial.state.clone();
        future[7] = b'9';
        command_checkpoint::save(&candidate, &future, &initial.receipts).unwrap();
        assert!(
            !profile.accepts(&candidate),
            "{profile:?} unrecognized state version"
        );

        // Historical unchecksummed native V1 framing remains understood by
        // the general core loader, but is deliberately not authoritative
        // for any of the current extension profiles.
        let mut v1 = b"SMCMIT01".to_vec();
        v1.extend_from_slice(&(initial.state.len() as u32).to_le_bytes());
        v1.extend_from_slice(&initial.state);
        v1.extend_from_slice(&initial.receipts.encode_v1().unwrap());
        fs::write(&candidate, v1).unwrap();
        assert_eq!(
            command_checkpoint::load(&candidate).unwrap().state,
            initial.state
        );
        assert!(!profile.accepts(&candidate));
        assert_eq!(fs::read(&owner).unwrap(), exact);
        assert!(profile.accepts(&owner));
    }
}

#[test]
fn current_owner_reopens_in_a_separate_process_and_resumes_after_rejected_candidates() {
    let dir = Temp::new();
    fixtures(&dir.0);
    let before = Profile::ALL.map(|profile| fs::read(profile.path(&dir.0)).unwrap());
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "fresh_process_reopens_current_profiles_and_only_the_explicit_manifest",
        ])
        .env(CHILD_DIR, &dir.0)
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "stdout: {:?}; stderr: {:?}",
        child.stdout,
        child.stderr
    );
    assert_eq!(
        Profile::ALL.map(|profile| fs::read(profile.path(&dir.0)).unwrap()),
        before
    );

    let file = Profile::Migrated.path(&dir.0);
    let correct = plan(HIGH);
    let stale_schema = plan(LOW);
    assert!(
        ClockedExtensionCheckpoint::open(&file, &specs(LOW), NEW_PHASE, &stale_schema).is_err()
    );
    assert!(ClockedExtensionCheckpoint::open(&file, &specs(HIGH), OLD_PHASE, &correct).is_err());
    let mut owner =
        ClockedExtensionCheckpoint::open(&file, &specs(HIGH), NEW_PHASE, &correct).unwrap();
    let command = ClockedExtensionCommand {
        key: "neutral-compat-002",
        ..clock_command(NEW_PHASE, 1)
    };
    assert!(matches!(
        owner.submit(command).unwrap(),
        CommandOutcome::Applied(_)
    ));
    drop(owner);
    let owner = ClockedExtensionCheckpoint::open(&file, &specs(HIGH), NEW_PHASE, &correct).unwrap();
    assert_eq!(owner.revision(), 2);
    assert_eq!(owner.get(HIGH), Some(&[9, 0, 0, 0][..]));
}
