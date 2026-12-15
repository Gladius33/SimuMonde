use super::*;
use crate::{
    command_checkpoint::{RecoveryFile, RecoveryInspection, inspect_recovery, test_sync_observer},
    extension_checkpoint::{ExtensionDraft, ExtensionSnapshot},
};
use std::{
    fs, io,
    path::PathBuf,
    process::{Child, Command},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

const CHILD_DIR: &str = "SIMUMONDE_CLOCKED_INTERRUPTION_TEST_DIR";
const CHILD_RETRY: &str = "SIMUMONDE_CLOCKED_INTERRUPTION_TEST_RETRY";
const CHILD_TEST: &str =
    "extension_checkpoint::clocked::interruption_tests::child_at_native_clocked_sync_boundary";
const PHASE: u32 = 77;
const COUNTER: ExtensionSchema = ExtensionSchema {
    namespace: "demo.counter",
    version: 1,
};
const SIGNAL: ExtensionSchema = ExtensionSchema {
    namespace: "demo.signal",
    version: 1,
};
const PRIME: ClockedExtensionCommand<'static> = ClockedExtensionCommand {
    key: "neutral-crash-0001",
    phase_id: PHASE,
    expected_revision: 0,
    elapsed_ms: 650.0,
    paused: false,
};
const INTERRUPT: ClockedExtensionCommand<'static> = ClockedExtensionCommand {
    key: "neutral-crash-0002",
    phase_id: PHASE,
    expected_revision: 1,
    elapsed_ms: 25.0,
    paused: false,
};
const EXPECTED: ClockedExtensionReceipt = ClockedExtensionReceipt {
    revision: 2,
    clock_ticks: 4,
    batch: 2,
};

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
fn count(view: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), Error> {
    let count = u16::from_le_bytes(view.get(COUNTER).unwrap().try_into().unwrap());
    let signal = u16::from_le_bytes(view.get(SIGNAL).unwrap()[2..].try_into().unwrap());
    assert_eq!(view.step().unwrap().delta_seconds, 0.1);
    output.extend(&(count + signal).to_le_bytes())
}
fn shift(view: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), Error> {
    output.extend(&view.get(SIGNAL).unwrap()[2..])?;
    output.extend(view.get(COUNTER).unwrap())
}
fn processors() -> [ExtensionProcessor<Error>; 2] {
    [
        ExtensionProcessor {
            schema: SIGNAL,
            process: shift,
        },
        ExtensionProcessor {
            schema: COUNTER,
            process: count,
        },
    ]
}

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-clocked-kill-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("clocked interruption fixture: {error}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn stop_after_sync(stage: &Path) -> io::Result<()> {
    let directory = PathBuf::from(std::env::var_os(CHILD_DIR).unwrap());
    assert_eq!(stage.parent().unwrap(), directory);
    fs::write(
        directory.join("ready.tmp"),
        stage.file_name().unwrap().as_encoded_bytes(),
    )?;
    fs::rename(directory.join("ready.tmp"), directory.join("ready"))?;
    loop {
        thread::park_timeout(Duration::from_secs(60));
    }
}

#[test]
fn child_at_native_clocked_sync_boundary() {
    let Some(directory) = std::env::var_os(CHILD_DIR).map(PathBuf::from) else {
        return;
    };
    let plan = processors();
    let mut owner =
        ClockedExtensionCheckpoint::open(&directory.join("interrupted"), &specs(), PHASE, &plan)
            .unwrap();
    if std::env::var_os(CHILD_RETRY).is_some() {
        assert_eq!(
            owner.submit(INTERRUPT).unwrap(),
            CommandOutcome::Applied(EXPECTED)
        );
        return;
    }
    test_sync_observer::scoped(stop_after_sync, || owner.submit(INTERRUPT).unwrap());
    panic!("the test writer published rather than stopping at the sync boundary");
}

#[test]
fn killed_native_writer_leaves_only_previous_clock_extensions_and_receipt_authoritative() {
    let temp = Temp::new();
    let directory = temp.0.canonicalize().unwrap();
    let source = directory.join("interrupted");
    let direct = directory.join("uninterrupted");
    let plan = processors();
    let config = Config {
        max_catch_up: 2,
        ..Config::default()
    };
    let mut owner =
        ClockedExtensionCheckpoint::create(&source, &specs(), &seed(), PHASE, &plan, config)
            .unwrap();
    let mut uninterrupted =
        ClockedExtensionCheckpoint::create(&direct, &specs(), &seed(), PHASE, &plan, config)
            .unwrap();
    owner.submit(PRIME).unwrap();
    uninterrupted.submit(PRIME).unwrap();
    let before = fs::read(&source).unwrap();
    assert_eq!(fs::read(&direct).unwrap(), before);
    drop(owner);
    assert_eq!(
        uninterrupted.submit(INTERRUPT).unwrap(),
        CommandOutcome::Applied(EXPECTED)
    );
    let expected = fs::read(&direct).unwrap();

    let mut writer = ChildGuard(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", CHILD_TEST])
            .env(CHILD_DIR, &directory)
            .env_remove(CHILD_RETRY)
            .spawn()
            .unwrap(),
    );
    let ready = directory.join("ready");
    let deadline = Instant::now() + Duration::from_secs(10);
    let stage = loop {
        if let Ok(name) = fs::read_to_string(&ready) {
            break directory.join(name);
        }
        assert!(
            writer.0.try_wait().unwrap().is_none(),
            "writer exited before sync"
        );
        assert!(
            Instant::now() < deadline,
            "writer never signaled native sync boundary"
        );
        thread::sleep(Duration::from_millis(5));
    };
    writer.0.kill().unwrap();
    assert!(!writer.0.wait().unwrap().success());
    let staged = fs::read(&stage).unwrap();
    assert_eq!(staged, expected);
    assert_eq!(fs::read(&source).unwrap(), before);
    assert_eq!(
        inspect_recovery(&source, &stage).unwrap(),
        RecoveryInspection {
            committed: RecoveryFile::ValidEnvelope,
            staging: RecoveryFile::ValidEnvelope
        },
    );
    assert!(ClockedExtensionCheckpoint::open(&stage, &specs(), PHASE, &plan).is_err());

    let mut recovered = ClockedExtensionCheckpoint::open(&source, &specs(), PHASE, &plan).unwrap();
    let old = recovered.clock_status().unwrap().counters;
    assert_eq!(
        (recovered.revision(), old.ticks, old.debt_ms),
        (1, 2, 450.0)
    );
    assert_eq!(recovered.get(COUNTER), Some(&[12, 0][..]));
    assert_eq!(recovered.get(SIGNAL), Some(&[5, 0, 7, 0][..]));
    assert_eq!(command_checkpoint::load(&source).unwrap().receipts.len(), 1);
    assert!(matches!(
        recovered.submit(PRIME).unwrap(),
        CommandOutcome::Replayed(_)
    ));
    assert_eq!(fs::read(&source).unwrap(), before);

    drop(recovered);
    let retry = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CHILD_TEST])
        .env(CHILD_DIR, &directory)
        .env(CHILD_RETRY, "1")
        .output()
        .unwrap();
    assert!(
        retry.status.success(),
        "stdout: {:?}; stderr: {:?}",
        retry.stdout,
        retry.stderr
    );
    assert_eq!(fs::read(&source).unwrap(), expected);
    assert_eq!(fs::read(&stage).unwrap(), staged);
    let mut reopened = ClockedExtensionCheckpoint::open(&source, &specs(), PHASE, &plan).unwrap();
    let advanced = reopened.clock_status().unwrap().counters;
    assert_eq!(
        (reopened.revision(), advanced.ticks, advanced.debt_ms),
        (2, 4, 275.0)
    );
    assert_eq!(reopened.get(COUNTER), Some(&[31, 0][..]));
    assert_eq!(reopened.get(SIGNAL), Some(&[12, 0, 19, 0][..]));
    assert_eq!(command_checkpoint::load(&source).unwrap().receipts.len(), 2);
    assert_eq!(
        reopened.submit(INTERRUPT).unwrap(),
        CommandOutcome::Replayed(EXPECTED)
    );
    assert_eq!(fs::read(&source).unwrap(), expected);
    assert_eq!(fs::read(&stage).unwrap(), staged);
}

#[test]
fn same_tick_section_edit_preserves_clock_and_distinguishes_retained_receipts() {
    let dir = Temp::new();
    let path = dir.0.join("fixed-frontier.bin");
    let processors = processors();
    let specs = specs();
    let config = Config {
        tick_ms: 100.0,
        max_catch_up: 2,
        max_gap_ms: 1000.0,
        max_debt_ms: 1000.0,
    };
    let mut owner =
        ClockedExtensionCheckpoint::create(&path, &specs, &seed(), PHASE, &processors, config)
            .unwrap();
    owner.submit(PRIME).unwrap();
    let frontier = owner.clock_status().unwrap();
    let untouched = owner.get(SIGNAL).unwrap().to_vec();
    let edit = ClockedSectionEdit {
        key: "neutral-section-edit-01",
        phase_id: PHASE,
        expected_revision: 1,
        schema: COUNTER,
        operation: std::num::NonZeroU16::MIN,
        argument: 44,
    };
    let baseline = fs::read(&path).unwrap();
    assert!(owner.edit_section(edit, |_| Ok(vec![0])).is_err());
    assert_eq!(fs::read(&path).unwrap(), baseline);
    let expected = ClockedSectionEditReceipt {
        revision: 2,
        clock_ticks: 2,
    };
    assert_eq!(
        owner
            .edit_section(edit, |_| Ok(44u16.to_le_bytes().to_vec()))
            .unwrap(),
        CommandOutcome::Applied(expected)
    );
    let publication = fs::read(&path).unwrap();
    let mut reopened = ClockedExtensionCheckpoint::open(&path, &specs, PHASE, &processors).unwrap();
    assert_eq!(reopened.clock_status().unwrap().counters, frontier.counters);
    assert_eq!(reopened.get(SIGNAL), Some(untouched.as_slice()));
    assert_eq!(reopened.get(COUNTER), Some(44u16.to_le_bytes().as_slice()));
    assert_eq!(
        reopened
            .edit_section(edit, |_| panic!("retained edit was run again"))
            .unwrap(),
        CommandOutcome::Replayed(expected)
    );
    assert!(matches!(
        reopened.edit_section(
            ClockedSectionEdit {
                argument: 45,
                ..edit
            },
            |_| unreachable!()
        ),
        Err(ClockedExtensionError::Receipt(
            ReceiptError::ConflictingPayload
        ))
    ));
    assert!(matches!(
        reopened.submit(ClockedExtensionCommand {
            key: edit.key,
            ..INTERRUPT
        }),
        Err(ClockedExtensionError::Receipt(
            ReceiptError::ConflictingPayload
        ))
    ));
    assert_eq!(fs::read(&path).unwrap(), publication);
    reopened
        .submit(ClockedExtensionCommand {
            expected_revision: 2,
            ..INTERRUPT
        })
        .unwrap();
    assert_eq!(
        ClockedExtensionCheckpoint::open(&path, &specs, PHASE, &processors)
            .unwrap()
            .revision(),
        3
    );
}

#[test]
fn same_clock_edit_lookup_is_read_only_even_during_writer_contention() {
    let dir = Temp::new();
    let path = dir.0.join("edit-lookups.bin");
    let processors = processors();
    let specs = specs();
    let config = Config {
        tick_ms: 100.0,
        max_catch_up: 2,
        max_gap_ms: 1000.0,
        max_debt_ms: 1000.0,
    };
    let mut owner =
        ClockedExtensionCheckpoint::create(&path, &specs, &seed(), PHASE, &processors, config)
            .unwrap();
    let edit = ClockedSectionEdit {
        key: "neutral-section-lookup-01",
        phase_id: PHASE,
        expected_revision: 0,
        schema: COUNTER,
        operation: std::num::NonZeroU16::MIN,
        argument: 5,
    };
    owner.edit_section(edit, |raw| Ok(raw.to_vec())).unwrap();
    let baseline = fs::read(&path).unwrap();
    let _writer = CheckpointWriter::acquire(&path).unwrap();
    let lookup = ClockedExtensionCheckpoint::check_edits_checked(
        &path,
        &specs,
        PHASE,
        &processors,
        &[
            edit,
            ClockedSectionEdit {
                argument: 6,
                ..edit
            },
            ClockedSectionEdit {
                key: "neutral-section-lookup-02",
                ..edit
            },
        ],
        |clock, view| clock.counters.ticks == 0 && view.get(COUNTER) == Some(&[5, 0]),
    )
    .unwrap();
    assert_eq!((lookup.published_revision, lookup.clock_ticks), (1, 0));
    assert_eq!(
        lookup.checks,
        vec![
            ClockedSectionEditCheck::Matched(ClockedSectionEditReceipt {
                revision: 1,
                clock_ticks: 0
            }),
            ClockedSectionEditCheck::Conflict,
            ClockedSectionEditCheck::UnknownOrEvicted,
        ]
    );
    assert_eq!(fs::read(&path).unwrap(), baseline);
}

#[test]
fn derived_section_edit_matches_live_bytes_and_refuses_a_late_disagreement() {
    let dir = Temp::new();
    let path = dir.0.join("derived-fixed-frontier.bin");
    let processors = processors();
    let specs = specs();
    let config = Config {
        tick_ms: 100.0,
        max_catch_up: 2,
        max_gap_ms: 1000.0,
        max_debt_ms: 1000.0,
    };
    let mut live =
        ClockedExtensionCheckpoint::create(&path, &specs, &seed(), PHASE, &processors, config)
            .unwrap();
    live.submit(PRIME).unwrap();
    let clock = live.clock_status().unwrap();
    let baseline = fs::read(&path).unwrap();
    let unchanged = live.get(SIGNAL).unwrap().to_vec();
    let request = ClockedSectionEdit {
        key: "derived-neutral-section-edit",
        phase_id: PHASE,
        expected_revision: 1,
        schema: COUNTER,
        operation: std::num::NonZeroU16::MIN,
        argument: 39,
    };
    let after_slice = 39u16.to_le_bytes();
    let update = |_: &[u8]| Ok(after_slice.to_vec());
    let accept = |revision, snapshot: SchedulerSnapshot, view: ExtensionSnapshot<'_>| {
        snapshot.counters == clock.counters
            && view.get(SIGNAL) == Some(unchanged.as_slice())
            && (revision == 1
                || (revision == 2 && view.get(COUNTER) == Some(after_slice.as_slice())))
    };
    let denied = ClockedExtensionCheckpoint::derive_section_edit_checked(
        &baseline,
        &specs,
        PHASE,
        &processors,
        request,
        |revision, snapshot, view| revision == 1 && accept(revision, snapshot, view),
        update,
    );
    assert!(matches!(
        denied,
        Err(ClockedExtensionError::RejectedApplicationState)
    ));
    assert_eq!(fs::read(&path).unwrap(), baseline);

    let result = ClockedExtensionCheckpoint::derive_section_edit_checked(
        &baseline,
        &specs,
        PHASE,
        &processors,
        request,
        accept,
        update,
    )
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), baseline);
    assert_eq!(result.outcome, live.edit_section(request, update).unwrap());
    assert_eq!(result.bytes, fs::read(&path).unwrap());
    let replay = ClockedExtensionCheckpoint::derive_section_edit_checked(
        &result.bytes,
        &specs,
        PHASE,
        &processors,
        request,
        accept,
        |_| panic!("retained edit must never run again"),
    )
    .unwrap();
    assert_eq!(
        replay.outcome,
        CommandOutcome::Replayed(ClockedSectionEditReceipt {
            revision: 2,
            clock_ticks: 2,
        })
    );
    assert_eq!(replay.bytes, result.bytes);
    assert!(
        ClockedExtensionCheckpoint::derive_section_edit_checked(
            &result.bytes,
            &specs,
            PHASE,
            &processors,
            ClockedSectionEdit {
                argument: 40,
                ..request
            },
            accept,
            |_| panic!("conflicting edit must never run"),
        )
        .is_err()
    );
}
