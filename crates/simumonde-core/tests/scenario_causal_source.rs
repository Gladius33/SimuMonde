use simumonde_core::command_checkpoint::{load, save};
use simumonde_core::command_receipts::{CommandReceipts, RECEIPT_LIMIT};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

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
                "simumonde-scenario-causal-source-{}-{nonce}-{suffix}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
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
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scenario(command: &str, path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-scenario"))
        .arg(command)
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

fn run(command: &str, path: &Path, args: &[&str]) -> String {
    let output = scenario(command, path, args);
    assert!(
        output.status.success(),
        "{:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn fixture(dir: &Scratch) -> PathBuf {
    let path = dir.0.join("scenario");
    let plan = dir.0.join("plan");
    fs::write(&plan, "add 0 2\n").unwrap();
    run("init", &path, &["100", "1", plan.to_str().unwrap()]);
    run("advance", &path, &["causal-source-first-01", "100"]);
    run("advance", &path, &["causal-source-second-01", "100"]);
    run("advance", &path, &["causal-source-zero-01", "0"]);
    path
}

#[test]
fn source_binds_to_full_validated_receipts_and_never_promotes_staging() {
    let dir = Scratch::new();
    let path = fixture(&dir);
    let valid_trace = dir.0.join("valid.trace");
    let valid_trace_arg = valid_trace.to_str().unwrap();
    let output = dir.0.join("unpublished.trace");
    let output_arg = output.to_str().unwrap();
    let original = fs::read(&path).unwrap();
    assert_eq!(
        run("export-causal", &path, &[valid_trace_arg, "41"]).trim(),
        r#"{"stream":41,"events":2}"#
    );
    run("verify-causal", &path, &[valid_trace_arg]);
    let valid_trace_bytes = fs::read(&valid_trace).unwrap();

    let record = load(&path).unwrap();
    let bad = dir.0.join("bad");
    let mut receipts = CommandReceipts::default();
    for (index, row) in record.receipts.snapshot().into_iter().enumerate() {
        let response = if index == 2 {
            // The late command still has no events and the scenario state
            // stays valid, but the reply's elapsed value no longer binds.
            String::from_utf8(row.response)
                .unwrap()
                .replacen(r#""elapsed_ms":0"#, r#""elapsed_ms":1"#, 1)
                .into_bytes()
        } else {
            row.response
        };
        receipts
            .record_success(&row.key, row.digest, response)
            .unwrap();
    }
    save(&bad, &record.state, &receipts).unwrap();
    load(&bad).unwrap(); // Prove it has intact V2 framing/receipts/checksum.
    let naked = dir.0.join("naked");
    save(&naked, &record.state, &CommandReceipts::default()).unwrap();
    let stage = dir.0.join(".simumonde-stage-7-0");
    fs::copy(&path, &stage).unwrap();

    for source in [&bad, &naked, &stage] {
        let before = fs::read(source).unwrap();
        for rejected in [
            scenario("export-causal", source, &[output_arg, "41"]),
            scenario("verify-causal", source, &[valid_trace_arg]),
        ] {
            assert!(!rejected.status.success());
            assert!(rejected.stdout.is_empty());
        }
        assert!(!output.exists());
        assert_eq!(fs::read(source).unwrap(), before);
    }
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::read(&valid_trace).unwrap(), valid_trace_bytes);
}

#[test]
fn full_window_can_export_a_valid_suffix_after_earlier_receipt_eviction() {
    let dir = Scratch::new();
    let path = fixture(&dir);
    let record = load(&path).unwrap();
    let mut receipts = record.receipts;
    let zero_step = receipts.snapshot().pop().unwrap();
    for index in 0..RECEIPT_LIMIT - 2 {
        receipts
            .record_success(
                &format!("causal-aged-{index:08}"),
                zero_step.digest,
                zero_step.response.clone(),
            )
            .unwrap();
    }
    assert_eq!(receipts.len(), RECEIPT_LIMIT);
    assert_eq!(receipts.snapshot()[0].key, "causal-source-second-01");
    save(&path, &record.state, &receipts).unwrap();

    let published = fs::read(&path).unwrap();
    let trace = dir.0.join("aged.trace");
    let trace_arg = trace.to_str().unwrap();
    assert_eq!(
        run("export-causal", &path, &[trace_arg, "42"]).trim(),
        r#"{"stream":42,"events":1}"#
    );
    assert!(run("replay-causal", &trace, &[]).starts_with(r#"[{"tick":2,"#));
    assert_eq!(
        run("verify-causal", &path, &[trace_arg]).trim(),
        r#"{"verified":true,"stream":42,"events":1}"#
    );
    assert_eq!(fs::read(&path).unwrap(), published);
}

#[test]
fn standalone_causal_pages_pin_the_old_end_and_never_advance_the_source() {
    let dir = Scratch::new();
    let source = fixture(&dir);
    let pinned = dir.0.join("pinned");
    let current = dir.0.join("current");
    let pin = pinned.to_str().unwrap();
    let cur = current.to_str().unwrap();
    run("export-causal", &source, &[pin, "57"]);
    run("advance", &source, &["causal-source-third-01", "100"]);
    run("export-causal", &source, &[cur, "57"]);
    let snapshot = fs::read(&source).unwrap();
    let pinned_bytes = fs::read(&pinned).unwrap();
    let current_bytes = fs::read(&current).unwrap();
    let first = run("page-causal", &pinned, &[cur, "0", "2", "1", "mul"]);
    assert!(first.contains(r#""next":1,"horizon":2,"complete":false,"delivered":0"#));
    let last = run("page-causal", &pinned, &[cur, "1", "2", "3", "add"]);
    assert!(last.contains(r#""next":2,"horizon":2,"complete":true,"delivered":1"#));
    assert!(last.contains(r#""tick":2"#));
    assert!(!last.contains(r#""tick":3"#));
    let rejected = scenario("page-causal", &pinned, &[cur, "0", "3", "1"]);
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert_eq!(fs::read(&source).unwrap(), snapshot);
    assert_eq!(fs::read(&pinned).unwrap(), pinned_bytes);
    assert_eq!(fs::read(&current).unwrap(), current_bytes);
}
