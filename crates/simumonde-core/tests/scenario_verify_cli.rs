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

// A real inherited file handle opened read-only cannot accept writes. Unlike
// a pipe, this does not depend on concurrent child processes closing readers.
fn run_with_unwritable_stdout(args: &[&OsStr], output_file: &Path) -> Output {
    let sentinel = b"stdout target must remain unchanged";
    fs::write(output_file, sentinel).unwrap();
    let result = binary()
        .args(args)
        .stdout(Stdio::from(fs::File::open(output_file).unwrap()))
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(fs::read(output_file).unwrap(), sentinel);
    assert!(!result.status.success(), "{result:?}");
    assert!(result.stdout.is_empty(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stderr).starts_with("cannot write result:"));
    result
}

#[test]
fn verify_exit_and_exact_reference_survive_a_committed_but_unacknowledged_command() {
    let temp = Scratch::new();
    let live = temp.0.join("live.bin");
    let expected = temp.0.join("expected.bin");
    init(&live, "add 0 2\ndraw 1 97\nmul 0 3\nset 3 -8\n");
    fork(&live, &expected);
    let initial = fs::read(&live).unwrap();

    run_with_unwritable_stdout(
        &[
            word("advance"),
            live.as_os_str(),
            word("verify-uncertain-01"),
            word("175"),
        ],
        &temp.0.join("read-only-stdout"),
    );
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
fn verify_exact_batch_survives_lost_stdout_and_retries_without_advancing() {
    let temp = Scratch::new();
    let live = temp.0.join("live.bin");
    let reference = temp.0.join("reference.bin");
    let workload = temp.0.join("two-intervals.workload");
    init(&live, "add 0 2\ndraw 1 97\nmul 0 3\nset 3 -8\n");
    fork(&live, &reference);
    let initial = fs::read(&live).unwrap();
    fs::write(
        &workload,
        "batch-uncertain-01 100\nbatch-uncertain-02 100\n",
    )
    .unwrap();

    run_with_unwritable_stdout(
        &[
            word("advance-workload"),
            live.as_os_str(),
            workload.as_os_str(),
        ],
        &temp.0.join("read-only-stdout"),
    );
    let published = fs::read(&live).unwrap();
    assert_ne!(published, initial);
    assert_eq!(fs::read(&reference).unwrap(), initial);
    assert!(denied(verify(&live, Some(&reference))).contains("differ"));
    ok(batch(&reference, &workload));
    assert_eq!(fs::read(&reference).unwrap(), published);
    let verdict = ok(verify(&live, Some(&reference)));
    assert!(verdict.contains(r#""exact_reference_match":true"#));
    assert!(verdict.contains(r#""retained_receipts":2"#));

    let retried = ok(batch(&live, &workload));
    assert!(retried.starts_with(r#"{"applied":0,"replayed":2,"results":["#));
    assert_eq!(fs::read(&live).unwrap(), published);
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

fn compare(left: &Path, right: &Path) -> Output {
    run(&[word("compare"), left.as_os_str(), right.as_os_str()])
}

#[test]
fn compare_stopped_scenarios_separates_continuation_from_wakeups_and_receipts() {
    let temp = Scratch::new();
    let left = temp.0.join("left.bin");
    let right = temp.0.join("right.bin");
    init(&left, "add 0 2\ndraw 1 97\nmul 0 3\nset 3 -8\n");
    fork(&left, &right);

    // Every advance opens the last publication in a fresh process. The two
    // histories reach the same tick through different groupings and keys.
    ok(advance(&left, "scenario-cadence-left01", "200"));
    ok(advance(&right, "scenario-cadence-right1", "100"));
    ok(advance(&right, "scenario-cadence-right2", "100"));
    let left_bytes = fs::read(&left).unwrap();
    let right_bytes = fs::read(&right).unwrap();
    assert_ne!(left_bytes, right_bytes);
    let output = ok(compare(&left, &right));
    assert_eq!(
        output.trim(),
        concat!(
            r#"{"scope":"neutral-published-scenario-v2","exact_bytes":false,"same_execution_state":true,"same_plan":true,"same_clock_frontier":true,"same_registers":true,"same_rng_state":true,"#,
            r#""same_scheduler_diagnostics":false,"same_receipt_window":false,"left_ticks":4,"right_ticks":4,"left_retained_receipts":1,"right_retained_receipts":2}"#,
        ),
    );
    assert_eq!(fs::read(&left).unwrap(), left_bytes);
    assert_eq!(fs::read(&right).unwrap(), right_bytes);
    assert!(ok(compare(&left, &left)).contains(r#""exact_bytes":true"#));

    let common = "scenario-fresh-continue";
    assert_eq!(
        ok(advance(&left, common, "150")),
        ok(advance(&right, common, "150")),
    );

    // A sub-tick advance preserves tick, registers and RNG but changes debt.
    ok(advance(&right, "scenario-next-subtick", "25"));
    let different = ok(compare(&left, &right));
    assert!(different.contains(r#""same_execution_state":false"#));
    assert!(different.contains(r#""same_clock_frontier":false"#));
    assert!(different.contains(r#""same_registers":true"#));
    assert!(different.contains(r#""same_rng_state":true"#));
    assert!(different.contains(r#""left_ticks":7,"right_ticks":7"#));
}

#[test]
fn compare_distinguishes_plans_and_never_uses_an_invalid_right_publication() {
    let temp = Scratch::new();
    let left = temp.0.join("left.bin");
    let right = temp.0.join("right.bin");
    init(&left, "add 0 2\n");
    init(&right, "add 0 7\n");
    let different = ok(compare(&left, &right));
    assert!(different.contains(r#""same_execution_state":false"#));
    assert!(different.contains(r#""same_plan":false"#));
    assert!(different.contains(r#""same_clock_frontier":true"#));
    assert!(different.contains(r#""same_registers":true"#));

    let invalid = temp.0.join("invalid.bin");
    command_checkpoint::save(&invalid, b"wrong-typed-payload", &Default::default()).unwrap();
    let bad_bytes = fs::read(&invalid).unwrap();
    let left_bytes = fs::read(&left).unwrap();
    assert!(denied(compare(&left, &invalid)).contains("right checkpoint:"));
    assert_eq!(fs::read(&invalid).unwrap(), bad_bytes);
    assert_eq!(fs::read(&left).unwrap(), left_bytes);
}

#[test]
fn recovery_diagnostic_distinguishes_valid_scenario_and_foreign_v2_without_promoting() {
    let temp = Scratch::new();
    let live = temp.0.join("live.bin");
    let missing = temp.0.join("missing.bin");
    let stage = temp.0.join(".simumonde-stage-77-4");
    init(&live, "draw 0 17\nadd 1 4\n");
    ok(advance(&live, "scenario-recovery-case01", "75"));
    let old = fs::read(&live).unwrap();
    let inspect = |committed: &Path| {
        run(&[
            word("recovery-inspect"),
            committed.as_os_str(),
            stage.as_os_str(),
        ])
    };

    let foreign = temp.0.join("foreign.bin");
    let result = Command::new(env!("CARGO_BIN_EXE_simumonde-clock"))
        .args([word("init"), foreign.as_os_str()])
        .output()
        .unwrap();
    ok(result);
    let foreign_bytes = fs::read(foreign).unwrap();
    fs::write(&stage, &foreign_bytes).unwrap();
    let actual = ok(inspect(&live));
    assert_eq!(
        actual.trim(),
        r#"{"scope":"neutral-scenario-recovery-v1","committed":"valid-scenario-state","staging":"rejected-scenario-state","authority":"committed-path-only","retained_receipt_chain_checked":false}"#
    );
    assert_eq!(fs::read(&live).unwrap(), old);
    assert_eq!(fs::read(&stage).unwrap(), foreign_bytes);

    fs::write(&stage, &old).unwrap();
    let actual = ok(inspect(&missing));
    assert!(actual.contains(r#""committed":"missing","staging":"valid-scenario-state""#));
    assert!(!missing.exists());
    assert_eq!(fs::read(&stage).unwrap(), old);
    assert!(denied(verify(&stage, None)).contains("InvalidPath"));

    fs::write(&stage, &old[..old.len() - 1]).unwrap();
    assert!(ok(inspect(&live)).contains(r#""staging":"invalid-envelope""#));
    assert_eq!(fs::read(&live).unwrap(), old);
}

#[test]
fn profile_advance_measures_actual_candidate_steps_without_publishing() {
    let temp = Scratch::new();
    let live = temp.0.join("live.bin");
    init(&live, "draw 0 17\nadd 1 4\n");
    let before = fs::read(&live).unwrap();
    let profile = |elapsed| run(&[word("profile-advance"), live.as_os_str(), word(elapsed)]);

    let zero = ok(profile("0"));
    assert!(zero.contains(r#""count":0"#));
    assert!(zero.contains(r#""budget_status":"no-samples","budget_pct_p95":null"#));
    let measured = ok(profile("125"));
    assert!(measured.contains(r#""published":false,"measurement":"callbacks-only","count":2"#));
    assert!(measured.contains(r#""budget_status":"finite""#));
    assert!(!measured.contains("NaN"));
    assert!(!measured.contains(":inf"));
    assert_eq!(fs::read(&live).unwrap(), before);
    let (_, prediction) = measured.trim().split_once(r#","predicted":"#).unwrap();
    let predicted = prediction.strip_suffix('}').unwrap();
    let committed = ok(advance(&live, "scenario-profile-compare", "125"));
    assert_eq!(
        committed.trim(),
        format!(r#"{{"outcome":"applied","result":{predicted}}}"#)
    );
}

#[test]
fn profile_advance_rejects_late_failure_without_partial_timing_or_checkpoint() {
    let temp = Scratch::new();
    let live = temp.0.join("live.bin");
    init(&live, "add 0 7\nrequire 0 999\n");
    let before = fs::read(&live).unwrap();
    let output = run(&[word("profile-advance"), live.as_os_str(), word("100")]);
    assert!(denied(output).contains("require failed at tick 2"));
    assert_eq!(fs::read(&live).unwrap(), before);
}

#[test]
fn exact_advance_receipt_is_read_only_even_with_a_writer_lease() {
    let dir = Scratch::new();
    let checkpoint = dir.0.join("scenario");
    init(&checkpoint, "draw 0 17\n");
    ok(advance(&checkpoint, "retained-advance-01", "50"));
    let exact = fs::read(&checkpoint).unwrap();
    let _writer = command_checkpoint::CheckpointWriter::acquire(&checkpoint).unwrap();
    let names = || {
        let mut files: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|file| file.unwrap().file_name())
            .collect();
        files.sort();
        files
    };
    let before = names();
    let lookup = |key, elapsed| {
        run(&[
            word("verify-advance-receipt"),
            checkpoint.as_os_str(),
            word(key),
            word(elapsed),
        ])
    };
    assert_eq!(
        ok(lookup("retained-advance-01", "50")).trim(),
        r#"{"schema":"simumonde-scenario-advance-receipt-v1","matched":true}"#
    );
    denied(lookup("retained-advance-01", "49"));
    denied(lookup("absent-advance-01", "50"));
    assert_eq!(names(), before);
    assert_eq!(fs::read(&checkpoint).unwrap(), exact);
}

#[test]
fn independent_journal_verifies_interrupted_neutral_publication_from_origin() {
    let temp = Scratch::new();
    let origin = temp.0.join("origin.bin");
    let wrong = temp.0.join("wrong-origin.bin");
    let live = temp.0.join("resumed.bin");
    let journal = temp.0.join("expected.workload");
    init(&origin, "add 0 2\ndraw 1 97\nmul 0 3\nset 3 -8\n");
    init(&wrong, "add 0 3\ndraw 1 97\nmul 0 3\nset 3 -8\n");
    fork(&origin, &live);
    let initial = fs::read(&origin).unwrap();
    let key1 = "journal-entry-01";
    let key2 = "journal-entry-02";
    run_with_unwritable_stdout(
        &[word("advance"), live.as_os_str(), word(key1), word("115")],
        &temp.0.join("read-only-stdout"),
    );
    assert!(ok(advance(&live, key1, "115")).contains(r#""outcome":"replayed""#));
    ok(advance(&live, key2, "50"));
    let saved = fs::read(&live).unwrap();
    let inspect = |origin: &Path| {
        run(&[
            word("verify-journal"),
            origin.as_os_str(),
            journal.as_os_str(),
            live.as_os_str(),
        ])
    };

    let valid = format!("{key1} 115\n{key2} 50\n");
    fs::write(&journal, &valid).unwrap();
    let verified = ok(inspect(&origin));
    assert!(verified.starts_with(r#"{"verified":true,"journal_intervals":2,"state":"#));
    assert!(verified.contains(r#""tick":3"#));
    assert!(verified.contains(r#""debt_ms":15"#));
    assert!(denied(inspect(&wrong)).contains("ordered published receipts"));
    assert!(denied(inspect(&live)).contains("initial checkpoint"));
    for (bad, expected) in [
        (format!("{key1} 115\n"), "cover every"),
        (
            format!("{key2} 50\n{key1} 115\n"),
            "ordered published receipts",
        ),
        (
            format!("{key1} 116\n{key2} 50\n"),
            "ordered published receipts",
        ),
    ] {
        fs::write(&journal, &bad).unwrap();
        assert!(denied(inspect(&origin)).contains(expected));
        assert_eq!(fs::read_to_string(&journal).unwrap(), bad);
    }
    fs::write(&journal, &valid).unwrap();
    assert_eq!(ok(inspect(&origin)), verified);
    assert_eq!(fs::read(&origin).unwrap(), initial);
    assert_eq!(fs::read(&live).unwrap(), saved);
}

#[test]
fn journal_prefix_refuses_different_command_history_at_the_same_tick_and_state() {
    let temp = Scratch::new();
    let initial = temp.0.join("initial");
    let prefix = temp.0.join("prefix");
    let rival = temp.0.join("wrong-prefix");
    let final_path = temp.0.join("current");
    let journal = temp.0.join("expected.workload");
    init(&initial, "add 0 3\ndraw 1 101\n");
    fork(&initial, &prefix);
    fork(&initial, &rival);
    let first = ok(advance(&prefix, "journal-prefix-01", "50"));
    assert_eq!(ok(advance(&rival, "journal-prefix-bad", "50")), first);
    // Zero elapsed still introduces a unique committed command without
    // changing the tick. The verifier counts receipts, not only events.
    ok(advance(&prefix, "journal-prefix-02", "0"));
    ok(advance(&rival, "journal-prefix-02", "0"));
    fork(&prefix, &final_path);
    ok(advance(&final_path, "journal-prefix-03", "50"));
    let exact = "journal-prefix-01 50\njournal-prefix-02 0\njournal-prefix-03 50\n";
    fs::write(&journal, exact).unwrap();
    let files = [&initial, &prefix, &rival, &final_path];
    let before = files.map(|path| fs::read(path).unwrap());
    let verify = |older: &Path, consumed: &str| {
        run(&[
            word("verify-journal-prefix"),
            initial.as_os_str(),
            journal.as_os_str(),
            older.as_os_str(),
            final_path.as_os_str(),
            word(consumed),
        ])
    };
    assert!(denied(verify(&prefix, "1")).contains("consumed interval count does not match"));
    assert!(denied(verify(&prefix, "0")).contains("consumed interval count must be an integer"));
    let value = ok(verify(&prefix, "2"));
    assert!(value.starts_with(
        r#"{"verified":true,"prefix_intervals":2,"prefix_tick":1,"remaining_intervals":1,"state":"#
    ));
    assert!(
        denied(verify(&rival, "2"))
            .contains("prefix: journal does not reproduce the ordered published receipts")
    );
    assert!(denied(verify(&final_path, "2")).contains("nonempty proper journal prefix"));
    fs::write(&journal, exact.replace("03 50", "03 49")).unwrap();
    assert!(
        denied(verify(&prefix, "2")).contains(
            "full publication: journal does not reproduce the ordered published receipts"
        )
    );
    fs::write(&journal, exact).unwrap();
    assert_eq!(ok(verify(&prefix, "2")), value);
    assert_eq!(files.map(|path| fs::read(path).unwrap()), before);
    assert_eq!(fs::read_to_string(&journal).unwrap(), exact);
}

#[test]
fn journal_resume_returns_only_verified_suffix_including_stationary_receipt() {
    let temp = Scratch::new();
    let initial = temp.0.join("initial");
    let older = temp.0.join("older");
    let current = temp.0.join("current");
    let journal = temp.0.join("expected.workload");
    init(&initial, "add 0 3\ndraw 1 101\n");
    fork(&initial, &older);
    ok(advance(&older, "resume-journal-01", "75"));
    fork(&older, &current);
    let next = ok(advance(&current, "resume-journal-02", "25"));
    let stationary = ok(advance(&current, "resume-journal-03", "0"));
    let expected = "resume-journal-01 75\nresume-journal-02 25\nresume-journal-03 0\n";
    fs::write(&journal, expected).unwrap();
    let inputs = [&initial, &older, &current, &journal];
    let saved = inputs.map(|path| fs::read(path).unwrap());
    let resume = || {
        run(&[
            word("resume-journal-prefix"),
            initial.as_os_str(),
            journal.as_os_str(),
            older.as_os_str(),
            current.as_os_str(),
            word("1"),
        ])
    };
    let result = ok(resume());
    let suffix = |s: &str| {
        s.strip_prefix(r#"{"outcome":"applied","result":"#)
            .unwrap()
            .strip_suffix("}\n")
            .unwrap()
            .to_owned()
    };
    assert!(result.contains(r#""prefix_intervals":1,"prefix_tick":1,"remaining_intervals":2"#));
    assert!(result.ends_with(&(format!(
        r#","read_only":true,"results":[{{"key":"resume-journal-02","result":{}}},{{"key":"resume-journal-03","result":{}}}]}}"#,
        suffix(&next), suffix(&stationary)
    ) + "\n")));
    assert!(!result.contains("resume-journal-01"));
    assert_eq!(ok(resume()), result);
    fs::write(&journal, expected.replace("03 0", "03 50")).unwrap();
    assert!(denied(resume()).contains("full publication:"));
    fs::write(&journal, expected).unwrap();
    assert_eq!(inputs.map(|path| fs::read(path).unwrap()), saved);
}

#[test]
fn verified_wakeup_equivalence_requires_both_exact_journals_and_the_same_frontier() {
    let t = Scratch::new();
    let origin = t.0.join("origin.bin");
    init(&origin, "add 0 2\ndraw 1 97\nmul 0 3\nset 3 -8\n");
    let left = t.0.join("left.bin");
    let right = t.0.join("right.bin");
    let shifted = t.0.join("shifted.bin");
    let l = t.0.join("left.work");
    let r = t.0.join("right.work");
    let s = t.0.join("shifted.work");
    fs::write(&l, b"wake-left-case-0001 125\nwake-left-case-0002 75\n").unwrap();
    let right_bytes =
        b"wake-right-case-0001 50\nwake-right-case-0002 50\nwake-right-case-0003 50\nwake-right-case-0004 50\n";
    fs::write(&r, right_bytes).unwrap();
    fs::write(
        &s,
        b"wake-shifted-case-0001 125\nwake-shifted-case-0002 76\n",
    )
    .unwrap();
    for (checkpoint, journal) in [(&left, &l), (&right, &r), (&shifted, &s)] {
        fork(&origin, checkpoint);
        ok(batch(checkpoint, journal));
    }
    let inputs = [&origin, &left, &right, &shifted, &l, &r, &s];
    let snapshots = inputs.map(|p| fs::read(p).unwrap());
    assert_ne!(snapshots[1], snapshots[2]);
    let compare = |journal: &Path, checkpoint: &Path| {
        run(&[
            word("verify-wakeup-equivalence"),
            origin.as_os_str(),
            l.as_os_str(),
            left.as_os_str(),
            journal.as_os_str(),
            checkpoint.as_os_str(),
        ])
    };
    let verdict = ok(compare(&r, &right));
    assert!(
        verdict.contains(r#""left_intervals":2,"right_intervals":4,"elapsed_ms":200,"tick":4"#)
    );
    assert!(
        verdict.contains(r#""equivalent_execution_state":true,"same_receipts_required":false"#)
    );
    assert!(denied(compare(&s, &shifted)).contains("duration or execution state"));
    assert!(denied(compare(&l, &right)).contains("cover every published receipt"));
    assert!(denied(compare(&s, &left)).contains("ordered published receipts"));
    for (path, expected) in inputs.into_iter().zip(snapshots) {
        assert_eq!(fs::read(path).unwrap(), expected);
    }
}

#[test]
fn journal_resume_proves_origin_and_full_cursor_even_with_stationary_receipts() {
    let tmp = Scratch::new();
    let origin = tmp.0.join("origin.bin");
    let full = tmp.0.join("complete.bin");
    let altered = tmp.0.join("other-origin.bin");
    let journal = tmp.0.join("journal");
    init(&origin, "add 0 2\n");
    init(&altered, "add 0 3\n");
    fork(&origin, &full);
    let inputs: String = (0..32)
        .map(|i| format!("edge-receipt-{i:04} 0\n"))
        .collect();
    fs::write(&journal, &inputs).unwrap();
    ok(batch(&full, &journal));
    let before = [&origin, &full, &altered, &journal].map(|p| fs::read(p).unwrap());
    let read = |prefix: &Path, cursor: &str| {
        run(&[
            word("resume-journal-prefix"),
            origin.as_os_str(),
            journal.as_os_str(),
            prefix.as_os_str(),
            full.as_os_str(),
            word(cursor),
        ])
    };
    let from_start = ok(read(&origin, "0"));
    assert!(
        from_start.contains(r#""prefix_intervals":0,"prefix_tick":0,"remaining_intervals":32"#)
    );
    let positions: Vec<_> = (0..32)
        .map(|i| {
            from_start
                .find(&format!(r#""key":"edge-receipt-{i:04}""#))
                .unwrap()
        })
        .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    let settled = ok(read(&full, "32"));
    assert!(settled.contains(r#""prefix_intervals":32,"prefix_tick":0,"remaining_intervals":0"#));
    assert!(settled.contains(r#""read_only":true,"results":[]"#));
    assert!(denied(read(&altered, "0")).contains("prefix: journal does not reproduce"));
    assert!(denied(read(&origin, "32")).contains("count does not match"));
    assert!(denied(read(&full, "33")).contains("supported journal boundary"));
    for (p, bytes) in [&origin, &full, &altered, &journal].into_iter().zip(before) {
        assert_eq!(fs::read(p).unwrap(), bytes);
    }
}
