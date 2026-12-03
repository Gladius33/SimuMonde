use simumonde_core::{
    command_checkpoint,
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ClockedExtensionError,
        ClockedExtensionReceipt, ClockedExtensionUpgradeError as UpgradeError, ExtensionConverter,
        ExtensionDraft, ExtensionProcessor, ExtensionSchema, ExtensionSection, ExtensionSnapshot,
        ExtensionSpec, ExtensionUpgradeError,
    },
    scheduler::Config,
};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
const CHILD: &str = "SIMUMONDE_CLOCK_MIGRATION_TEST_PATH";
const OLD_PHASE: u32 = 77;
const NEW_PHASE: u32 = 91;
const OLD: ExtensionSchema = ExtensionSchema {
    namespace: "demo.counter",
    version: 1,
};
const NEW: ExtensionSchema = ExtensionSchema { version: 2, ..OLD };
const SIGNAL: ExtensionSchema = ExtensionSchema {
    namespace: "demo.signal",
    version: 3,
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-clock-upgrade-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("clock extension upgrade fixture: {error}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn specs(counter: ExtensionSchema) -> [ExtensionSpec; 2] {
    [
        ExtensionSpec {
            schema: SIGNAL,
            max_payload: 4,
            validate: |s| s.len() == 4,
        },
        if counter == OLD {
            ExtensionSpec {
                schema: counter,
                max_payload: 2,
                validate: |s| s.len() == 2,
            }
        } else {
            ExtensionSpec {
                schema: counter,
                max_payload: 4,
                validate: |s| s.len() == 4,
            }
        },
    ]
}
fn seed() -> [ExtensionSection<'static>; 2] {
    [
        ExtensionSection {
            schema: OLD,
            payload: &[5, 0],
        },
        ExtensionSection {
            schema: SIGNAL,
            payload: &[1, 0, 2, 0],
        },
    ]
}
fn old_counter(
    view: ExtensionSnapshot<'_>,
    output: &mut ExtensionDraft,
) -> Result<(), &'static str> {
    let count = u16::from_le_bytes(view.get(OLD).unwrap().try_into().unwrap());
    let last = u16::from_le_bytes(view.get(SIGNAL).unwrap()[2..].try_into().unwrap());
    output
        .extend(&(count + last).to_le_bytes())
        .map_err(|_| "counter length")
}
fn new_counter(
    view: ExtensionSnapshot<'_>,
    output: &mut ExtensionDraft,
) -> Result<(), &'static str> {
    let count = u32::from_le_bytes(view.get(NEW).unwrap().try_into().unwrap());
    let last = u16::from_le_bytes(view.get(SIGNAL).unwrap()[2..].try_into().unwrap());
    assert!(view.step().unwrap().tick > 2);
    output
        .extend(&(count + u32::from(last)).to_le_bytes())
        .map_err(|_| "counter length")
}
fn shift(view: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), &'static str> {
    output
        .extend(&view.get(SIGNAL).unwrap()[2..])
        .map_err(|_| "signal length")?;
    let count = view
        .get(OLD)
        .or_else(|| view.get(NEW))
        .ok_or("missing count")?;
    output.extend(&count[..2]).map_err(|_| "signal length")
}
fn plan(counter: ExtensionSchema) -> [ExtensionProcessor<&'static str>; 2] {
    [
        ExtensionProcessor {
            schema: SIGNAL,
            process: shift,
        },
        ExtensionProcessor {
            schema: counter,
            process: if counter == OLD {
                old_counter
            } else {
                new_counter
            },
        },
    ]
}
fn convert(view: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), &'static str> {
    assert!(view.step().is_none());
    let previous = u16::from_le_bytes(view.get(OLD).unwrap().try_into().unwrap());
    output
        .extend(&u32::from(previous).to_le_bytes())
        .map_err(|_| "upgrade length")
}
fn fail(_: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), &'static str> {
    output.extend(&[0, 0]).unwrap();
    Err("converter rejected after staging bytes")
}
fn never(_: ExtensionSnapshot<'_>, _: &mut ExtensionDraft) -> Result<(), &'static str> {
    panic!("failed migration preflight invoked converter")
}
const PRIME: ClockedExtensionCommand<'static> = ClockedExtensionCommand {
    key: "neutral-upgrade-1",
    phase_id: OLD_PHASE,
    expected_revision: 0,
    elapsed_ms: 650.0,
    paused: false,
};
const RESUME: ClockedExtensionCommand<'static> = ClockedExtensionCommand {
    key: "neutral-upgrade-1",
    phase_id: NEW_PHASE,
    expected_revision: 0,
    elapsed_ms: 0.0,
    paused: false,
};
const RESULT: ClockedExtensionReceipt = ClockedExtensionReceipt {
    revision: 1,
    clock_ticks: 4,
    batch: 2,
};

#[test]
fn fresh_process_resumes_migrated_clock_owner_without_reusing_old_receipts() {
    let Some(file) = std::env::var_os(CHILD) else {
        return;
    };
    let plan = plan(NEW);
    let mut owner =
        ClockedExtensionCheckpoint::open(&PathBuf::from(file), &specs(NEW), NEW_PHASE, &plan)
            .unwrap();
    let clock = owner.clock_status().unwrap().counters;
    assert_eq!(
        (
            owner.revision(),
            clock.ticks,
            clock.debt_ms,
            clock.last_batch
        ),
        (0, 2, 450.0, 2)
    );
    assert_eq!(owner.get(NEW), Some(&[12, 0, 0, 0][..]));
    assert_eq!(owner.get(SIGNAL), Some(&[5, 0, 7, 0][..]));
    assert!(matches!(
        owner.submit(PRIME),
        Err(ClockedExtensionError::WrongPhase)
    ));
    assert_eq!(
        owner.submit(RESUME).unwrap(),
        CommandOutcome::Applied(RESULT)
    );
    assert_eq!(
        owner.submit(RESUME).unwrap(),
        CommandOutcome::Replayed(RESULT)
    );
}

#[test]
fn clock_schema_upgrade_keeps_exact_clock_and_matches_uninterrupted_next_tick() {
    let dir = Temp::new();
    let source = dir.0.join("old");
    let direct = dir.0.join("direct-source");
    let migrated = dir.0.join("migrated");
    let direct_migrated = dir.0.join("direct-migrated");
    let old_plan = plan(OLD);
    let new_plan = plan(NEW);
    let config = Config {
        max_catch_up: 2,
        ..Config::default()
    };
    let mut owner = ClockedExtensionCheckpoint::create(
        &source,
        &specs(OLD),
        &seed(),
        OLD_PHASE,
        &old_plan,
        config,
    )
    .unwrap();
    owner.submit(PRIME).unwrap();
    let original = fs::read(&source).unwrap();
    drop(owner);
    let owner =
        ClockedExtensionCheckpoint::open(&source, &specs(OLD), OLD_PHASE, &old_plan).unwrap();
    let original_clock = owner.clock_status().unwrap();
    let mut uninterrupted = ClockedExtensionCheckpoint::create(
        &direct,
        &specs(OLD),
        &seed(),
        OLD_PHASE,
        &old_plan,
        config,
    )
    .unwrap();
    uninterrupted.submit(PRIME).unwrap();

    let approvals = [ExtensionConverter {
        from: OLD,
        to: NEW,
        convert,
    }];
    let upgraded = owner
        .upgrade_to(&migrated, &specs(NEW), NEW_PHASE, &new_plan, &approvals)
        .unwrap();
    let mut reversed_manifest = specs(NEW);
    reversed_manifest.reverse();
    let mut reversed_plan = plan(NEW);
    reversed_plan.reverse();
    let mut comparison = uninterrupted
        .upgrade_to(
            &direct_migrated,
            &reversed_manifest,
            NEW_PHASE,
            &reversed_plan,
            &approvals,
        )
        .unwrap();
    assert_eq!(upgraded.revision(), 0);
    assert_eq!(
        upgraded.clock_status().unwrap().counters,
        original_clock.counters
    );
    assert_eq!(
        upgraded.clock_status().unwrap().config.tick_ms,
        original_clock.config.tick_ms
    );
    assert_eq!(upgraded.get(SIGNAL), owner.get(SIGNAL));
    assert_eq!(
        fs::read(&migrated).unwrap(),
        fs::read(&direct_migrated).unwrap()
    );
    let old_wire = command_checkpoint::load(&source).unwrap().state;
    let new_wire = command_checkpoint::load(&migrated).unwrap().state;
    let clock_len = usize::from(u16::from_le_bytes(old_wire[24..26].try_into().unwrap()));
    assert_eq!(&new_wire[..8], b"SMEXCM01");
    assert_eq!(&new_wire[24..26 + clock_len], &old_wire[24..26 + clock_len]);
    assert_eq!(
        &new_wire[26 + clock_len..28 + 2 * clock_len],
        &old_wire[24..26 + clock_len]
    );
    assert!(
        command_checkpoint::load(&migrated)
            .unwrap()
            .receipts
            .is_empty()
    );
    assert_eq!(command_checkpoint::load(&source).unwrap().receipts.len(), 1);
    assert_eq!(fs::read(&source).unwrap(), original);
    assert!(
        ClockedExtensionCheckpoint::open(&migrated, &specs(OLD), OLD_PHASE, &old_plan).is_err()
    );
    drop(upgraded);

    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "fresh_process_resumes_migrated_clock_owner_without_reusing_old_receipts",
        ])
        .env(CHILD, &migrated)
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "stdout: {:?}; stderr: {:?}",
        child.stdout,
        child.stderr
    );
    assert_eq!(
        comparison.submit(RESUME).unwrap(),
        CommandOutcome::Applied(RESULT)
    );
    assert_eq!(
        fs::read(&migrated).unwrap(),
        fs::read(&direct_migrated).unwrap()
    );
    assert_eq!(fs::read(&source).unwrap(), original);
    let fresh =
        ClockedExtensionCheckpoint::open(&migrated, &specs(NEW), NEW_PHASE, &new_plan).unwrap();
    assert_eq!(fresh.clock_status().unwrap().counters.debt_ms, 250.0);
    assert_eq!(fresh.get(NEW), Some(&[31, 0, 0, 0][..]));
    assert_eq!(fresh.get(SIGNAL), Some(&[12, 0, 19, 0][..]));
    assert_eq!(
        command_checkpoint::load(&migrated).unwrap().receipts.len(),
        1
    );
    assert!(matches!(
        fresh.upgrade_to(
            &dir.0.join("ancestor"),
            &specs(NEW),
            OLD_PHASE,
            &new_plan,
            &approvals
        ),
        Err(UpgradeError::NonIncreasingPhase)
    ));
}

#[test]
fn late_converter_failure_stale_source_or_existing_destination_cannot_publish() {
    let dir = Temp::new();
    let source = dir.0.join("old");
    let missing = dir.0.join("missing");
    let occupied = dir.0.join("occupied");
    fs::write(&occupied, b"not an extension").unwrap();
    let old_plan = plan(OLD);
    let new_plan = plan(NEW);
    let mut owner = ClockedExtensionCheckpoint::create(
        &source,
        &specs(OLD),
        &seed(),
        OLD_PHASE,
        &old_plan,
        Config::default(),
    )
    .unwrap();
    let stale =
        ClockedExtensionCheckpoint::open(&source, &specs(OLD), OLD_PHASE, &old_plan).unwrap();
    owner.submit(PRIME).unwrap();
    let original = fs::read(&source).unwrap();
    let failures = [ExtensionConverter {
        from: OLD,
        to: NEW,
        convert: fail,
    }];
    let forbidden = [ExtensionConverter {
        from: OLD,
        to: NEW,
        convert: never,
    }];
    assert!(matches!(
        owner.upgrade_to(&missing, &specs(NEW), NEW_PHASE, &new_plan, &failures),
        Err(UpgradeError::Sections(
            ExtensionUpgradeError::Converter { .. }
        ))
    ));
    assert!(matches!(
        stale.upgrade_to(&missing, &specs(NEW), NEW_PHASE, &new_plan, &forbidden),
        Err(UpgradeError::Clocked(ClockedExtensionError::StaleOwner))
    ));
    assert!(
        owner
            .upgrade_to(&occupied, &specs(NEW), NEW_PHASE, &new_plan, &forbidden)
            .is_err()
    );
    let mut invalid_unchanged_section = specs(NEW);
    invalid_unchanged_section[0].validate = |_| false;
    let approved = [ExtensionConverter {
        from: OLD,
        to: NEW,
        convert,
    }];
    assert!(matches!(
        owner.upgrade_to(
            &missing,
            &invalid_unchanged_section,
            NEW_PHASE,
            &new_plan,
            &approved
        ),
        Err(UpgradeError::Sections(ExtensionUpgradeError::Checkpoint(
            simumonde_core::extension_checkpoint::ExtensionCheckpointError::InvalidPayload
        )))
    ));
    assert_eq!(fs::read(&occupied).unwrap(), b"not an extension");
    assert_eq!(fs::read(&source).unwrap(), original);
    assert!(!missing.exists());
}
