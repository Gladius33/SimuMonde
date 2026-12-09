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

const OBS_CHILD: &str = "SIMUMONDE_MIGRATION_OBSERVATION_CHILD";
const OBS_DIR: &str = "SIMUMONDE_MIGRATION_OBSERVATION_DIR";

fn observation(
    owner: &ClockedExtensionCheckpoint<'_, &'static str>,
    counter: ExtensionSchema,
) -> Vec<u8> {
    use simumonde_core::render_frame::ObservedAgent;
    let mut bytes = Vec::new();
    owner
        .observe(|committed| {
            let count = committed.get(counter).unwrap();
            let x = if counter == OLD {
                f32::from(u16::from_le_bytes(count.try_into().unwrap()))
            } else {
                u32::from_le_bytes(count.try_into().unwrap()) as f32
            };
            let signal = committed.get(SIGNAL).unwrap();
            let y = f32::from(u16::from_le_bytes(signal[..2].try_into().unwrap()));
            vec![ObservedAgent {
                id: 21,
                x,
                y,
                moving: false,
                at_goal: false,
            }]
        })
        .unwrap()
        .write_to(&mut bytes)
        .unwrap();
    bytes
}

/// Independently specified version, field order, widths and values; no
/// renderer-frame producer or migrated checkpoint handle is used here.
fn expected_frame(phase: u32, rev: u64, tick: u64, time: f64, x: f32, y: f32) -> Vec<u8> {
    [
        b"SMCFRM01".as_slice(),
        &phase.to_le_bytes(),
        &rev.to_le_bytes(),
        b"SMRFRM01",
        &tick.to_le_bytes(),
        &time.to_le_bytes(),
        &1u32.to_le_bytes(),
        &21u32.to_le_bytes(),
        &x.to_le_bytes(),
        &y.to_le_bytes(),
        &[0],
    ]
    .concat()
}

#[test]
fn migration_observation_child() {
    use simumonde_core::render_frame::ClockedObservation;
    let Some(mode) = std::env::var_os(OBS_CHILD) else {
        return;
    };
    let dir = PathBuf::from(std::env::var_os(OBS_DIR).unwrap());
    match mode.to_str().unwrap() {
        "export" => {
            let plan = plan(NEW);
            let mut owner = ClockedExtensionCheckpoint::open(
                &dir.join("migrated"),
                &specs(NEW),
                NEW_PHASE,
                &plan,
            )
            .unwrap();
            let clock = owner.clock_status().unwrap().counters;
            assert_eq!(clock.ticks, 2);
            assert_eq!(clock.debt_ms.to_bits(), 450_f64.to_bits());
            fs::write(dir.join("reopened.frame"), observation(&owner, NEW)).unwrap();
            assert!(matches!(
                owner.submit(PRIME),
                Err(ClockedExtensionError::WrongPhase)
            ));
            assert_eq!(
                owner.submit(RESUME).unwrap(),
                CommandOutcome::Applied(RESULT)
            );
            let clock = owner.clock_status().unwrap().counters;
            assert_eq!(clock.ticks, 4);
            assert_eq!(clock.debt_ms.to_bits(), 250_f64.to_bits());
            fs::write(dir.join("resumed.frame"), observation(&owner, NEW)).unwrap();
        }
        "consume" => {
            // The child has no checkpoint in its input directory.
            assert!(!dir.join("old").exists());
            assert!(!dir.join("migrated").exists());
            let cases = [
                ("old.frame", OLD_PHASE, 1, 2, 0.2, 12.0, 5.0),
                ("reopened.frame", NEW_PHASE, 0, 2, 0.2, 12.0, 5.0),
                ("resumed.frame", NEW_PHASE, 1, 4, 0.4, 31.0, 12.0),
            ];
            for (file, phase, rev, tick, time, x, y) in cases {
                let wire = fs::read(dir.join(file)).unwrap();
                assert_eq!(wire, expected_frame(phase, rev, tick, time, x, y));
                let decoded = ClockedObservation::read_exact_from(&wire[..], phase).unwrap();
                assert_eq!(
                    (decoded.phase_id, decoded.revision, decoded.frame.tick),
                    (phase, rev, tick)
                );
                let wrong_phase = if phase == OLD_PHASE {
                    NEW_PHASE
                } else {
                    OLD_PHASE
                };
                assert!(ClockedObservation::read_exact_from(&wire[..], wrong_phase).is_err());
                assert!(
                    ClockedObservation::read_exact_from(&wire[..wire.len() - 1], phase).is_err()
                );
            }
        }
        _ => panic!("unexpected migration observation child mode"),
    }
}

#[test]
fn migration_keeps_observed_frontier_exact_across_fresh_export_and_consumer() {
    let dir = Temp::new();
    let source = dir.0.join("old");
    let migrated = dir.0.join("migrated");
    let abandoned = dir.0.join("abandoned");
    let old_plan = plan(OLD);
    let new_plan = plan(NEW);
    let mut owner = ClockedExtensionCheckpoint::create(
        &source,
        &specs(OLD),
        &seed(),
        OLD_PHASE,
        &old_plan,
        Config {
            max_catch_up: 2,
            ..Config::default()
        },
    )
    .unwrap();
    owner.submit(PRIME).unwrap();
    let original = fs::read(&source).unwrap();
    let old_observed = observation(&owner, OLD);
    fs::write(dir.0.join("old.frame"), &old_observed).unwrap();
    assert!(matches!(
        owner.upgrade_to(
            &abandoned,
            &specs(NEW),
            NEW_PHASE,
            &new_plan,
            &[ExtensionConverter {
                from: OLD,
                to: NEW,
                convert: fail
            }]
        ),
        Err(UpgradeError::Sections(
            ExtensionUpgradeError::Converter { .. }
        ))
    ));
    assert!(!abandoned.exists());
    assert_eq!(fs::read(&source).unwrap(), original);
    let upgraded = owner
        .upgrade_to(
            &migrated,
            &specs(NEW),
            NEW_PHASE,
            &new_plan,
            &[ExtensionConverter {
                from: OLD,
                to: NEW,
                convert,
            }],
        )
        .unwrap();
    let old_clock = owner.clock_status().unwrap().counters;
    let new_clock = upgraded.clock_status().unwrap().counters;
    assert_eq!(new_clock, old_clock);
    assert_eq!(new_clock.debt_ms.to_bits(), old_clock.debt_ms.to_bits());
    let first_observed = observation(&upgraded, NEW);
    drop(upgraded);

    let child = |mode: &str, path: &std::path::Path| {
        let run = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "migration_observation_child"])
            .env(OBS_CHILD, mode)
            .env(OBS_DIR, path)
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "stdout: {:?}; stderr: {:?}",
            run.stdout,
            run.stderr
        );
    };
    child("export", &dir.0);
    assert_eq!(
        fs::read(dir.0.join("reopened.frame")).unwrap(),
        first_observed
    );
    assert_eq!(observation(&owner, OLD), old_observed);
    let continued = fs::read(&migrated).unwrap();
    assert_eq!(fs::read(&source).unwrap(), original);

    let observations_only = Temp::new();
    for file in ["old.frame", "reopened.frame", "resumed.frame"] {
        fs::copy(dir.0.join(file), observations_only.0.join(file)).unwrap();
    }
    child("consume", &observations_only.0);
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(fs::read(&migrated).unwrap(), continued);
}

#[test]
fn offline_receiver_resumes_a_real_migrated_clock_owner_without_seeing_the_checkpoint() {
    let source = Temp::new();
    let old = source.0.join("old");
    let new = source.0.join("migrated");
    let old_plan = plan(OLD);
    let new_plan = plan(NEW);
    let mut owner = ClockedExtensionCheckpoint::create(
        &old,
        &specs(OLD),
        &seed(),
        OLD_PHASE,
        &old_plan,
        Config {
            max_catch_up: 2,
            ..Config::default()
        },
    )
    .unwrap();
    owner.submit(PRIME).unwrap();
    let original = fs::read(&old).unwrap();
    let old_observed = observation(&owner, OLD);
    let upgraded = owner
        .upgrade_to(
            &new,
            &specs(NEW),
            NEW_PHASE,
            &new_plan,
            &[ExtensionConverter {
                from: OLD,
                to: NEW,
                convert,
            }],
        )
        .unwrap();
    let first_observed = observation(&upgraded, NEW);
    drop(upgraded);

    // Reopen the authoritative state in a new producer process.
    let producer = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "migration_observation_child"])
        .env(OBS_CHILD, "export")
        .env(OBS_DIR, &source.0)
        .output()
        .unwrap();
    assert!(
        producer.status.success(),
        "{}",
        String::from_utf8_lossy(&producer.stdout)
    );
    let advanced = fs::read(&new).unwrap();
    let resumed = fs::read(source.0.join("resumed.frame")).unwrap();
    let receiver = Temp::new();
    for (name, value) in [
        ("old.frame", old_observed),
        ("new.frame", first_observed),
        ("later.frame", resumed.clone()),
    ] {
        fs::write(receiver.0.join(name), value).unwrap();
    }
    let exec = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_simumonde-observer"))
            .current_dir(&receiver.0)
            .args(args)
            .output()
            .unwrap()
    };
    let save = |args: &[&str], name: &str| {
        let o = exec(args);
        assert!(o.status.success(), "{:?}", o.stderr);
        fs::write(receiver.0.join(name), &o.stdout).unwrap();
        o.stderr
    };
    save(
        &["archive-clocked", "1", "77", "8", "2", "old.frame"],
        "before.history",
    );
    save(&["resume", "before.history"], "before.replica");
    save(
        &["archive-clocked", "2", "91", "8", "2", "new.frame"],
        "after.history",
    );
    assert_eq!(
        String::from_utf8_lossy(&save(
            &["resume", "after.history", "before.replica"],
            "after.replica"
        ))
        .trim(),
        "Full(ChangedView)"
    );
    save(
        &["append-clocked", "2", "91", "after.history", "later.frame"],
        "later.history",
    );
    save(
        &["resume", "later.history", "after.replica"],
        "later.replica",
    );
    let o = exec(&["frame", "later.replica"]);
    assert!(o.status.success());
    assert_eq!(o.stdout, resumed[20..]);
    let wrong = exec(&["append-clocked", "1", "77", "before.history", "new.frame"]);
    assert!(!wrong.status.success() && wrong.stdout.is_empty());
    assert!(!receiver.0.join("old").exists() && !receiver.0.join("migrated").exists());
    assert_eq!(fs::read(&old).unwrap(), original);
    assert_eq!(fs::read(&new).unwrap(), advanced);
}
