use simumonde_core::command_checkpoint::{self, CommandCheckpoint};
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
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
                "simumonde-scenario-preview-{}-{salt}-{suffix}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => panic!("create preview scratch: {e}"),
            }
        }
        panic!("no available preview scratch");
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn word(s: &str) -> &OsStr {
    OsStr::new(s)
}
fn run(arguments: &[&OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-scenario"))
        .args(arguments)
        .output()
        .unwrap()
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
    let path = checkpoint.with_extension("plan");
    fs::write(&path, instructions).unwrap();
    ok(run(&[
        word("init"),
        checkpoint.as_os_str(),
        word("50"),
        word("1"),
        path.as_os_str(),
    ]));
}
fn status(checkpoint: &Path) -> String {
    ok(run(&[word("status"), checkpoint.as_os_str()]))
}
fn workload(op: &str, checkpoint: &Path, input: &Path) -> Output {
    run(&[word(op), checkpoint.as_os_str(), input.as_os_str()])
}
fn assignment(preview: &str) -> &str {
    preview
        .rsplit_once(r#","workload":"#)
        .unwrap()
        .1
        .strip_suffix("}\n")
        .unwrap()
}
fn predicted_state(preview: &str) -> &str {
    preview
        .split_once(r#","predicted_state":"#)
        .unwrap()
        .1
        .split_once(r#","workload":"#)
        .unwrap()
        .0
}

#[test]
fn preview_predicts_exact_real_durable_response_and_replays_without_writes() {
    let temp = Scratch::new();
    let active = temp.0.join("scenario.bin");
    let input = temp.0.join("prospective.plan");
    init(&active, "set 0 2\ndraw 1 257\nadd 0 3\nmul 0 4\n");
    let workload_text =
        "preview-operation-01 125\npreview-operation-02 75\npreview-operation-03 0\n";
    fs::write(&input, workload_text).unwrap();
    let source_state = status(&active);
    let initial = fs::read(&active).unwrap();

    let preview = ok(workload("preview-workload", &active, &input));
    assert!(preview.starts_with(
        r#"{"preview":true,"would_publish":true,"retained_receipts_before":0,"retained_receipts_after":3"#
    ));
    assert!(preview.contains(&format!(r#""source_state":{},"#, source_state.trim_end())));
    assert_eq!(assignment(&preview).matches(r#""elapsed_ms":"#).count(), 3);
    assert_eq!(status(&active), source_state);
    assert_eq!(fs::read(&active).unwrap(), initial);
    assert_eq!(fs::read_to_string(&input).unwrap(), workload_text);

    let actual = ok(workload("advance-workload", &active, &input));
    assert_eq!(assignment(&preview), actual.trim_end());
    assert_eq!(predicted_state(&preview), status(&active).trim_end());
    let committed = fs::read(&active).unwrap();
    assert_ne!(committed, initial);

    let replay_preview = ok(workload("preview-workload", &active, &input));
    assert!(replay_preview.starts_with(
        r#"{"preview":true,"would_publish":false,"retained_receipts_before":3,"retained_receipts_after":3"#
    ));
    let replay = ok(workload("advance-workload", &active, &input));
    assert_eq!(assignment(&replay_preview), replay.trim_end());
    assert_eq!(fs::read(&active).unwrap(), committed);
}

#[test]
fn preview_neither_reserves_fresh_keys_nor_partially_stages_failed_requests() {
    let temp = Scratch::new();
    let active = temp.0.join("scenario.bin");
    let input = temp.0.join("prospective.plan");
    init(&active, "add 0 1\nadd 0 1\nrequire 0 999\n");
    let original = fs::read(&active).unwrap();
    fs::write(
        &input,
        "preview-operation-01 100\npreview-operation-02 50\n",
    )
    .unwrap();
    for op in ["preview-workload", "advance-workload"] {
        assert!(denied(workload(op, &active, &input)).contains("require failed at tick 3"));
        assert_eq!(fs::read(&active).unwrap(), original);
    }

    fs::write(&input, "preview-only-key-01 100\n").unwrap();
    assert!(ok(workload("preview-workload", &active, &input)).contains(r#""would_publish":true"#));
    assert_eq!(fs::read(&active).unwrap(), original);
    // A changed use of the same key is fresh because preview did not reserve it.
    fs::write(&input, "preview-only-key-01 50\n").unwrap();
    assert!(ok(workload("advance-workload", &active, &input)).contains(r#""applied":1"#));
    let committed = fs::read(&active).unwrap();
    for (script, reason) in [
        (
            "preview-only-key-01 50\npreview-fresh-key-1 0\n",
            "mixes fresh and retained",
        ),
        ("preview-only-key-01 100\n", "ConflictingPayload"),
        (
            "preview-fresh-key-1 0\npreview-fresh-key-1 1\n",
            "duplicate",
        ),
    ] {
        fs::write(&input, script).unwrap();
        for op in ["preview-workload", "advance-workload"] {
            assert!(denied(workload(op, &active, &input)).contains(reason));
            assert_eq!(fs::read(&active).unwrap(), committed);
        }
    }
}

#[test]
fn preview_rejects_an_unpublished_path_and_invalid_typed_receipt_history() {
    let temp = Scratch::new();
    let active = temp.0.join("scenario.bin");
    let bad = temp.0.join("suspect.bin");
    let input = temp.0.join("prospective.plan");
    init(&active, "add 0 1\n");
    fs::write(&input, "preview-existing-01 50\n").unwrap();
    ok(workload("advance-workload", &active, &input));
    let committed = fs::read(&active).unwrap();
    let CommandCheckpoint {
        state,
        mut receipts,
    } = command_checkpoint::load(&active).unwrap();
    let mut rows = receipts.snapshot();
    rows[0].digest[10] ^= 0x80;
    receipts.restore(rows).unwrap();
    command_checkpoint::save(&bad, &state, &receipts).unwrap();
    let suspect = fs::read(&bad).unwrap();

    fs::write(&input, "preview-fresh-key-1 0\n").unwrap();
    let stage = temp.0.join(".simumonde-stage-17-1");
    fs::write(&stage, &committed).unwrap();
    denied(workload("preview-workload", &stage, &input));
    assert!(
        denied(workload("preview-workload", &bad, &input))
            .contains("invalid retained scenario receipt digest")
    );
    assert_eq!(fs::read(&active).unwrap(), committed);
    assert_eq!(fs::read(&stage).unwrap(), committed);
    assert_eq!(fs::read(&bad).unwrap(), suspect);
}

#[test]
fn preview_exposes_a_future_eviction_without_evicting_any_actual_receipt() {
    use simumonde_core::command_receipts::RECEIPT_LIMIT;
    let temp = Scratch::new();
    let active = temp.0.join("scenario.bin");
    let input = temp.0.join("prospective.plan");
    init(&active, "add 0 1\n");
    for group in 0..(RECEIPT_LIMIT / 32) {
        let script: String = (0..32)
            .map(|column| format!("preview-window-{group:04}-{column:02} 0\n"))
            .collect();
        fs::write(&input, script).unwrap();
        ok(workload("advance-workload", &active, &input));
    }
    let full = fs::read(&active).unwrap();
    fs::write(&input, "preview-future-key-1 0\n").unwrap();
    let result = ok(workload("preview-workload", &active, &input));
    assert!(result.contains(r#""retained_receipts_evicted":1"#));
    assert_eq!(fs::read(&active).unwrap(), full);
    let read = command_checkpoint::load(&active).unwrap();
    assert_eq!(
        read.receipts.snapshot().first().unwrap().key,
        "preview-window-0000-00"
    );
    assert_eq!(read.receipts.len(), RECEIPT_LIMIT);

    let applied = ok(workload("advance-workload", &active, &input));
    assert_eq!(assignment(&result), applied.trim_end());
    let committed = command_checkpoint::load(&active).unwrap();
    assert_eq!(
        committed.receipts.snapshot().first().unwrap().key,
        "preview-window-0000-01"
    );
    assert_eq!(committed.receipts.len(), RECEIPT_LIMIT);
}

fn alternatives(checkpoint: &Path, left: &Path, right: &Path) -> Output {
    run(&[
        word("preview-alternatives"),
        checkpoint.as_os_str(),
        left.as_os_str(),
        right.as_os_str(),
    ])
}

#[test]
fn paired_preview_matches_two_independent_publications_without_writing_the_source() {
    let temp = Scratch::new();
    let active = temp.0.join("scenario.bin");
    let left = temp.0.join("left.plan");
    let right = temp.0.join("right.plan");
    init(&active, "set 0 2\ndraw 1 257\nadd 0 3\nmul 0 4\n");
    fs::write(&left, "left-alternative-01 125\nleft-alternative-02 75\n").unwrap();
    fs::write(
        &right,
        "right-alternative-01 50\nright-alternative-02 150\n",
    )
    .unwrap();
    let original = fs::read(&active).unwrap();

    let preview = ok(alternatives(&active, &left, &right));
    assert!(preview.contains(r#""published":false,"same_final_execution_frontier":true"#));
    for (name, script) in [("left", &left), ("right", &right)] {
        let fork = temp.0.join(format!("{name}.bin"));
        ok(run(&[word("fork"), active.as_os_str(), fork.as_os_str()]));
        let output = ok(workload("advance-workload", &fork, script));
        assert!(preview.contains(&format!(
            r#""{name}":{{"predicted_state":{},"workload":{}}}"#,
            status(&fork).trim(),
            output.trim(),
        )));
        assert_ne!(fs::read(&fork).unwrap(), original);
    }
    assert_eq!(fs::read(&active).unwrap(), original);
}

#[test]
fn paired_preview_refuses_right_failure_and_does_not_reserve_left_keys() {
    let temp = Scratch::new();
    let active = temp.0.join("scenario.bin");
    let left = temp.0.join("left.plan");
    let right = temp.0.join("right.plan");
    init(&active, "add 0 1\nrequire 0 2\n");
    fs::write(&left, "left-alternative-01 50\n").unwrap();
    fs::write(&right, "right-alternative-01 100\n").unwrap();
    let original = fs::read(&active).unwrap();

    let message = denied(alternatives(&active, &left, &right));
    assert!(message.contains("right alternative:"));
    assert!(message.contains("require failed at tick 2"));
    assert_eq!(fs::read(&active).unwrap(), original);

    ok(workload("advance-workload", &active, &left));
    let committed = fs::read(&active).unwrap();
    assert!(denied(alternatives(&active, &left, &right)).contains("fresh receipt keys"));
    assert_eq!(fs::read(&active).unwrap(), committed);
}

#[test]
fn paired_preview_exposes_transient_catch_up_debt_despite_equal_final_frontiers() {
    let temp = Scratch::new();
    let active = temp.0.join("scenario.bin");
    let left = temp.0.join("left.plan");
    let right = temp.0.join("right.plan");
    init(&active, "add 0 1\n");
    fs::write(&left, "left-alternative-01 250\nleft-alternative-02 0\n").unwrap();
    fs::write(
        &right,
        "right-alternative-01 125\nright-alternative-02 125\nright-alternative-03 0\n",
    )
    .unwrap();
    let original = fs::read(&active).unwrap();

    let preview = ok(alternatives(&active, &left, &right));
    assert!(preview.contains(r#""same_final_execution_frontier":true"#));
    assert!(preview.contains(concat!(
        r#""aligned_samples":[{"elapsed_ms":250,"occurrence":1,"left_interval":1,"right_interval":2,"same_observed_frontier":false},"#,
        r#"{"elapsed_ms":250,"occurrence":2,"left_interval":2,"right_interval":3,"same_observed_frontier":true}]"#,
    )));
    assert_eq!(fs::read(&active).unwrap(), original);

    fs::write(&right, "right-alternative-01 100\n").unwrap();
    let unmatched = ok(alternatives(&active, &left, &right));
    assert!(unmatched.contains(r#""same_final_execution_frontier":false"#));
    assert!(unmatched.contains(r#""aligned_samples":[]"#));
    assert_eq!(fs::read(&active).unwrap(), original);
}

fn paired_checkpoints(left: &Path, right: &Path, workload: &Path) -> Output {
    run(&[
        word("preview-paired-checkpoints"),
        left.as_os_str(),
        right.as_os_str(),
        workload.as_os_str(),
    ])
}

#[test]
fn paired_checkpoints_distinguish_transient_outputs_from_equal_terminal_observations() {
    let temp = Scratch::new();
    let left = temp.0.join("left.bin");
    let right = temp.0.join("right.bin");
    let input = temp.0.join("paired.plan");
    init(&left, "set 0 2\nset 0 0\n");
    init(&right, "set 0 8\nset 0 0\n");
    fs::write(&input, "paired-proposed-001 50\npaired-proposed-002 50\n").unwrap();
    let left_original = fs::read(&left).unwrap();
    let right_original = fs::read(&right).unwrap();

    let preview = ok(paired_checkpoints(&left, &right, &input));
    assert!(
        preview.contains(concat!(
            r#""published":false,"same_initial_observed_frontier":true,"same_final_observed_frontier":true,"#,
            r#""same_final_execution_frontier":false"#,
        ))
    );
    assert!(preview.contains(concat!(
        r#""aligned_samples":[{"elapsed_ms":50,"occurrence":1,"left_interval":1,"right_interval":1,"same_observed_frontier":false},"#,
        r#"{"elapsed_ms":100,"occurrence":1,"left_interval":2,"right_interval":2,"same_observed_frontier":true}]"#,
    )));
    for (name, checkpoint, original) in [
        ("left", &left, left_original),
        ("right", &right, right_original),
    ] {
        let fork = temp.0.join(format!("{name}-actual.bin"));
        ok(run(&[
            word("fork"),
            checkpoint.as_os_str(),
            fork.as_os_str(),
        ]));
        let result = ok(workload("advance-workload", &fork, &input));
        assert!(preview.contains(&format!(
            r#""{name}":{{"source_state":{},"predicted_state":{},"workload":{}}}"#,
            status(checkpoint).trim(),
            status(&fork).trim(),
            result.trim(),
        )));
        assert_eq!(fs::read(checkpoint).unwrap(), original);
    }
}

#[test]
fn paired_checkpoints_require_the_same_starting_clock_even_when_ticks_match() {
    let temp = Scratch::new();
    let left = temp.0.join("left.bin");
    let right = temp.0.join("right.bin");
    let input = temp.0.join("paired.plan");
    init(&left, "add 0 1\n");
    init(&right, "add 0 1\n");
    fs::write(&input, "paired-previous-001 25\n").unwrap();
    ok(workload("advance-workload", &right, &input));
    let before = [fs::read(&left).unwrap(), fs::read(&right).unwrap()];
    fs::write(&input, "paired-proposed-001 50\n").unwrap();

    let message = denied(paired_checkpoints(&left, &right, &input));
    assert!(message.contains("same initial tick interval, tick and exact debt"));
    assert_eq!(
        [fs::read(&left).unwrap(), fs::read(&right).unwrap()],
        before,
    );
}
