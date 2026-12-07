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
