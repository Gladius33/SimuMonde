use simumonde_core::command_checkpoint::{self, CommandCheckpoint};
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let salt = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        for _ in 0..64 {
            let suffix = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simumonde-scenario-verify-{}-{salt}-{suffix}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => panic!("create verification scratch: {e}"),
            }
        }
        panic!("no available verification scratch");
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_simumonde-scenario"))
}
fn run(args: &[&OsStr]) -> Output {
    binary().args(args).output().unwrap()
}
fn word(s: &str) -> &OsStr {
    OsStr::new(s)
}
fn ok(result: Output) -> String {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}
fn denied(result: Output) -> String {
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    String::from_utf8(result.stderr).unwrap()
}
fn init(checkpoint: &Path, instructions: &str) {
    let source = checkpoint.with_extension("plan");
    fs::write(&source, instructions).unwrap();
    ok(run(&[
        word("init"),
        checkpoint.as_os_str(),
        word("50"),
        word("1"),
        source.as_os_str(),
    ]));
}
fn verify(checkpoint: &Path, expected: Option<&Path>) -> Output {
    let mut args = vec![word("verify"), checkpoint.as_os_str()];
    if let Some(expected) = expected {
        args.push(expected.as_os_str());
    }
    run(&args)
}
fn fork(from: &Path, to: &Path) {
    ok(run(&[word("fork"), from.as_os_str(), to.as_os_str()]));
}
fn advance(checkpoint: &Path, key: &str, elapsed: &str) -> Output {
    run(&[
        word("advance"),
        checkpoint.as_os_str(),
        word(key),
        word(elapsed),
    ])
}
fn batch(checkpoint: &Path, workload: &Path) -> Output {
    run(&[
        word("advance-workload"),
        checkpoint.as_os_str(),
        workload.as_os_str(),
    ])
}

#[test]
fn verify_exit_and_exact_reference_survive_a_committed_but_unacknowledged_command() {
    let temp = Scratch::new();
    let live = temp.0.join("live.bin");
    let expected = temp.0.join("expected.bin");
    init(&live, "add 0 2\ndraw 1 97\nmul 0 3\nset 3 -8\n");
    fork(&live, &expected);
    let initial = fs::read(&live).unwrap();

    // Real process writes its successful response only after publication.
    // Close the public output pipe so the application cannot acknowledge it.
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let result = binary()
        .args([
            word("advance"),
            live.as_os_str(),
            word("verify-uncertain-01"),
            word("175"),
        ])
        .stdout(Stdio::from(writer))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
        .wait_with_output()
        .unwrap();
    assert!(!result.status.success(), "{result:?}");
    assert!(fs::read(&live).unwrap() != initial);
    let snapshot = fs::read(&live).unwrap();
    assert!(denied(verify(&live, Some(&expected))).contains("differ"));
    assert_eq!(fs::read(&expected).unwrap(), initial);
    assert_eq!(fs::read(&live).unwrap(), snapshot);
    ok(advance(&expected, "verify-uncertain-01", "175"));
    assert_eq!(fs::read(&expected).unwrap(), snapshot);

    let verified = ok(verify(&live, Some(&expected)));
    assert!(verified.contains(r#""verified":true"#));
    assert!(verified.contains(r#""complete_clock_history":true"#));
    assert!(verified.contains(r#""retained_receipts":1"#));
    assert!(verified.contains(r#""exact_reference_match":true"#));
    assert!(ok(verify(&live, None)).contains(r#""exact_reference_match":null"#));
    assert!(ok(advance(&live, "verify-uncertain-01", "175")).contains(r#""outcome":"replayed""#));
    assert_eq!(fs::read(&live).unwrap(), snapshot);
    assert_eq!(fs::read(&expected).unwrap(), snapshot);
}

#[test]
fn verification_never_promotes_staging_or_repairs_crc_valid_typed_mismatches() {
    let temp = Scratch::new();
    let live = temp.0.join("live.bin");
    let old = temp.0.join("frontier.bin");
    let newer = temp.0.join("advanced-branch.bin");
    let stage = temp.0.join(".simumonde-stage-17-1");
    let input = temp.0.join("late-failure.workload");
    init(&live, "add 0 1\nadd 0 1\nrequire 0 999\n");
    ok(advance(&live, "verified-frontier-01", "50"));
    fork(&live, &old);
    fork(&live, &newer);
    ok(advance(&newer, "verified-unpublished-01", "50"));
    let proposal = fs::read(&newer).unwrap();
    fs::write(&stage, &proposal).unwrap();
    let saved = fs::read(&live).unwrap();

    fs::write(
        &input,
        "verified-unpublished-01 50\nverified-late-failure-01 50\n",
    )
    .unwrap();
    assert!(denied(batch(&live, &input)).contains("require failed"));
    assert!(ok(verify(&live, Some(&old))).contains(r#""exact_reference_match":true"#));
    denied(verify(&stage, None));
    assert!(denied(verify(&live, Some(&stage))).contains("invalid exact reference"));
    assert!(denied(verify(&live, Some(&newer))).contains("differ"));
    assert_eq!(fs::read(&stage).unwrap(), proposal);

    let bad = temp.0.join("not-a-valid-scenario.bin");
    let CommandCheckpoint {
        mut state,
        receipts,
    } = command_checkpoint::load(&live).unwrap();
    state[0] ^= 0x40;
    command_checkpoint::save(&bad, &state, &receipts).unwrap();
    let rejected = fs::read(&bad).unwrap();
    assert!(denied(verify(&bad, None)).contains("not a native scenario checkpoint"));
    assert!(denied(verify(&live, Some(&bad))).contains("invalid exact reference"));
    assert_eq!(fs::read(&bad).unwrap(), rejected);
    assert_eq!(fs::read(&live).unwrap(), saved);
    assert_eq!(fs::read(&old).unwrap(), saved);
    assert_eq!(fs::read(&newer).unwrap(), proposal);
}

#[test]
fn verification_reports_bounded_assurance_when_the_retention_window_is_full() {
    use simumonde_core::command_receipts::RECEIPT_LIMIT;
    let temp = Scratch::new();
    let live = temp.0.join("retained.bin");
    let input = temp.0.join("timing.workload");
    init(&live, "add 0 1\n");
    ok(advance(&live, "old-verify-interval", "50"));
    for group in 0..(RECEIPT_LIMIT / 32) {
        let script: String = (0..32)
            .map(|column| format!("verify-window-{group:04}-{column:02} 0\n"))
            .collect();
        fs::write(&input, script).unwrap();
        ok(batch(&live, &input));
    }
    let bytes = fs::read(&live).unwrap();
    let verdict = ok(verify(&live, None));
    assert!(verdict.contains(r#""assurance":"bounded-retained-chain""#));
    assert!(verdict.contains(r#""complete_clock_history":false"#));
    assert!(verdict.contains(&format!(r#""retained_receipts":{RECEIPT_LIMIT}"#)));
    assert!(verdict.contains(&format!(
        r#""retained_successor_transitions":{}"#,
        RECEIPT_LIMIT - 1
    )));
    assert_eq!(fs::read(&live).unwrap(), bytes);
}
