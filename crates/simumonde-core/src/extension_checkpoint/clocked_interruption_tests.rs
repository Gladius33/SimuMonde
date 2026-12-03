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
