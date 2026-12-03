#![cfg(feature = "legacy-full")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-native-town-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn invoke(command: &str, path: &Path, values: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-town"))
        .arg(command)
        .arg(path)
        .args(values)
        .output()
        .unwrap()
}

fn run(command: &str, path: &Path, values: &[&str]) -> String {
    let output = invoke(command, path, values);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn actual_town_restarts_with_workplace_closure_and_both_market_sales() {
    let temp = Temp::new();
    let continuous = temp.0.join("continuous");
    let staged = temp.0.join("restart with spaces");
    for path in [&continuous, &staged] {
        let initialized = run("init", path, &[]);
        assert!(initialized.contains(
            r#""workplace_capacity":20,"central":{"stock":1,"sales":0,"cash":0,"waiting":1}"#
        ));
        assert!(initialized.contains(r#"{"id":1,"workplace":0,"activity":1"#));
        let closed = run("workplace", path, &["close"]);
        assert!(closed.contains(r#""tick":1,"sim_time_s":28800,"workplace_capacity":0"#));
        assert!(closed.contains(r#"{"id":1,"workplace":0,"activity":0"#));
    }
    let uninterrupted = run("advance", &continuous, &["11"]);
    let first = run("advance", &staged, &["1"]);
    assert!(first.contains(r#""central":{"stock":0,"sales":1,"cash":3,"waiting":0}"#));
    assert!(first.contains(r#""east":{"stock":1,"sales":0,"cash":0,"waiting":0}"#));
    assert!(first.contains(r#"{"id":1,"workplace":0,"activity":4"#));
    let after_first = fs::read(&staged).unwrap();
    assert_eq!(run("status", &staged, &[]), first);
    assert_eq!(fs::read(&staged).unwrap(), after_first);

    let second = run("advance", &staged, &["9"]);
    assert!(
        second.contains(
            r#""east":{"stock":0,"sales":1,"cash":3,"waiting":0},"household_transfers":3"#
        )
    );
    assert!(second.contains(r#""hunger":38,"wallet":0"#));
    assert_eq!(run("advance", &staged, &["1"]), uninterrupted);
    assert_eq!(run("status", &staged, &[]), uninterrupted);
    assert_eq!(fs::read(&staged).unwrap(), fs::read(&continuous).unwrap());

    let reopened = run("workplace", &staged, &["open"]);
    assert!(reopened.starts_with(r#"{"tick":12,"sim_time_s":"#));
    assert!(reopened.contains(r#""workplace_capacity":20"#));
    assert!(reopened.contains(r#""east":{"stock":0,"sales":1,"cash":3,"waiting":0}"#));
}

#[test]
fn invalid_operation_and_second_initialize_never_reset_the_destination() {
    let temp = Temp::new();
    let path = temp.0.join("town");
    run("init", &path, &[]);
    let saved = fs::read(&path).unwrap();
    for (command, inputs) in [
        ("init", vec![]),
        ("advance", vec!["0"]),
        ("advance", vec!["65"]),
        ("advance", vec!["+2"]),
        ("workplace", vec!["unknown"]),
    ] {
        let result = invoke(command, &path, &inputs);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), saved);
    }
    fs::write(&path, b"intentionally unrelated").unwrap();
    for (command, inputs) in [("init", vec![]), ("status", vec![]), ("advance", vec!["1"])] {
        let result = invoke(command, &path, &inputs);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), b"intentionally unrelated");
    }
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
}

#[test]
fn single_native_capacity_batch_releases_worker_cancels_waiter_and_reroutes_after_restart() {
    let temp = Temp::new();
    let path = temp.0.join("town");
    run("init", &path, &[]);
    let original = fs::read(&path).unwrap();
    let initial = run("capacity", &path, &[]);
    assert!(
        initial.contains(r#""capacity":{"workplace":20,"central-market":20,"east-market":20}"#)
    );
    assert_eq!(fs::read(&path).unwrap(), original);
    for invalid in [
        vec!["workplace=close", "central-market=close", "unknown=reset"],
        vec!["workplace=close", "central-market=close", "workplace=reset"],
        vec!["workplace=close", "central-market=invalid"],
    ] {
        let rejected = invoke("capacity", &path, &invalid);
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    let closed = run(
        "capacity",
        &path,
        &["workplace=close", "central-market=close"],
    );
    assert_eq!(
        closed,
        concat!(
            r#"{"tick":1,"sim_time_s":28800,"capacity":{"workplace":0,"central-market":0,"east-market":20},"released_workers":[1],"cancelled_waiters":{"central-market":1,"east-market":0}}"#,
            "\n"
        )
    );
    let closed_file = fs::read(&path).unwrap();
    let loaded = run("capacity", &path, &[]);
    assert!(loaded.contains(
        r#""capacity":{"workplace":0,"central-market":0,"east-market":20},"released_workers":[]"#
    ));
    assert_eq!(fs::read(&path).unwrap(), closed_file);
    let first = run("advance", &path, &["1"]);
    assert!(first.contains(r#""central":{"stock":1,"sales":0,"cash":0,"waiting":0}"#));
    assert!(first.contains(r#"{"id":1,"workplace":0,"activity":4,"x":1792.0687"#));
    let rerouted = run("advance", &path, &["9"]);
    assert!(
        rerouted.contains(
            r#""east":{"stock":0,"sales":1,"cash":3,"waiting":0},"household_transfers":3"#
        )
    );
    assert!(rerouted.contains(r#""central":{"stock":1,"sales":0,"cash":0,"waiting":0}"#));

    let reopened = run(
        "capacity",
        &path,
        &["workplace=reset", "central-market=open"],
    );
    assert!(reopened.starts_with(r#"{"tick":11,"sim_time_s":"#));
    assert!(
        reopened.contains(r#""capacity":{"workplace":20,"central-market":20,"east-market":20}"#)
    );
    assert_eq!(run("capacity", &path, &[]), reopened);
    assert!(
        run("status", &path, &[]).contains(r#""east":{"stock":0,"sales":1,"cash":3,"waiting":0}"#)
    );
}

#[test]
fn separate_paid_town_restarts_with_wages_in_the_wallet_then_an_east_market_purchase() {
    let dir = Temp::new();
    let split = dir.0.join("paid split");
    let continuous = dir.0.join("paid continuous");
    for path in [&split, &continuous] {
        let start = run("paid-init", path, &[]);
        assert!(start.contains(r#""farm":{"cash":2,"paid":0,"resident_2_due":3}"#));
        assert!(start.contains(r#""clinic":{"cash":1,"paid":0,"resident_2_due":1}"#));
        assert!(start.contains(
            r#""id":2,"workplace":1,"activity":3,"x":900,"y":910,"hunger":0,"wallet":0"#
        ));
        let closed = run(
            "paid-capacity",
            path,
            &["workplace=close", "central-market=close"],
        );
        assert!(closed.contains(r#""central-market":0,"east-market":20},"released_workers":[1]"#));
    }
    let first = run("paid-advance", &split, &["1"]);
    assert!(first.contains(r#""farm":{"cash":0,"paid":2,"resident_2_due":1}"#));
    assert!(first.contains(r#""clinic":{"cash":0,"paid":1,"resident_2_due":0}"#));
    assert!(
        first
            .contains(r#""id":2,"workplace":1,"activity":3,"x":900,"y":910,"hunger":0,"wallet":3"#)
    );
    assert!(first.contains(r#""east":{"stock":1,"sales":0,"cash":0,"waiting":0}"#));
    let checkpoint = fs::read(&split).unwrap();
    assert_eq!(run("paid-status", &split, &[]), first);
    assert_eq!(fs::read(&split).unwrap(), checkpoint);
    let purchase = run("paid-advance", &split, &["9"]);
    assert!(purchase.contains(r#""central":{"stock":1,"sales":0,"cash":0,"waiting":0}"#));
    assert!(
        purchase.contains(
            r#""east":{"stock":0,"sales":1,"cash":3,"waiting":0},"household_transfers":3"#
        )
    );
    assert!(
        purchase
            .contains(r#""id":2,"workplace":1,"activity":3,"x":900,"y":910,"hunger":0,"wallet":0"#)
    );
    assert!(purchase.contains(r#""farm":{"cash":0,"paid":2,"resident_2_due":1}"#));
    assert_eq!(purchase, run("paid-advance", &continuous, &["10"]));
    assert_eq!(fs::read(&split).unwrap(), fs::read(&continuous).unwrap());
}

#[test]
fn paid_town_rejects_mismatched_formats_bad_batches_and_a_late_invalid_payroll_record() {
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let dir = Temp::new();
    let plain = dir.0.join("plain");
    let paid = dir.0.join("paid");
    let corrupt = dir.0.join("bad payroll");
    run("init", &plain, &[]);
    run("paid-init", &paid, &[]);
    for (command, path, args) in [
        ("paid-status", &plain, vec![]),
        ("paid-advance", &plain, vec!["1"]),
        ("paid-capacity", &plain, vec!["workplace=close"]),
        ("paid-init", &plain, vec![]),
        ("status", &paid, vec![]),
        ("advance", &paid, vec!["1"]),
        ("capacity", &paid, vec!["workplace=close"]),
        ("init", &paid, vec![]),
        ("paid-advance", &paid, vec!["65"]),
        (
            "paid-capacity",
            &paid,
            vec!["workplace=close", "east-market=close", "central-market=bad"],
        ),
        (
            "paid-capacity",
            &paid,
            vec!["workplace=close", "east-market=close", "workplace=reset"],
        ),
    ] {
        let saved = fs::read(path).unwrap();
        let rejected = invoke(command, path, &args);
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
        assert_eq!(fs::read(path).unwrap(), saved);
    }
    // Preserve the outer framing and CRC, but invalidate the last indexed
    // claim. The actual late validator must reject it without publication.
    let mut invalid = command_checkpoint::load(&paid).unwrap().state;
    let end = invalid.len();
    invalid[end - 8..].copy_from_slice(&0_u64.to_le_bytes());
    command_checkpoint::save(&corrupt, &invalid, &CommandReceipts::default()).unwrap();
    let saved = fs::read(&corrupt).unwrap();
    let rejected = invoke("paid-advance", &corrupt, &["1"]);
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("Payroll"));
    assert_eq!(fs::read(&corrupt).unwrap(), saved);
}
