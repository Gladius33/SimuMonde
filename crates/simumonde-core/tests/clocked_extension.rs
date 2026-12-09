use simumonde_core::{
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ClockedExtensionError,
        ClockedExtensionReceipt, ExtensionCheckpoint, ExtensionDraft, ExtensionProcessor,
        ExtensionSchema, ExtensionSection, ExtensionSnapshot, ExtensionSpec,
        ReceiptedExtensionCheckpoint,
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
const CHILD_PATH: &str = "SIMUMONDE_CLOCKED_EXTENSION_TEST_PATH";
const CHILD_INTERVAL: &str = "SIMUMONDE_CLOCKED_EXTENSION_TEST_INTERVAL";
const PHASE: u32 = 77;
const COUNTER: ExtensionSchema = ExtensionSchema {
    namespace: "demo.counter",
    version: 1,
};
const SIGNAL: ExtensionSchema = ExtensionSchema {
    namespace: "demo.signal",
    version: 1,
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-clocked-extension-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("clocked extension temp directory: {error}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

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
fn count(view: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), &'static str> {
    let step = view.step().ok_or("clock not supplied")?;
    assert_eq!(step.delta_seconds, 0.1);
    let value = u16::from_le_bytes(view.get(COUNTER).unwrap().try_into().unwrap());
    let last = u16::from_le_bytes(view.get(SIGNAL).unwrap()[2..].try_into().unwrap());
    output
        .extend(&value.checked_add(last).ok_or("overflow")?.to_le_bytes())
        .map_err(|_| "counter length")
}
fn shift(view: ExtensionSnapshot<'_>, output: &mut ExtensionDraft) -> Result<(), &'static str> {
    let step = view.step().ok_or("clock not supplied")?;
    assert!(step.tick > 0);
    output
        .extend(&view.get(SIGNAL).unwrap()[2..])
        .map_err(|_| "signal length")?;
    output
        .extend(view.get(COUNTER).unwrap())
        .map_err(|_| "signal length")
}
fn plan() -> [ExtensionProcessor<&'static str>; 2] {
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
fn config() -> Config {
    Config {
        max_catch_up: 2,
        ..Config::default()
    }
}
fn interval(
    which: usize,
) -> (
    ClockedExtensionCommand<'static>,
    ClockedExtensionReceipt,
    f64,
) {
    let (key, elapsed_ms, paused, ticks, batch, debt) = [
        ("neutral-clock-001", 650.0, false, 2, 2, 450.0),
        ("neutral-clock-002", 777.0, true, 2, 0, 450.0),
        ("neutral-clock-003", 0.0, false, 4, 2, 250.0),
    ][which];
    (
        ClockedExtensionCommand {
            key,
            phase_id: PHASE,
            expected_revision: which as u64,
            elapsed_ms,
            paused,
        },
        ClockedExtensionReceipt {
            revision: which as u64 + 1,
            clock_ticks: ticks,
            batch,
        },
        debt,
    )
}

#[test]
fn child_clocked_interval() {
    let Some(path) = std::env::var_os(CHILD_PATH) else {
        return;
    };
    let index: usize = std::env::var(CHILD_INTERVAL).unwrap().parse().unwrap();
    let plan = plan();
    let mut owner =
        ClockedExtensionCheckpoint::open(&PathBuf::from(path), &specs(), PHASE, &plan).unwrap();
    let (command, receipt, debt) = interval(index);
    assert_eq!(
        owner.submit(command).unwrap(),
        CommandOutcome::Applied(receipt)
    );
    assert_eq!(owner.clock_status().unwrap().counters.debt_ms, debt);
}

#[test]
fn real_fixed_ticks_pause_and_debt_share_one_checkpoint_through_subprocess_restart() {
    let dir = Temp::new();
    let complete = dir.0.join("complete");
    let split = dir.0.join("split");
    let plan = plan();
    let mut direct =
        ClockedExtensionCheckpoint::create(&complete, &specs(), &seed(), PHASE, &plan, config())
            .unwrap();
    drop(
        ClockedExtensionCheckpoint::create(&split, &specs(), &seed(), PHASE, &plan, config())
            .unwrap(),
    );
    assert!(ExtensionCheckpoint::open(&split, &specs()).is_err());
    assert!(ReceiptedExtensionCheckpoint::open(&split, &specs(), PHASE, &plan).is_err());
    for (index, (counter, signal)) in [(12, [5, 0, 7, 0]), (12, [5, 0, 7, 0]), (31, [12, 0, 19, 0])]
        .into_iter()
        .enumerate()
    {
        let (command, receipt, debt) = interval(index);
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child_clocked_interval"])
            .env(CHILD_PATH, &split)
            .env(CHILD_INTERVAL, index.to_string())
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "stdout: {:?}; stderr: {:?}",
            child.stdout,
            child.stderr
        );
        assert_eq!(
            direct.submit(command).unwrap(),
            CommandOutcome::Applied(receipt)
        );
        let committed = fs::read(&split).unwrap();
        assert_eq!(fs::read(&complete).unwrap(), committed);
        let mut restarted =
            ClockedExtensionCheckpoint::open(&split, &specs(), PHASE, &plan).unwrap();
        assert_eq!(restarted.clock_status().unwrap().counters.debt_ms, debt);
        assert_eq!(restarted.get(COUNTER), Some(&[counter, 0][..]));
        assert_eq!(restarted.get(SIGNAL), Some(signal.as_slice()));
        assert_eq!(
            restarted.submit(command).unwrap(),
            CommandOutcome::Replayed(receipt)
        );
        assert_eq!(fs::read(&split).unwrap(), committed);
    }
}

fn fail_second(
    view: ExtensionSnapshot<'_>,
    output: &mut ExtensionDraft,
) -> Result<(), &'static str> {
    if view.step().unwrap().tick == 2 {
        return Err("failed later tick and component");
    }
    shift(view, output)
}

#[test]
fn second_tick_failure_preserves_clock_components_receipt_and_source_bytes() {
    let dir = Temp::new();
    let file = dir.0.join("source");
    let mut plan = plan();
    plan[0].process = fail_second;
    let mut owner =
        ClockedExtensionCheckpoint::create(&file, &specs(), &seed(), PHASE, &plan, config())
            .unwrap();
    let before = fs::read(&file).unwrap();
    let request = ClockedExtensionCommand {
        key: "neutral-late-001",
        phase_id: PHASE,
        expected_revision: 0,
        elapsed_ms: 250.0,
        paused: false,
    };
    assert!(matches!(
        owner.submit(request),
        Err(ClockedExtensionError::Phase(_))
    ));
    assert_eq!(owner.revision(), 0);
    assert_eq!(owner.clock_status().unwrap().counters.ticks, 0);
    assert_eq!(owner.clock_status().unwrap().counters.debt_ms, 0.0);
    assert_eq!(owner.get(COUNTER), Some(&[5, 0][..]));
    assert_eq!(owner.get(SIGNAL), Some(&[1, 0, 2, 0][..]));
    assert_eq!(fs::read(&file).unwrap(), before);
    assert_eq!(
        owner
            .submit(ClockedExtensionCommand {
                elapsed_ms: 100.0,
                ..request
            })
            .unwrap(),
        CommandOutcome::Applied(ClockedExtensionReceipt {
            revision: 1,
            clock_ticks: 1,
            batch: 1
        })
    );
    let committed = fs::read(&file).unwrap();
    assert!(matches!(
        owner.submit(request),
        Err(ClockedExtensionError::Receipt(_))
    ));
    assert_eq!(fs::read(&file).unwrap(), committed);
}

#[test]
fn invalid_duration_stale_handle_and_invalid_receipt_leave_published_state_untouched() {
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let temp = Temp::new();
    let source = temp.0.join("owner");
    let bad = temp.0.join("bad-receipt");
    let plan = plan();
    let mut owner =
        ClockedExtensionCheckpoint::create(&source, &specs(), &seed(), PHASE, &plan, config())
            .unwrap();
    let mut stale = ClockedExtensionCheckpoint::open(&source, &specs(), PHASE, &plan).unwrap();
    let prior = fs::read(&source).unwrap();
    let (command, _, _) = interval(0);
    for duration in [f64::NAN, f64::INFINITY, -1.0] {
        assert!(
            owner
                .submit(ClockedExtensionCommand {
                    elapsed_ms: duration,
                    ..command
                })
                .is_err()
        );
    }
    assert_eq!(fs::read(&source).unwrap(), prior);
    owner.submit(command).unwrap();
    let published = fs::read(&source).unwrap();
    assert!(matches!(
        stale.submit(command),
        Err(ClockedExtensionError::StaleOwner)
    ));
    assert_eq!(stale.revision(), 0);
    assert_eq!(fs::read(&source).unwrap(), published);
    let native = command_checkpoint::load(&source).unwrap();
    let mut receipts = CommandReceipts::default();
    let mut recorded = native.receipts.snapshot().remove(0);
    // Valid generic envelope, invalid typed clock receipt: reported tick
    // frontier no longer agrees with the clock and whole stage.
    recorded.response[8] ^= 1;
    receipts.restore(vec![recorded]).unwrap();
    command_checkpoint::save(&bad, &native.state, &receipts).unwrap();
    assert!(matches!(
        ClockedExtensionCheckpoint::open(&bad, &specs(), PHASE, &plan),
        Err(ClockedExtensionError::InvalidReceipt)
    ));
}

const OBS_CHILD: &str = "SIMUMONDE_CLOCKED_OBSERVATION_CHILD";
const OBS_DIR: &str = "SIMUMONDE_CLOCKED_OBSERVATION_DIR";

fn observe(owner: &ClockedExtensionCheckpoint<'_, &'static str>) -> Vec<u8> {
    use simumonde_core::render_frame::ObservedAgent;
    let snapshot = owner
        .observe(|committed| {
            let count = u16::from_le_bytes(committed.get(COUNTER).unwrap().try_into().unwrap());
            let signal = committed.get(SIGNAL).unwrap();
            vec![ObservedAgent {
                id: 1,
                x: f32::from(count),
                y: f32::from(u16::from_le_bytes(signal[..2].try_into().unwrap())),
                moving: false,
                at_goal: false,
            }]
        })
        .unwrap();
    let mut bytes = Vec::new();
    snapshot.write_to(&mut bytes).unwrap();
    bytes
}

#[test]
fn observation_child() {
    use simumonde_core::render_frame::ClockedObservation;
    let Some(mode) = std::env::var_os(OBS_CHILD) else {
        return;
    };
    let dir = PathBuf::from(std::env::var_os(OBS_DIR).unwrap());
    match mode.to_str().unwrap() {
        "export" => {
            let plan = plan();
            let owner =
                ClockedExtensionCheckpoint::open(&dir.join("owner"), &specs(), PHASE, &plan)
                    .unwrap();
            fs::write(dir.join("reopened"), observe(&owner)).unwrap();
        }
        "consume" => {
            // Consumer accepts only observation files and cannot reopen the owner.
            let before = fs::read(dir.join("running")).unwrap();
            let current = fs::read(dir.join("reopened")).unwrap();
            let before = ClockedObservation::read_exact_from(&before[..], PHASE).unwrap();
            let current = ClockedObservation::read_exact_from(&current[..], PHASE).unwrap();
            assert_eq!(before.frame.tick, 2);
            assert_eq!(before.frame.time_seconds.to_bits(), 0.2_f64.to_bits());
            assert_eq!(before.revision, 1);
            assert_eq!(current.revision, 2);
            assert_eq!(before.frame, current.frame);
            assert_eq!(current.frame.agents[0].x, 12.0);
            assert_eq!(current.frame.agents[0].y, 5.0);
        }
        _ => panic!("unexpected observation child mode"),
    }
}

#[test]
fn committed_observation_matches_reopened_bytes_and_separate_consumer() {
    use simumonde_core::{
        extension_checkpoint::ClockedObservationError,
        render_frame::{ClockedObservation, FrameError, ObservedAgent},
    };
    let dir = Temp::new();
    let path = dir.0.join("owner");
    let processors = plan();
    let mut owner =
        ClockedExtensionCheckpoint::create(&path, &specs(), &seed(), PHASE, &processors, config())
            .unwrap();
    let cmd = |key, expected_revision, elapsed_ms, paused| ClockedExtensionCommand {
        key,
        phase_id: PHASE,
        expected_revision,
        elapsed_ms,
        paused,
    };
    owner
        .submit(cmd("aaaaaaaaaaaaaaaa", 0, 250.0, false))
        .unwrap();
    let running = observe(&owner);
    fs::write(dir.0.join("running"), &running).unwrap();
    let stale = ClockedExtensionCheckpoint::open(&path, &specs(), PHASE, &processors).unwrap();
    owner
        .submit(cmd("bbbbbbbbbbbbbbbb", 1, 150.0, true))
        .unwrap();
    let paused = observe(&owner);
    let unchanged = fs::read(&path).unwrap();
    assert!(matches!(
        stale.observe(|_| panic!("stale snapshot must not run projection")),
        Err(ClockedObservationError::Owner(
            ClockedExtensionError::StaleOwner
        ))
    ));
    assert!(matches!(
        owner.observe(|_| vec![ObservedAgent {
            id: 0,
            x: 0.0,
            y: 0.0,
            moving: false,
            at_goal: false,
        }]),
        Err(ClockedObservationError::Frame(FrameError::InvalidFrame))
    ));
    for len in 0..paused.len() {
        assert!(ClockedObservation::read_exact_from(&paused[..len], PHASE).is_err());
    }
    assert!(ClockedObservation::read_exact_from(&paused[..], PHASE + 1).is_err());
    for corrupt in [
        [b"SMCFRM02".as_slice(), &paused[8..]].concat(),
        [paused.as_slice(), &[0]].concat(),
        [&paused[..paused.len() - 1], &[0x80]].concat(),
    ] {
        assert!(ClockedObservation::read_exact_from(&corrupt[..], PHASE).is_err());
    }
    let run_child = |mode: &str| {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "observation_child"])
            .env(OBS_CHILD, mode)
            .env(OBS_DIR, &dir.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    };
    drop(owner);
    run_child("export");
    assert_eq!(fs::read(dir.0.join("reopened")).unwrap(), paused);
    assert_eq!(fs::read(&path).unwrap(), unchanged);
    // The second process must not depend on the checkpoint (nor on a writer).
    fs::rename(&path, dir.0.join("verified_owner")).unwrap();
    run_child("consume");
    assert_eq!(fs::read(dir.0.join("verified_owner")).unwrap(), unchanged);
}

#[test]
fn offline_observation_uses_the_snapshot_frontier_without_its_owner() {
    use simumonde_core::render_frame::ObservedAgent;
    let dir = Temp::new();
    let path = dir.0.join("owner");
    let processors = plan();
    let specs = specs();
    let mut owner =
        ClockedExtensionCheckpoint::create(&path, &specs, &seed(), PHASE, &processors, config())
            .unwrap();
    owner
        .submit(ClockedExtensionCommand {
            key: "aaaaaaaaaaaaaaaa",
            phase_id: PHASE,
            expected_revision: 0,
            elapsed_ms: 250.0,
            paused: false,
        })
        .unwrap();
    let bytes = fs::read(&path).unwrap();
    drop(owner);
    fs::remove_file(path).unwrap();
    let offline = ClockedExtensionCheckpoint::observe_snapshot(
        &bytes,
        &specs,
        PHASE,
        &processors,
        |clock, _| {
            assert_eq!(clock.counters.ticks, 2);
            Ok(vec![ObservedAgent {
                id: 1,
                x: 8.0,
                y: 3.0,
                moving: false,
                at_goal: false,
            }])
        },
    )
    .unwrap();
    assert_eq!(offline.phase_id, PHASE);
    assert_eq!(offline.revision, 1);
    assert_eq!(offline.frame.time_seconds.to_bits(), 0.2_f64.to_bits());
    assert_eq!(offline.frame.agents[0].y, 3.0);
    for input in [&bytes[..bytes.len() - 1], b"bad"] {
        assert!(
            ClockedExtensionCheckpoint::observe_snapshot(
                input,
                &specs,
                PHASE,
                &processors,
                |_, _| panic!("unvalidated projection"),
            )
            .is_err()
        );
    }
}
