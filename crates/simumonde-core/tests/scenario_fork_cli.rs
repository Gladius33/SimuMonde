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
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        for _ in 0..64 {
            let suffix = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simumonde-scenario-fork-{}-{time}-{suffix}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => panic!("create fork scratch: {e}"),
            }
        }
        panic!("no available fork scratch");
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn invoke(args: &[&OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-scenario"))
        .args(args)
        .output()
        .unwrap()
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
fn denied(result: Output) {
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
}
fn init(checkpoint: &Path) {
    let instructions = checkpoint.with_extension("plan");
    fs::write(&instructions, "add 0 2\ndraw 1 97\nmul 0 3\nset 3 -8\n").unwrap();
    ok(invoke(&[
        word("init"),
        checkpoint.as_os_str(),
        word("50"),
        word("1"),
        instructions.as_os_str(),
    ]));
}
fn fork(from: &Path, to: &Path) -> Output {
    invoke(&[word("fork"), from.as_os_str(), to.as_os_str()])
}
fn advance(checkpoint: &Path, key: &str, time: &str) -> Output {
    invoke(&[
        word("advance"),
        checkpoint.as_os_str(),
        word(key),
        word(time),
    ])
}
fn observe(checkpoint: &Path, operation: &str) -> String {
    ok(invoke(&[word(operation), checkpoint.as_os_str()]))
}

#[test]
fn fork_copies_exact_published_bytes_then_branches_independently() {
    let temp = Scratch::new();
    let source = temp.0.join("source.bin");
    let branch = temp.0.join("branch.bin");
    init(&source);
    let initial = temp.0.join("fork-initial.bin");
    assert_eq!(ok(fork(&source, &initial)), observe(&source, "status"));
    assert_eq!(fs::read(&initial).unwrap(), fs::read(&source).unwrap());

    ok(advance(&source, "fork-history-first", "125"));
    ok(advance(&source, "fork-history-second", "75"));
    ok(advance(&source, "fork-history-zero", "0"));
    let saved = fs::read(&source).unwrap();
    let initial_status = observe(&source, "status");
    let trace = observe(&source, "trace");
    assert_eq!(ok(fork(&source, &branch)), initial_status);
    assert_eq!(fs::read(&branch).unwrap(), saved);
    assert_eq!(fs::read(&source).unwrap(), saved);
    assert_eq!(observe(&branch, "trace"), trace);
    assert!(ok(advance(&branch, "fork-history-first", "125")).contains(r#""outcome":"replayed""#));
    assert_eq!(fs::read(&branch).unwrap(), saved);

    let response = ok(advance(&branch, "fork-future-shared", "50"));
    assert!(response.contains(r#""outcome":"applied""#));
    assert_eq!(fs::read(&source).unwrap(), saved);
    let branched = fs::read(&branch).unwrap();
    assert_ne!(branched, saved);
    assert!(ok(advance(&source, "fork-future-shared", "150")).contains(r#""outcome":"applied""#));
    assert_eq!(fs::read(&branch).unwrap(), branched);
    assert_ne!(observe(&source, "status"), observe(&branch, "status"));
    assert_ne!(observe(&source, "trace"), observe(&branch, "trace"));
    assert!(ok(advance(&branch, "fork-future-shared", "50")).contains(r#""outcome":"replayed""#));
    denied(advance(&branch, "fork-future-shared", "150"));
    assert_eq!(fs::read(&branch).unwrap(), branched);
}

fn tamper(source: &Path, target: &Path, alter: impl FnOnce(&mut CommandCheckpoint)) {
    let mut saved = command_checkpoint::load(source).unwrap();
    alter(&mut saved);
    command_checkpoint::save(target, &saved.state, &saved.receipts).unwrap();
}

#[test]
fn refuses_non_scenario_receipts_inconsistent_history_and_aliases_without_publication() {
    let temp = Scratch::new();
    let source = temp.0.join("source.bin");
    let into = temp.0.join("candidate.bin");
    init(&source);
    ok(advance(&source, "fork-source-first", "125"));
    ok(advance(&source, "fork-source-second", "75"));
    let original = fs::read(&source).unwrap();

    denied(fork(&source, &source));
    let hard_alias = temp.0.join("hard-alias.bin");
    fs::hard_link(&source, &hard_alias).unwrap();
    denied(fork(&source, &hard_alias));
    let occupied = temp.0.join("unrelated-existing.bin");
    fs::write(&occupied, b"preserve me").unwrap();
    denied(fork(&source, &occupied));
    assert_eq!(fs::read(&occupied).unwrap(), b"preserve me");
    #[cfg(unix)]
    {
        let linked = temp.0.join("linked.bin");
        std::os::unix::fs::symlink(&source, &linked).unwrap();
        denied(fork(&linked, &into));
        denied(fork(&source, &linked));
        assert!(fs::symlink_metadata(linked).unwrap().is_symlink());
    }
    denied(fork(&source, &temp.0.join(".simumonde-stage-reserved")));
    assert!(!into.exists());
    assert_eq!(fs::read(&source).unwrap(), original);

    let bad = temp.0.join("candidate-source.bin");
    let mut corrupted = original.clone();
    *corrupted.last_mut().unwrap() ^= 1;
    fs::write(&bad, &corrupted).unwrap();
    denied(fork(&bad, &into));
    assert!(!into.exists());
    assert_eq!(fs::read(&bad).unwrap(), corrupted);

    for kind in [
        "foreign",
        "bad-json",
        "inconsistent",
        "missing",
        "clock-counter",
    ] {
        tamper(&source, &bad, |checkpoint| {
            let mut rows = checkpoint.receipts.snapshot();
            match kind {
                "foreign" => rows[0].digest[10] ^= 1,
                "bad-json" => rows[0].response = b"{\"status\":\"not a receipt\"}".to_vec(),
                "inconsistent" => {
                    let text = std::str::from_utf8(&rows[1].response).unwrap();
                    let changed = text.replacen(r#""value":"6""#, r#""value":"7""#, 1);
                    assert_ne!(changed, text);
                    rows[1].response = changed.into_bytes();
                }
                "missing" => rows.clear(),
                // A CRC-valid slider in the owned clock diagnostic counters.
                "clock-counter" => checkpoint.state[48] ^= 0x01,
                _ => unreachable!(),
            }
            checkpoint.receipts.restore(rows).unwrap();
        });
        let saved = fs::read(&bad).unwrap();
        denied(fork(&bad, &into));
        assert!(!into.exists());
        assert_eq!(fs::read(&bad).unwrap(), saved);
    }
    assert_eq!(fs::read(&source).unwrap(), original);
}

#[test]
fn fork_respects_the_bounded_window_after_original_receipt_eviction() {
    use simumonde_core::command_receipts::RECEIPT_LIMIT;
    let temp = Scratch::new();
    let source = temp.0.join("long-source.bin");
    let branch = temp.0.join("long-fork.bin");
    let work = temp.0.join("long-workload.txt");
    init(&source);
    ok(advance(&source, "oldest-fork-receipt", "125"));
    for batch in 0..(RECEIPT_LIMIT / 32) {
        let rows: String = (0..32)
            .map(|index| format!("fork-retention-{batch:04}-{index:02} 0\n"))
            .collect();
        fs::write(&work, rows).unwrap();
        ok(invoke(&[
            word("advance-workload"),
            source.as_os_str(),
            work.as_os_str(),
        ]));
    }
    let trace = command_checkpoint::load(&source)
        .unwrap()
        .receipts
        .snapshot();
    assert_eq!(trace.len(), RECEIPT_LIMIT);
    assert!(
        !trace
            .iter()
            .any(|receipt| receipt.key == "oldest-fork-receipt")
    );
    let saved = fs::read(&source).unwrap();
    assert_eq!(ok(fork(&source, &branch)), observe(&source, "status"));
    assert_eq!(fs::read(&branch).unwrap(), saved);
    assert_eq!(fs::read(&source).unwrap(), saved);
    assert!(
        ok(advance(&branch, "fork-retention-0000-00", "0")).contains(r#""outcome":"replayed""#)
    );
    assert_eq!(fs::read(&branch).unwrap(), saved);
}

fn reviewed(
    op: &str,
    source: &Path,
    reference: &Path,
    work: &Path,
    extra: Option<&Path>,
) -> Output {
    let mut args = vec![
        word(op),
        source.as_os_str(),
        reference.as_os_str(),
        work.as_os_str(),
    ];
    args.extend(extra.map(Path::as_os_str));
    invoke(&args)
}

#[test]
fn reviewed_preview_rejects_receipt_drift_even_at_the_same_tick() {
    let temp = Scratch::new();
    let source = temp.0.join("authority.bin");
    let reference = temp.0.join("reviewed.bin");
    let work = temp.0.join("work.txt");
    init(&source);
    ok(fork(&source, &reference));
    let before = fs::read(&reference).unwrap();
    fs::write(&work, "reviewed-fresh-interval 100\n").unwrap();
    let preview = ok(reviewed(
        "preview-reviewed-fork",
        &source,
        &reference,
        &work,
        None,
    ));
    assert!(preview.contains(r#""exact_source_match":true"#));
    assert!(preview.contains(r#""predicted_state":{"tick_ms":50,"tick":2"#));
    assert_eq!(fs::read(&source).unwrap(), before);
    ok(advance(&source, "a-new-zero-receipt", "0"));
    denied(reviewed(
        "preview-reviewed-fork",
        &source,
        &reference,
        &work,
        None,
    ));
    assert_eq!(fs::read(&reference).unwrap(), before);
}

#[test]
fn reviewed_fork_publishes_only_a_complete_fresh_branch_without_clobber() {
    let temp = Scratch::new();
    let source = temp.0.join("authority.bin");
    let reference = temp.0.join("reviewed.bin");
    let work = temp.0.join("work.txt");
    let branch = temp.0.join("branch.bin");
    init(&source);
    ok(advance(&source, "already-retained", "50"));
    ok(fork(&source, &reference));
    let before = fs::read(&source).unwrap();
    let publish = |target| {
        reviewed(
            "fork-reviewed-workload",
            &source,
            &reference,
            &work,
            Some(target),
        )
    };
    fs::write(&work, "reviewed-new-first 50\nalready-retained 50\n").unwrap();
    denied(publish(&branch));
    assert!(!branch.exists());
    fs::write(&work, "reviewed-new-first 50\nreviewed-new-second 50\n").unwrap();
    denied(publish(&source));
    denied(publish(&reference));
    assert!(ok(publish(&branch)).contains(r#""published":true"#));
    let committed = fs::read(&branch).unwrap();
    denied(publish(&branch));
    assert_eq!(fs::read(&branch).unwrap(), committed);
    assert_eq!(fs::read(&source).unwrap(), before);
    assert_eq!(fs::read(&reference).unwrap(), before);
    assert!(ok(advance(&branch, "reviewed-new-second", "50")).contains(r#""outcome":"replayed""#));
    assert_eq!(fs::read(&branch).unwrap(), committed);
}

#[test]
fn reviewed_fork_recovery_reconstructs_exactly_and_refuses_same_tick_drift() {
    let temp = Scratch::new();
    let source = temp.0.join("authority.bin");
    let reference = temp.0.join("reviewed.bin");
    let work = temp.0.join("work.txt");
    let branch = temp.0.join("branch.bin");
    init(&source);
    ok(fork(&source, &reference));
    fs::write(&work, "reviewed-alternative 50\n").unwrap();
    ok(reviewed(
        "fork-reviewed-workload",
        &source,
        &reference,
        &work,
        Some(&branch),
    ));
    let verify = || {
        invoke(&[
            word("verify-reviewed-fork"),
            reference.as_os_str(),
            work.as_os_str(),
            branch.as_os_str(),
        ])
    };
    let saved = fs::read(&branch).unwrap();
    ok(advance(&source, "unrelated-progress", "100"));
    assert!(ok(verify()).contains(r#""exact_branch_match":true"#));
    fs::write(&work, "reviewed-different-command 50\n").unwrap();
    denied(verify());
    assert_eq!(fs::read(&branch).unwrap(), saved);
    fs::write(&work, "reviewed-alternative 50\n").unwrap();
    ok(advance(&branch, "extra-branch-receipt", "0"));
    let changed = fs::read(&branch).unwrap();
    denied(verify());
    assert_eq!(fs::read(&branch).unwrap(), changed);
}

fn planned(op: &str, paths: &[&Path]) -> Output {
    let mut args = vec![word(op)];
    args.extend(paths.iter().map(|p| p.as_os_str()));
    invoke(&args)
}

#[test]
fn reviewed_fork_plan_detects_replaced_workload_and_noncanonical_receipts() {
    let d = Scratch::new();
    let source = d.0.join("authority.bin");
    let reference = d.0.join("reviewed.bin");
    let work = d.0.join("work.txt");
    let plan = d.0.join("preview.json");
    init(&source);
    ok(fork(&source, &reference));
    let before = fs::read(&source).unwrap();
    fs::write(&work, "reviewed-original-job 50\n").unwrap();
    let preview = ok(reviewed(
        "preview-reviewed-fork",
        &source,
        &reference,
        &work,
        None,
    ));
    fs::write(&plan, &preview).unwrap();
    let check = || {
        planned(
            "check-reviewed-fork-plan",
            &[&source, &reference, &work, &plan],
        )
    };
    assert!(ok(check()).contains(r#""exact_plan_match":true"#));
    fs::write(&work, "reviewed-replaced-job 50\n").unwrap();
    denied(check()); // The final state is identical, the selected receipt is not.
    fs::write(&work, "reviewed-original-job 50\n").unwrap();
    fs::write(&plan, format!("{preview}\n")).unwrap();
    denied(check());
    assert_eq!(fs::read(&source).unwrap(), before);
}

#[test]
fn reviewed_plan_binding_precedes_any_branch_publication() {
    let d = Scratch::new();
    let source = d.0.join("source");
    let reference = d.0.join("reference");
    let work = d.0.join("work");
    let plan = d.0.join("preview");
    let branch = d.0.join("branch");
    init(&source);
    ok(fork(&source, &reference));
    let before = fs::read(&source).unwrap();
    fs::write(&work, "reviewed-original-job 50\n").unwrap();
    let preview = ok(reviewed(
        "preview-reviewed-fork",
        &source,
        &reference,
        &work,
        None,
    ));
    fs::write(&plan, &preview).unwrap();
    let publish = || {
        planned(
            "fork-reviewed-plan",
            &[&source, &reference, &work, &plan, &branch],
        )
    };
    fs::write(&work, "reviewed-replaced-job 50\n").unwrap();
    denied(publish());
    assert!(!branch.exists());
    fs::write(&work, "reviewed-original-job 50\n").unwrap();
    assert!(ok(publish()).contains(r#""published":true"#));
    let saved = fs::read(&branch).unwrap();
    denied(publish());
    assert_eq!(fs::read(&branch).unwrap(), saved);
    assert_eq!(fs::read(&source).unwrap(), before);
    assert_eq!(fs::read(&plan).unwrap(), preview.as_bytes());
}

#[test]
fn reviewed_plan_recovery_needs_both_original_preview_and_exact_branch() {
    let d = Scratch::new();
    let source = d.0.join("source");
    let reference = d.0.join("reference");
    let work = d.0.join("work");
    let plan = d.0.join("preview");
    let branch = d.0.join("branch");
    init(&source);
    ok(fork(&source, &reference));
    fs::write(&work, "reviewed-original-job 50\n").unwrap();
    let preview = ok(reviewed(
        "preview-reviewed-fork",
        &source,
        &reference,
        &work,
        None,
    ));
    fs::write(&plan, &preview).unwrap();
    ok(planned(
        "fork-reviewed-plan",
        &[&source, &reference, &work, &plan, &branch],
    ));
    let saved = fs::read(&branch).unwrap();
    let verify = || planned("verify-reviewed-plan", &[&reference, &work, &plan, &branch]);
    ok(advance(&source, "a-separate-direction", "100"));
    assert!(ok(verify()).contains(r#""exact_branch_match":true"#));
    fs::write(&plan, "{}\n").unwrap();
    denied(verify());
    assert_eq!(fs::read(&branch).unwrap(), saved);
    fs::write(&plan, &preview).unwrap();
    ok(advance(&branch, "a-branch-new-receipt", "0"));
    denied(verify());
}
