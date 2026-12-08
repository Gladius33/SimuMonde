use simumonde_core::{
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ClockedExtensionError,
        ExtensionProcessor, ExtensionSchema, ExtensionSection, ExtensionSpec,
    },
    scheduler::Config,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const PHASE: u32 = 17;
const SCHEMA: ExtensionSchema = ExtensionSchema {
    namespace: "neutral.digest",
    version: 1,
};
const SPECS: [ExtensionSpec; 1] = [ExtensionSpec {
    schema: SCHEMA,
    max_payload: 8,
    validate: |bytes| bytes.len() == 8,
}];
const PROCESSORS: [ExtensionProcessor<&'static str>; 1] = [ExtensionProcessor {
    schema: SCHEMA,
    process: |view, output| {
        let step = view.step().ok_or("missing tick")?;
        let raw = view.get(SCHEMA).ok_or("missing digest")?;
        let value = u64::from_le_bytes(raw.try_into().map_err(|_| "invalid digest")?);
        output
            .extend(&value.wrapping_mul(31).wrapping_add(step.tick).to_le_bytes())
            .map_err(|_| "digest draft")
    },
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
                "neutral-clock-compare-{}-{nonce}-{suffix}",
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

type Owner = ClockedExtensionCheckpoint<'static, &'static str>;

fn create(path: &Path, seed: u64, phase: u32) -> Owner {
    Owner::create(
        path,
        &SPECS,
        &[ExtensionSection {
            schema: SCHEMA,
            payload: &seed.to_le_bytes(),
        }],
        phase,
        &PROCESSORS,
        Config::default(),
    )
    .unwrap()
}

fn advance(owner: &mut Owner, prefix: &str, duration: f64, count: usize) {
    for _ in 0..count {
        let revision = owner.revision();
        owner
            .submit(ClockedExtensionCommand {
                key: &format!("neutral-{prefix}-{revision:08}"),
                phase_id: PHASE,
                expected_revision: revision,
                elapsed_ms: duration,
                paused: false,
            })
            .unwrap();
    }
}

#[test]
fn different_wakeups_and_reopens_preserve_exact_section_and_clock_frontier() {
    let dir = Scratch::new();
    let left_path = dir.0.join("left");
    let right_path = dir.0.join("right");
    let mut left = create(&left_path, 731, PHASE);
    let mut right = create(&right_path, 731, PHASE);
    advance(&mut left, "left", 100.0, 50);
    advance(&mut right, "right", 50.0, 100);
    drop((left, right));
    let mut left = Owner::open(&left_path, &SPECS, PHASE, &PROCESSORS).unwrap();
    let mut right = Owner::open(&right_path, &SPECS, PHASE, &PROCESSORS).unwrap();
    advance(&mut left, "left", 100.0, 50);
    advance(&mut right, "right", 50.0, 100);
    let left_bytes = std::fs::read(&left_path).unwrap();
    let right_bytes = std::fs::read(&right_path).unwrap();
    assert_ne!(left_bytes, right_bytes);
    let comparison = left.compare_publications(&right).unwrap();
    assert!(!comparison.same_publication_bytes);
    assert_eq!(
        comparison.execution,
        left.compare_committed(&right).unwrap()
    );
    assert!(
        left.compare_publications(&left)
            .unwrap()
            .same_publication_bytes
    );
    let result = comparison.execution;
    assert_eq!((result.left_revision, result.right_revision), (100, 200));
    assert!(
        result.same_profile
            && result.same_clock_frontier
            && result.same_clock_diagnostics
            && result.same_sections
            && result.same_execution_state
    );
    let expected = (1..=100).fold(731_u64, |state, tick| {
        state.wrapping_mul(31).wrapping_add(tick)
    });
    assert_eq!(left.get(SCHEMA).unwrap(), expected.to_le_bytes());
    assert_eq!(std::fs::read(&left_path).unwrap(), left_bytes);
    assert_eq!(std::fs::read(&right_path).unwrap(), right_bytes);
}

#[test]
fn comparisons_distinguish_state_diagnostics_profiles_and_staleness() {
    let dir = Scratch::new();
    let a_path = dir.0.join("a");
    let b_path = dir.0.join("b");
    let mut a = create(&a_path, 100, PHASE);
    let mut b = create(&b_path, 100, PHASE);
    advance(&mut a, "one", 200.0, 1);
    advance(&mut b, "two", 100.0, 2);
    let result = a.compare_committed(&b).unwrap();
    assert!(result.same_execution_state && !result.same_clock_diagnostics);

    let mut other = create(&dir.0.join("other"), 101, PHASE);
    advance(&mut other, "other", 100.0, 2);
    let result = a.compare_committed(&other).unwrap();
    assert!(result.same_clock_frontier && !result.same_sections && !result.same_execution_state);

    let wrong = create(&dir.0.join("wrong"), 100, PHASE + 1);
    assert!(!a.compare_committed(&wrong).unwrap().same_profile);
    let stale = Owner::open(&b_path, &SPECS, PHASE, &PROCESSORS).unwrap();
    advance(&mut b, "two", 50.0, 1);
    let result = a.compare_committed(&b).unwrap();
    assert!(result.same_sections && !result.same_clock_frontier && !result.same_execution_state);
    assert!(matches!(
        a.compare_committed(&stale),
        Err(ClockedExtensionError::StaleOwner)
    ));
}
