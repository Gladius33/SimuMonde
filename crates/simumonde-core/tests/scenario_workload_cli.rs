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
                "simumonde-scenario-workload-{}-{time}-{suffix}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => panic!("create workload scratch: {e}"),
            }
        }
        panic!("no available workload scratch");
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
fn success(result: Output) -> String {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn init(path: &Path, plan: &Path) {
    success(invoke(&[
        word("init"),
        path.as_os_str(),
        word("50"),
        word("1"),
        plan.as_os_str(),
    ]));
}
fn workload(checkpoint: &Path, file: &Path) -> Output {
    invoke(&[
        word("advance-workload"),
        checkpoint.as_os_str(),
        file.as_os_str(),
    ])
}
fn advance(checkpoint: &Path, key: &str, elapsed: &str) -> Output {
    invoke(&[
        word("advance"),
        checkpoint.as_os_str(),
        word(key),
        word(elapsed),
    ])
}
fn observe(checkpoint: &Path, command: &str) -> String {
    success(invoke(&[word(command), checkpoint.as_os_str()]))
}

#[test]
fn workload_commits_exactly_the_sequential_receipts_and_replays_read_only_after_reopen() {
    let scratch = Scratch::new();
    let work = scratch.0.join("timing.workload");
    let file = scratch.0.join("atomic.bin");
    let direct = scratch.0.join("sequential.bin");
    let plan = scratch.0.join("domain-free.plan");
    fs::write(&plan, "add 0 2\ndraw 1 100\nmul 0 3\n").unwrap();
    let script = "workload-first-01 125\nworkload-second-01 75 # reuse debt\n\nworkload-zero-01 0\nworkload-fourth-01 180\n";
    fs::write(&work, script).unwrap();
    init(&file, &plan);
    init(&direct, &plan);
    let response = success(workload(&file, &work));
    assert!(response.starts_with(r#"{"applied":4,"replayed":0,"results":["#));
    assert_eq!(fs::read_to_string(&work).unwrap(), script);
    for (key, interval) in [
        ("workload-first-01", "125"),
        ("workload-second-01", "75"),
        ("workload-zero-01", "0"),
        ("workload-fourth-01", "180"),
    ] {
        success(advance(&direct, key, interval));
    }
    let saved = fs::read(&file).unwrap();
    assert_eq!(saved, fs::read(&direct).unwrap());
    assert_eq!(observe(&file, "status"), observe(&direct, "status"));
    assert_eq!(observe(&file, "trace"), observe(&direct, "trace"));
    let replayed = success(workload(&file, &work));
    assert_eq!(
        replayed,
        response.replacen(
            r#""applied":4,"replayed":0"#,
            r#""applied":0,"replayed":4"#,
            1
        )
    );
    assert_eq!(fs::read(&file).unwrap(), saved);

    let causes = scratch.0.join("causes.bin");
    success(invoke(&[
        word("export-causal"),
        file.as_os_str(),
        causes.as_os_str(),
        word("873"),
    ]));
    assert!(
        success(invoke(&[
            word("verify-causal"),
            direct.as_os_str(),
            causes.as_os_str()
        ]))
        .contains(r#""verified":true"#)
    );
    assert_eq!(fs::read(&file).unwrap(), saved);
}

#[test]
fn late_plan_failure_or_ambiguous_retry_cannot_publish_prefix_or_receipts() {
    let scratch = Scratch::new();
    let work = scratch.0.join("timing.workload");
    let file = scratch.0.join("atomic.bin");
    let plan = scratch.0.join("late-check.plan");
    fs::write(&plan, "add 0 1\nadd 0 1\nrequire 0 999\n").unwrap();
    init(&file, &plan);
    let original = fs::read(&file).unwrap();
    fs::write(&work, "late-workload-first 100\nlate-workload-second 50\n").unwrap();
    let error = workload(&file, &work);
    assert!(!error.status.success());
    assert!(error.stdout.is_empty());
    assert!(String::from_utf8_lossy(&error.stderr).contains("require failed at tick 3"));
    assert_eq!(fs::read(&file).unwrap(), original);
    assert_eq!(observe(&file, "trace"), "[]\n");

    fs::write(&work, "late-workload-first 100\nlate-workload-second 0\n").unwrap();
    assert!(success(workload(&file, &work)).starts_with(r#"{"applied":2"#));
    let committed = fs::read(&file).unwrap();
    for invalid in [
        "late-workload-first 100\nfresh-workload-third 0\n".to_owned(),
        "late-workload-first 99\nlate-workload-second 0\n".to_owned(),
        "late-workload-first 100\nlate-workload-first 100\n".to_owned(),
        "fresh-workload-third 1001\n".to_owned(),
        "short-key 0\n".to_owned(),
        "# no actual intervals\n".to_owned(),
        (0..33)
            .map(|i| format!("extra-workload-{i:03} 0\n"))
            .collect(),
        "#".repeat(16 * 1024 + 1),
    ] {
        fs::write(&work, &invalid).unwrap();
        let error = workload(&file, &work);
        assert!(
            !error.status.success(),
            "unexpected success for malformed script"
        );
        assert!(error.stdout.is_empty());
        assert_eq!(fs::read(&file).unwrap(), committed);
    }
}

#[test]
fn guarded_advances_match_uncontended_native_results_and_replay_read_only() {
    let scratch = Scratch::new();
    let file = scratch.0.join("guarded.bin");
    let direct = scratch.0.join("baseline.bin");
    let plan = scratch.0.join("domain-free.plan");
    let rows = scratch.0.join("guarded.workload");
    fs::write(&plan, "add 0 2\ndraw 1 100\nmul 0 3\n").unwrap();
    fs::write(&rows, "guarded-first-01 125\nguarded-second-01 75\n").unwrap();
    init(&file, &plan);
    init(&direct, &plan);
    let one = || {
        invoke(&[
            word("advance-guarded"),
            file.as_os_str(),
            word("guarded-prime-01"),
            word("25"),
        ])
    };
    let batch = || {
        invoke(&[
            word("advance-workload-guarded"),
            file.as_os_str(),
            rows.as_os_str(),
        ])
    };
    assert_eq!(
        success(one()),
        success(advance(&direct, "guarded-prime-01", "25"))
    );
    assert_eq!(success(batch()), success(workload(&direct, &rows)));
    let committed = fs::read(&file).unwrap();
    assert_eq!(committed, fs::read(&direct).unwrap());
    assert!(success(one()).contains(r#""outcome":"replayed""#));
    assert!(success(batch()).starts_with(r#"{"applied":0,"replayed":2"#));
    assert_eq!(fs::read(&file).unwrap(), committed);
    fs::write(&rows, "guarded-first-01 125\nguarded-fresh-01 75\n").unwrap();
    let refused = batch();
    assert!(!refused.status.success());
    assert!(refused.stdout.is_empty());
    assert_eq!(fs::read(&file).unwrap(), committed);
}

#[test]
fn guarded_cli_child_refuses_busy_writer_then_reuses_the_unclaimed_key() {
    use simumonde_core::command_checkpoint::CheckpointWriter;
    let scratch = Scratch::new();
    let file = scratch.0.join("guarded.bin");
    let plan = scratch.0.join("domain-free.plan");
    let rows = scratch.0.join("guarded.workload");
    fs::write(&plan, "add 0 2\n").unwrap();
    fs::write(&rows, "guarded-retry-01 50\n").unwrap();
    init(&file, &plan);
    let before = fs::read(&file).unwrap();
    let lock = CheckpointWriter::acquire(&file).unwrap();
    let results = [
        invoke(&[
            word("advance-guarded"),
            file.as_os_str(),
            word("guarded-retry-01"),
            word("50"),
        ]),
        invoke(&[
            word("advance-workload-guarded"),
            file.as_os_str(),
            rows.as_os_str(),
        ]),
    ];
    for result in results {
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8_lossy(&result.stderr).contains("WriterBusy"));
    }
    assert_eq!(fs::read(&file).unwrap(), before);
    assert_eq!(observe(&file, "trace").trim(), "[]");
    drop(lock);
    let after = invoke(&[
        word("advance-workload-guarded"),
        file.as_os_str(),
        rows.as_os_str(),
    ]);
    assert!(success(after).starts_with(r#"{"applied":1,"replayed":0"#));
    assert_eq!(
        observe(&file, "trace").matches("guarded-retry-01").count(),
        1
    );
}

fn prepare(source: &Path, work: &Path, candidate: &Path) -> Output {
    invoke(&[
        word("prepare-workload-candidate"),
        source.as_os_str(),
        work.as_os_str(),
        candidate.as_os_str(),
    ])
}

fn refusal(result: Output, reason: &str) {
    assert!(!result.status.success());
    assert!(result.stdout.is_empty(), "{:?}", result.stdout);
    assert!(
        String::from_utf8_lossy(&result.stderr).contains(reason),
        "{:?}",
        result.stderr
    );
}

#[test]
fn reviewed_candidate_contains_the_exact_typed_workload_but_leaves_the_source_unchanged() {
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let work = dir.0.join("work");
    let source = dir.0.join("source");
    let control = dir.0.join("control");
    let candidate = dir.0.join("candidate");
    fs::write(&plan, "add 0 2\ndraw 1 101\nmul 0 3\n").unwrap();
    fs::write(&work, "reviewed-workload-01 75\nreviewed-workload-02 110\n").unwrap();
    init(&source, &plan);
    success(advance(&source, "reviewed-anchor-01", "25"));
    let original = fs::read(&source).unwrap();
    fs::copy(&source, &control).unwrap();
    let control_response = success(workload(&control, &work));
    let created = success(prepare(&source, &work, &candidate));
    assert!(created.contains(r#""candidate_created":true"#));
    assert!(created.contains(control_response.trim_end()));
    assert_eq!(fs::read(&candidate).unwrap(), fs::read(&control).unwrap());
    assert_eq!(fs::read(&source).unwrap(), original);
    refusal(prepare(&source, &work, &candidate), "");
    assert_eq!(fs::read(&candidate).unwrap(), fs::read(&control).unwrap());

    let rejected = dir.0.join("rejected");
    refusal(
        prepare(&control, &work, &rejected),
        "requires fresh receipt keys",
    );
    assert!(!rejected.exists());
    fs::write(&plan, "add 0 2\nrequire 0 9\n").unwrap();
    let other = dir.0.join("other");
    init(&other, &plan);
    fs::write(&work, "reviewed-workload-03 50\nreviewed-workload-04 50\n").unwrap();
    let before = fs::read(&other).unwrap();
    refusal(prepare(&other, &work, &rejected), "workload interval 2");
    assert!(!rejected.exists());
    assert_eq!(fs::read(&other).unwrap(), before);
}

fn verify_candidate(reference: &Path, work: &Path, candidate: &Path) -> Output {
    invoke(&[
        word("verify-workload-candidate"),
        reference.as_os_str(),
        work.as_os_str(),
        candidate.as_os_str(),
    ])
}

#[test]
fn workload_review_refuses_valid_but_different_receipts_even_when_states_match() {
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let work = dir.0.join("work");
    let alternate = dir.0.join("alternate");
    let reference = dir.0.join("reference");
    let candidate = dir.0.join("candidate");
    let decoy = dir.0.join("decoy");
    fs::write(&plan, "add 0 2\ndraw 1 101\n").unwrap();
    fs::write(&work, "reviewed-workload-05 75\nreviewed-workload-06 110\n").unwrap();
    fs::write(
        &alternate,
        "alternate-workload-05 75\nalternate-workload-06 110\n",
    )
    .unwrap();
    init(&reference, &plan);
    success(prepare(&reference, &work, &candidate));
    success(prepare(&reference, &alternate, &decoy));
    assert_eq!(observe(&candidate, "status"), observe(&decoy, "status"));
    assert_ne!(observe(&candidate, "trace"), observe(&decoy, "trace"));
    let trusted = fs::read(&reference).unwrap();
    let predicted = fs::read(&candidate).unwrap();
    let other = fs::read(&decoy).unwrap();
    let proof = success(verify_candidate(&reference, &work, &candidate));
    assert!(proof.contains(r#""candidate_exact":true"#));
    refusal(
        verify_candidate(&reference, &alternate, &candidate),
        "candidate bytes differ",
    );
    refusal(
        verify_candidate(&reference, &work, &decoy),
        "candidate bytes differ",
    );
    assert_eq!(fs::read(&reference).unwrap(), trusted);
    assert_eq!(fs::read(&candidate).unwrap(), predicted);
    assert_eq!(fs::read(&decoy).unwrap(), other);
}

fn publish(
    source: &Path,
    reference: &Path,
    work: &Path,
    candidate: &Path,
    branch: &Path,
) -> Output {
    invoke(&[
        word("publish-reviewed-workload"),
        source.as_os_str(),
        reference.as_os_str(),
        work.as_os_str(),
        candidate.as_os_str(),
        branch.as_os_str(),
    ])
}

#[test]
fn guarded_reviewed_branch_is_separate_exact_and_refuses_a_stale_receipt_frontier() {
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let work = dir.0.join("work");
    let reference = dir.0.join("reference");
    let source = dir.0.join("source");
    let candidate = dir.0.join("candidate");
    let branch = dir.0.join("branch");
    let stale = dir.0.join("stale");
    fs::write(&plan, "add 0 2\ndraw 1 101\n").unwrap();
    fs::write(&work, "reviewed-workload-07 125\nreviewed-workload-08 75\n").unwrap();
    init(&source, &plan);
    let initial = fs::read(&source).unwrap();
    fs::copy(&source, &reference).unwrap();
    success(prepare(&source, &work, &candidate));
    let expected = fs::read(&candidate).unwrap();
    let confirmed = success(publish(&source, &reference, &work, &candidate, &branch));
    assert!(confirmed.contains(r#""new_branch_published":true"#));
    assert_eq!(fs::read(&branch).unwrap(), expected);
    assert_eq!(fs::read(&source).unwrap(), initial);
    assert_eq!(fs::read(&reference).unwrap(), initial);
    assert_eq!(fs::read(&candidate).unwrap(), expected);
    refusal(publish(&source, &reference, &work, &candidate, &source), "");
    refusal(publish(&source, &reference, &work, &candidate, &branch), "");
    assert_eq!(fs::read(&branch).unwrap(), expected);
    let replayed = success(workload(&branch, &work));
    assert!(replayed.contains(r#""applied":0,"replayed":2"#));
    assert_eq!(fs::read(&branch).unwrap(), expected);

    let original_status = observe(&source, "status");
    success(advance(&source, "reviewed-stale-zero-01", "0"));
    assert_eq!(observe(&source, "status"), original_status);
    let updated = fs::read(&source).unwrap();
    assert_ne!(updated, initial);
    refusal(
        publish(&source, &reference, &work, &candidate, &stale),
        "no longer matches",
    );
    assert!(!stale.exists());
    assert_eq!(fs::read(&source).unwrap(), updated);
    assert_eq!(fs::read(&branch).unwrap(), expected);
}

fn reviewed_in_place(
    op: &str,
    source: &Path,
    reference: &Path,
    work: &Path,
    candidate: &Path,
) -> Output {
    invoke(&[
        word(op),
        source.as_os_str(),
        reference.as_os_str(),
        work.as_os_str(),
        candidate.as_os_str(),
    ])
}

#[test]
fn guarded_reviewed_commit_matches_candidate_and_preserves_a_diverged_source() {
    use simumonde_core::command_checkpoint::CheckpointWriter;
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let work = dir.0.join("work");
    let reference = dir.0.join("reference");
    let source = dir.0.join("source");
    let candidate = dir.0.join("candidate");
    let stale = dir.0.join("stale");
    fs::write(&plan, "add 0 2\ndraw 1 101\n").unwrap();
    fs::write(&work, "reviewed-workload-11 125\nreviewed-workload-12 75\n").unwrap();
    init(&source, &plan);
    let initial = fs::read(&source).unwrap();
    fs::copy(&source, &reference).unwrap();
    fs::copy(&source, &stale).unwrap();
    success(prepare(&source, &work, &candidate));
    let expected = fs::read(&candidate).unwrap();
    let commit = |target| {
        reviewed_in_place(
            "commit-reviewed-workload",
            target,
            &reference,
            &work,
            &candidate,
        )
    };
    let owner = CheckpointWriter::acquire(&source).unwrap();
    refusal(commit(&source), "WriterBusy");
    assert_eq!(fs::read(&source).unwrap(), initial);
    drop(owner);
    success(advance(&stale, "reviewed-stale-zero-02", "0"));
    let divergent = fs::read(&stale).unwrap();
    assert_eq!(observe(&source, "status"), observe(&stale, "status"));
    refusal(commit(&stale), "StalePublication");
    assert_eq!(fs::read(&stale).unwrap(), divergent);
    assert!(success(commit(&source)).contains(r#""committed_in_place":true"#));
    assert_eq!(fs::read(&source).unwrap(), expected);
    assert_eq!(fs::read(&candidate).unwrap(), expected);
    assert_eq!(fs::read(&reference).unwrap(), initial);
    refusal(commit(&source), "StalePublication");
    assert_eq!(fs::read(&source).unwrap(), expected);
    let replayed = success(workload(&source, &work));
    assert!(replayed.contains(r#""applied":0,"replayed":2"#));
    assert_eq!(fs::read(&source).unwrap(), expected);
}

#[test]
fn inspect_reviewed_workload_distinguishes_observed_relations_without_writing() {
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let work = dir.0.join("work");
    let wrong = dir.0.join("wrong-work");
    let reference = dir.0.join("reference");
    let source = dir.0.join("source");
    let candidate = dir.0.join("candidate");
    fs::write(&plan, "add 0 2\ndraw 1 101\n").unwrap();
    fs::write(&work, "reviewed-window-11 125\nreviewed-window-12 75\n").unwrap();
    fs::write(&wrong, "different-review-01 125\nreviewed-window-12 75\n").unwrap();
    init(&source, &plan);
    fs::copy(&source, &reference).unwrap();
    success(prepare(&source, &work, &candidate));
    let original = fs::read(&reference).unwrap();
    let reviewed = fs::read(&candidate).unwrap();
    let check = |relation| {
        let before = fs::read(&source).unwrap();
        let reply = success(reviewed_in_place(
            "inspect-reviewed-workload",
            &source,
            &reference,
            &work,
            &candidate,
        ));
        assert_eq!(
            reply.trim(),
            format!(
                r#"{{"scope":"neutral-reviewed-workload-v1","published_relation":"{relation}","read_only":true}}"#
            )
        );
        assert_eq!(fs::read(&source).unwrap(), before);
    };
    check("exact-reviewed-reference");
    refusal(
        reviewed_in_place(
            "inspect-reviewed-workload",
            &source,
            &reference,
            &wrong,
            &candidate,
        ),
        "candidate bytes differ",
    );
    success(reviewed_in_place(
        "commit-reviewed-workload",
        &source,
        &reference,
        &work,
        &candidate,
    ));
    check("exact-reviewed-candidate");
    success(advance(&source, "reviewed-different-01", "0"));
    check("different-published-checkpoint");
    assert_eq!(fs::read(&reference).unwrap(), original);
    assert_eq!(fs::read(&candidate).unwrap(), reviewed);
}

#[test]
fn reviewed_bundle_is_deterministic_portable_and_semantically_rechecked() {
    use simumonde_core::command_checkpoint::{self, CommandSession};
    use simumonde_core::reviewed_workload_frame::Frame;
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let work = dir.0.join("work");
    let normalized = dir.0.join("normalized");
    let original = dir.0.join("original");
    let bundle = dir.0.join("bundle");
    let alternate = dir.0.join("bundle-2");
    let bad = dir.0.join("bad-bundle");
    fs::write(&plan, "add 0 2\ndraw 1 101\n").unwrap();
    fs::write(
        &work,
        "# local comments are irrelevant\nreviewed-bundle-01 125\nreviewed-bundle-02 75\n",
    )
    .unwrap();
    fs::write(
        &normalized,
        "reviewed-bundle-01\t125\nreviewed-bundle-02\t75\n",
    )
    .unwrap();
    init(&original, &plan);
    let export = |work: &Path, target: &Path| {
        invoke(&[
            word("export-reviewed-workload-bundle"),
            original.as_os_str(),
            work.as_os_str(),
            target.as_os_str(),
        ])
    };
    success(export(&work, &bundle));
    success(export(&normalized, &alternate));
    let bytes = fs::read(&bundle).unwrap();
    assert_eq!(fs::read(&alternate).unwrap(), bytes);
    refusal(export(&work, &bundle), "");
    let (_, outer) = command_checkpoint::read_published_v2(&bundle).unwrap();
    let frame = Frame::decode(&outer.state).unwrap();
    let replacement = Frame {
        candidate: frame.reference,
        ..frame
    }
    .encode()
    .unwrap();
    CommandSession::create_published(&bad, replacement).unwrap();
    fs::remove_file(&original).unwrap();
    fs::remove_file(&work).unwrap();
    let verify = |path: &Path| invoke(&[word("verify-reviewed-workload-bundle"), path.as_os_str()]);
    let good = success(verify(&bundle));
    assert!(good.contains(r#""candidate_exact":true,"intervals":2,"execution_authorized":false"#));
    refusal(verify(&bad), "bundled candidate differs");
    assert_eq!(fs::read(&bundle).unwrap(), bytes);
}

#[test]
fn reviewed_bundle_applies_only_to_the_unmodified_recipient_frontier() {
    use simumonde_core::command_checkpoint::{self, CheckpointWriter};
    use simumonde_core::reviewed_workload_frame::Frame;
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let work = dir.0.join("work");
    let original = dir.0.join("original");
    let still_same = dir.0.join("recipient");
    let stale = dir.0.join("stale");
    let bundle = dir.0.join("bundle");
    fs::write(&plan, "add 0 2\ndraw 1 101\n").unwrap();
    fs::write(&work, "reviewed-portable-01 125\nreviewed-portable-02 75\n").unwrap();
    init(&original, &plan);
    let initial = fs::read(&original).unwrap();
    fs::copy(&original, &still_same).unwrap();
    fs::copy(&original, &stale).unwrap();
    success(invoke(&[
        word("export-reviewed-workload-bundle"),
        original.as_os_str(),
        work.as_os_str(),
        bundle.as_os_str(),
    ]));
    fs::remove_file(original).unwrap();
    fs::remove_file(work).unwrap();
    let exact_bundle = fs::read(&bundle).unwrap();
    let (_, outer) = command_checkpoint::read_published_v2(&bundle).unwrap();
    let expected = Frame::decode(&outer.state).unwrap().candidate;
    let command =
        |mode: &str, path: &Path| invoke(&[word(mode), path.as_os_str(), bundle.as_os_str()]);
    let apply = |path: &Path| command("commit-reviewed-workload-bundle", path);
    let inspect = |path: &Path| command("inspect-reviewed-workload-bundle", path);
    let lease = CheckpointWriter::acquire(&still_same).unwrap();
    refusal(apply(&still_same), "WriterBusy");
    assert_eq!(fs::read(&still_same).unwrap(), initial);
    drop(lease);
    assert!(success(inspect(&still_same)).contains("exact-reviewed-reference"));
    success(advance(&stale, "reviewed-portable-stale-01", "0"));
    let altered = fs::read(&stale).unwrap();
    assert_eq!(observe(&stale, "status"), observe(&still_same, "status"));
    assert!(success(inspect(&stale)).contains("different-published-checkpoint"));
    refusal(apply(&stale), "StalePublication");
    assert_eq!(fs::read(&stale).unwrap(), altered);
    assert!(success(apply(&still_same)).contains(r#""committed_in_place":true"#));
    assert_eq!(fs::read(&still_same).unwrap(), expected);
    assert!(success(inspect(&still_same)).contains("exact-reviewed-candidate"));
    refusal(apply(&still_same), "StalePublication");
    assert_eq!(fs::read(&bundle).unwrap(), exact_bundle);
    assert_eq!(fs::read(&still_same).unwrap(), expected);
}

#[test]
fn default_scenario_writers_hold_the_lease_without_losing_v1_replay() {
    use simumonde_core::command_checkpoint::{CheckpointWriter, load_published_v1};
    let scratch = Scratch::new();
    let plan = scratch.0.join("neutral.plan");
    let single = scratch.0.join("neutral.bin");
    let atomic = scratch.0.join("atomic.bin");
    let rows = scratch.0.join("neutral.workload");
    let first = "neutral-legacy-first";
    let next = "neutral-legacy-next";
    fs::write(&plan, "add 0 2\nset 1 77\n").unwrap();
    init(&single, &plan);
    assert!(success(advance(&single, first, "50")).contains(r#""outcome":"applied""#));
    let mut legacy = fs::read(&single).unwrap();
    // The historical native V1 uses the same payload with no checksum.
    assert!(legacy.starts_with(b"SMCMIT02"));
    legacy[7] = b'1';
    legacy.truncate(legacy.len() - 4);
    fs::write(&single, &legacy).unwrap();
    fs::write(&atomic, &legacy).unwrap();
    assert_eq!(
        load_published_v1(&single)
            .unwrap()
            .receipts
            .snapshot()
            .len(),
        1
    );
    fs::write(&rows, format!("{next} 50\n")).unwrap();

    let lease = CheckpointWriter::acquire(&single).unwrap();
    refusal(advance(&single, next, "50"), "WriterBusy");
    refusal(workload(&atomic, &rows), "WriterBusy");
    assert_eq!(observe(&single, "trace").matches(first).count(), 1);
    assert_eq!(fs::read(&single).unwrap(), legacy);
    assert_eq!(fs::read(&atomic).unwrap(), legacy);
    drop(lease);

    assert!(success(advance(&single, first, "50")).contains(r#""outcome":"replayed""#));
    fs::write(&rows, format!("{first} 50\n")).unwrap();
    assert!(success(workload(&atomic, &rows)).starts_with(r#"{"applied":0,"replayed":1"#));
    assert_eq!(fs::read(&single).unwrap(), legacy);
    assert_eq!(fs::read(&atomic).unwrap(), legacy);

    fs::write(&rows, format!("{next} 50\n")).unwrap();
    assert!(success(advance(&single, next, "50")).contains(r#""outcome":"applied""#));
    assert!(success(workload(&atomic, &rows)).starts_with(r#"{"applied":1,"replayed":0"#));
    let applied = fs::read(&single).unwrap();
    assert!(applied.starts_with(b"SMCMIT02"));
    assert_eq!(fs::read(&atomic).unwrap(), applied);
    assert_eq!(observe(&atomic, "trace").matches(next).count(), 1);
    assert!(observe(&atomic, "status").contains(r#""tick":2,"debt_ms":0"#));
    assert!(success(workload(&atomic, &rows)).starts_with(r#"{"applied":0,"replayed":1"#));
    assert_eq!(fs::read(&atomic).unwrap(), applied);
}

#[test]
fn retry_reviewed_bundle_confirms_exact_candidate_and_never_overwrites_a_newer_receipt() {
    use simumonde_core::command_checkpoint::CheckpointWriter;
    let dir = Scratch::new();
    let plan = dir.0.join("plan");
    let work = dir.0.join("work");
    let live = dir.0.join("live");
    let bundle = dir.0.join("bundle");
    fs::write(&plan, "add 0 2\n").unwrap();
    fs::write(&work, "reviewed-retry-bundle-01 100\n").unwrap();
    init(&live, &plan);
    success(invoke(&[
        word("export-reviewed-workload-bundle"),
        live.as_os_str(),
        work.as_os_str(),
        bundle.as_os_str(),
    ]));
    fs::remove_file(work).unwrap();
    let retry = || {
        invoke(&[
            word("retry-reviewed-workload-bundle"),
            live.as_os_str(),
            bundle.as_os_str(),
        ])
    };
    assert!(success(retry()).contains(r#""outcome":"published""#));
    let exact = fs::read(&live).unwrap();
    let lease = CheckpointWriter::acquire(&live).unwrap();
    refusal(retry(), "WriterBusy");
    drop(lease);
    assert!(success(retry()).contains(r#""outcome":"already-exact""#));
    assert_eq!(fs::read(&live).unwrap(), exact);
    success(advance(&live, "reviewed-retry-later-01", "0"));
    let later = fs::read(&live).unwrap();
    refusal(retry(), "StalePublication");
    assert_eq!(fs::read(&live).unwrap(), later);
}
