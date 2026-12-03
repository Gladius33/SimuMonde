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

#[test]
fn paid_town_receipts_replay_original_wallet_and_tick_without_reapplying_after_restart() {
    use simumonde_core::command_checkpoint;
    let dir = Temp::new();
    let source = dir.0.join("existing paid town");
    let session = dir.0.join("receipt session");
    run("paid-init", &source, &[]);
    run(
        "paid-capacity",
        &source,
        &["workplace=close", "central-market=close"],
    );
    let source_bytes = fs::read(&source).unwrap();
    let source_arg = source.to_str().unwrap();
    assert_eq!(
        run("paid-receipt-init", &session, &[source_arg]),
        run("paid-status", &source, &[])
    );
    let initialized = fs::read(&session).unwrap();
    let duplicate = invoke("paid-receipt-init", &session, &[source_arg]);
    assert!(!duplicate.status.success());
    assert!(duplicate.stdout.is_empty());
    assert_eq!(fs::read(&session).unwrap(), initialized);

    let first = run(
        "paid-receipt-advance",
        &session,
        &["town-paid-replay-a-01", "1"],
    );
    assert!(first.starts_with(r#"{"outcome":"applied","state":{"tick":2,"#));
    assert!(
        first.contains(r#""wallet":3}],"payroll":{"farm":{"cash":0,"paid":2,"resident_2_due":1}"#)
    );
    let later = run(
        "paid-receipt-advance",
        &session,
        &["town-paid-replay-b-01", "9"],
    );
    assert!(later.starts_with(r#"{"outcome":"applied","state":{"tick":11,"#));
    assert!(
        later.contains(
            r#""east":{"stock":0,"sales":1,"cash":3,"waiting":0},"household_transfers":3"#
        )
    );
    let saved = fs::read(&session).unwrap();
    let replay = run(
        "paid-receipt-advance",
        &session,
        &["town-paid-replay-a-01", "01"],
    );
    assert_eq!(replay, first.replacen("\"applied\"", "\"replayed\"", 1));
    let conflict = invoke(
        "paid-receipt-advance",
        &session,
        &["town-paid-replay-a-01", "2"],
    );
    assert!(!conflict.status.success() && conflict.stdout.is_empty());
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("ConflictingPayload"));
    assert!(run("paid-receipt-status", &session, &[]).starts_with(r#"{"tick":11,"#));
    assert_eq!(fs::read(&session).unwrap(), saved);
    assert_eq!(fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        command_checkpoint::load(&session).unwrap().receipts.len(),
        2
    );
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}

#[test]
fn paid_town_receipt_mode_rejects_mismatches_and_late_invalid_nested_state_without_writes() {
    use simumonde_core::command_checkpoint;
    let dir = Temp::new();
    let source = dir.0.join("paid");
    let session = dir.0.join("receipted");
    let bad = dir.0.join("bad receipt session");
    run("paid-init", &source, &[]);
    run("paid-receipt-init", &session, &[source.to_str().unwrap()]);
    let mut snapshot = command_checkpoint::load(&session).unwrap();
    let end = snapshot.state.len();
    snapshot.state[end - 8..].copy_from_slice(&0_u64.to_le_bytes());
    // Re-wrap with a valid CRC and valid receipt-session format; the
    // authoritative payroll decoder must reject the late bad indexed claim.
    command_checkpoint::save(&bad, &snapshot.state, &snapshot.receipts).unwrap();
    for (command, path, args, expected) in [
        ("paid-status", &session, vec![], "Format"),
        (
            "paid-receipt-status",
            &source,
            vec![],
            "not a paid-town receipt session",
        ),
        (
            "paid-receipt-advance",
            &source,
            vec!["town-paid-invalid-a", "1"],
            "not a paid-town receipt session",
        ),
        (
            "paid-receipt-advance",
            &session,
            vec!["invalid", "1"],
            "InvalidKey",
        ),
        (
            "paid-receipt-advance",
            &bad,
            vec!["town-paid-invalid-a", "1"],
            "Payroll",
        ),
    ] {
        let saved = fs::read(path).unwrap();
        let rejected = invoke(command, path, &args);
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
        assert!(String::from_utf8_lossy(&rejected.stderr).contains(expected));
        assert_eq!(fs::read(path).unwrap(), saved);
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 3);
}

fn recreate_town_v1(current: &Path, legacy: &Path, paid: bool) {
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let mut state = command_checkpoint::load(current).unwrap().state;
    let (begin, end) = if paid {
        assert!(state.starts_with(b"SMTPAY01"));
        let town_size = u32::from_le_bytes(state[8..12].try_into().unwrap());
        state[8..12].copy_from_slice(&(town_size - 18).to_le_bytes());
        (17, 17 + town_size as usize)
    } else {
        (0, state.len())
    };
    assert_eq!(&state[begin..begin + 10], b"SMTOWN03\x03\x00");
    // V1 stored the same bounded market state and workplace bindings, but
    // not the two 5-byte employer records or 4-byte work residuals.
    assert_eq!(&state[end - 18..end - 14], &1_u32.to_le_bytes());
    assert_eq!(&state[end - 13..end - 9], &2_u32.to_le_bytes());
    state[begin..begin + 10].copy_from_slice(b"SMTOWN01\x01\x00");
    assert_eq!(&state[end - 8..end], &[0; 8]);
    state.drain(end - 18..end);
    command_checkpoint::save(legacy, &state, &CommandReceipts::default()).unwrap();
}

#[test]
fn explicit_v1_migration_upgrades_ordinary_and_paid_towns_with_trusted_stable_ids() {
    let dir = Temp::new();
    for paid in [false, true] {
        let kind = if paid { "paid" } else { "ordinary" };
        let current = dir.0.join(format!("{kind}-current"));
        let legacy = dir.0.join(format!("{kind}-v1"));
        let upgraded = dir.0.join(format!("{kind}-upgraded"));
        let init = if paid { "paid-init" } else { "init" };
        let status = if paid { "paid-status" } else { "status" };
        let capacity = if paid { "paid-capacity" } else { "capacity" };
        let advance = if paid { "paid-advance" } else { "advance" };
        let migrate = if paid {
            "paid-migrate-v1"
        } else {
            "migrate-v1"
        };
        let other_migrate = if paid {
            "migrate-v1"
        } else {
            "paid-migrate-v1"
        };
        let row_2 = if paid { "2=none" } else { "2=central-market" };

        run(init, &current, &[]);
        run(
            capacity,
            &current,
            &["workplace=close", "central-market=close"],
        );
        recreate_town_v1(&current, &legacy, paid);
        let source = fs::read(&legacy).unwrap();
        let upgraded_arg = upgraded.to_str().unwrap();
        assert!(!invoke(status, &legacy, &[]).status.success());
        for (command, rows) in [
            (migrate, vec![upgraded_arg, "1=farm", "1=farm"]),
            (migrate, vec![upgraded_arg, "1=farm", "2=east-market"]),
            (migrate, vec![upgraded_arg, "1=farm", "2=unknown"]),
            (migrate, vec![upgraded_arg, "1=farm", "3=none"]),
            (other_migrate, vec![upgraded_arg, "1=farm", row_2]),
        ] {
            let rejected = invoke(command, &legacy, &rows);
            assert!(!rejected.status.success());
            assert!(rejected.stdout.is_empty());
            assert!(!upgraded.exists());
            assert_eq!(fs::read(&legacy).unwrap(), source);
        }
        let rejected = invoke(migrate, &current, &[upgraded_arg, "1=farm", row_2]);
        assert!(!rejected.status.success() && !upgraded.exists());

        // Real source has no identity rows, but caller-provided stable IDs
        // can arrive in either order. The upgraded bytes match canonical current format.
        assert_eq!(
            run(migrate, &legacy, &[upgraded_arg, row_2, "1=farm"]),
            run(status, &current, &[])
        );
        let migrated = fs::read(&upgraded).unwrap();
        assert_eq!(migrated, fs::read(&current).unwrap());
        assert!(
            !invoke(migrate, &legacy, &[upgraded_arg, "1=farm", row_2])
                .status
                .success()
        );
        assert!(
            !invoke(
                migrate,
                &legacy,
                &[legacy.to_str().unwrap(), "1=farm", row_2]
            )
            .status
            .success()
        );
        assert_eq!(fs::read(&upgraded).unwrap(), migrated);
        assert_eq!(fs::read(&legacy).unwrap(), source);

        run(advance, &upgraded, &["1"]);
        let split = run(advance, &upgraded, &["9"]);
        let uninterrupted = run(advance, &current, &["10"]);
        assert_eq!(split, uninterrupted);
        assert!(split.contains(r#""east":{"stock":0,"sales":1,"cash":3,"waiting":0}"#));
        assert_eq!(fs::read(&upgraded).unwrap(), fs::read(&current).unwrap());
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 6);
}

#[test]
fn ordinary_job_commands_reassign_schedule_release_and_hire_by_stable_id_after_restart() {
    let dir = Temp::new();
    let path = dir.0.join("ordinary employment");
    run("init", &path, &[]);
    let before = run("job-status", &path, &["2"]);
    assert!(before.contains(r#""id":2,"job":3,"employer":3,"building":"central-market""#));
    let assigned = run("assign-job", &path, &["2", "east-market", "east-market"]);
    assert_eq!(
        assigned,
        concat!(
            r#"{"outcome":"assigned","tick":1,"id":2,"job":3,"employer":5,"building":"east-market","activity":0,"position":[900,910],"goal":[900,910]}"#,
            "\n"
        )
    );
    let saved = fs::read(&path).unwrap();
    assert_eq!(
        run("assign-job", &path, &["2", "east-market", "east-market"]),
        assigned.replacen("\"assigned\"", "\"unchanged\"", 1)
    );
    assert_eq!(
        run("job-status", &path, &["2"]),
        assigned.replacen("\"assigned\"", "\"read-only\"", 1)
    );
    assert_eq!(fs::read(&path).unwrap(), saved);

    // Resident 2 is far from the fixture observer. Run enough ordinary
    // town steps for its real LOD schedule to act on the changed job.
    run("advance", &path, &["51"]);
    let moved = run("job-status", &path, &["2"]);
    assert!(moved.starts_with(r#"{"outcome":"read-only","tick":52,"id":2,"job":3,"employer":5,"building":"east-market","activity":1"#));
    assert!(!moved.contains(r#""position":[900,910]"#));
    assert!(moved.contains(r#""goal":[1819.3038,893.7217]"#));
    let active = fs::read(&path).unwrap();
    let refused = invoke("release-job", &path, &["2"]);
    assert!(!refused.status.success() && refused.stdout.is_empty());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("ActiveWork"));
    assert_eq!(fs::read(&path).unwrap(), active);

    assert!(run("capacity", &path, &["east-market=close"]).contains(r#""released_workers":[2]"#));
    let released = run("release-job", &path, &["2"]);
    assert!(released.contains(r#""id":2,"job":0,"employer":0,"building":null"#));
    let no_job = fs::read(&path).unwrap();
    assert!(run("release-job", &path, &["2"]).contains(r#""outcome":"already-unemployed""#));
    assert_eq!(fs::read(&path).unwrap(), no_job);
    assert!(
        run("assign-job", &path, &["2", "farm", "workplace"])
            .contains(r#""id":2,"job":1,"employer":1,"building":"workplace""#)
    );
}

#[test]
fn ordinary_job_commands_reject_bad_inputs_and_other_owner_files_without_writes() {
    let dir = Temp::new();
    let ordinary = dir.0.join("ordinary");
    let paid = dir.0.join("paid");
    let receipt = dir.0.join("receipt");
    run("init", &ordinary, &[]);
    run("paid-init", &paid, &[]);
    run("paid-receipt-init", &receipt, &[paid.to_str().unwrap()]);
    for (command, path, args) in [
        (
            "assign-job",
            &ordinary,
            vec!["0", "east-market", "east-market"],
        ),
        (
            "assign-job",
            &ordinary,
            vec!["3", "east-market", "east-market"],
        ),
        ("assign-job", &ordinary, vec!["2", "clinic", "workplace"]),
        ("assign-job", &ordinary, vec!["2", "east-market", "unknown"]),
        (
            "assign-job",
            &ordinary,
            vec!["2", "east-market", "central-market"],
        ),
        (
            "assign-job",
            &ordinary,
            vec!["1", "east-market", "east-market"],
        ),
        ("assign-job", &paid, vec!["2", "east-market", "east-market"]),
        ("release-job", &receipt, vec!["2"]),
        ("job-status", &paid, vec!["2"]),
    ] {
        let saved = fs::read(path).unwrap();
        let rejected = invoke(command, path, &args);
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
        assert_eq!(fs::read(path).unwrap(), saved);
    }
}

#[test]
fn actual_paid_worker_arrives_earns_debt_then_is_partially_paid_after_restart() {
    let dir = Temp::new();
    let split = dir.0.join("worker split");
    let direct = dir.0.join("worker direct");
    let started = run("paid-worker-init", &split, &[]);
    assert_eq!(started, run("paid-worker-init", &direct, &[]));
    assert!(started.contains(r#""farm":{"cash":2,"paid":0,"resident_2_due":0}"#));
    assert!(started.contains(
        r#""worker":{"id":1,"employer":1,"residual_seconds":0,"farm_due":0,"goal":[620.5,450]"#
    ));
    let traveling = run("paid-worker-advance", &split, &["1"]);
    assert!(!traveling.contains(r#""x":620.5,"y":450"#));
    assert!(traveling.contains(r#""residual_seconds":0,"farm_due":0"#));
    let mut at_work = String::new();
    for steps in ["32", "64", "64", "60"] {
        at_work = run("paid-worker-advance", &split, &[steps]);
    }
    assert!(at_work.starts_with(r#"{"tick":221,"#));
    assert!(at_work.contains(r#""farm_due":0"#));
    let before = fs::read(&split).unwrap();
    assert_eq!(run("paid-worker-status", &split, &[]), at_work);
    assert_eq!(fs::read(&split).unwrap(), before);
    let accrued = run("paid-worker-advance", &split, &["1"]);
    assert!(accrued.starts_with(r#"{"tick":222,"#));
    assert!(accrued.contains(r#""cash":2,"paid":0"#));
    assert!(accrued.contains(r#""farm_due":3"#));
    assert!(!accrued.contains(r#""wallet":2"#));

    let paid = run("paid-worker-advance", &split, &["1"]);
    assert!(paid.starts_with(r#"{"tick":223,"#));
    assert!(paid.contains(r#""wallet":2},{"id":2"#));
    assert!(paid.contains(r#""cash":0,"paid":2"#));
    assert!(paid.contains(r#""farm_due":1"#));
    for n in ["64", "64", "64"] {
        run("paid-worker-advance", &direct, &[n]);
    }
    assert_eq!(run("paid-worker-advance", &direct, &["31"]), paid);
    assert_eq!(fs::read(&direct).unwrap(), fs::read(&split).unwrap());
    assert_eq!(run("paid-worker-status", &split, &[]), paid);
}

#[test]
fn paid_worker_files_are_separate_and_invalid_steps_never_write() {
    let dir = Temp::new();
    let worker = dir.0.join("worker");
    let paid = dir.0.join("paid");
    run("paid-worker-init", &worker, &[]);
    run("paid-init", &paid, &[]);
    for (command, path, args) in [
        ("paid-worker-init", &worker, vec![]),
        ("paid-worker-advance", &worker, vec!["65"]),
        ("paid-worker-advance", &worker, vec!["0"]),
        ("paid-worker-status", &paid, vec![]),
        ("paid-worker-advance", &paid, vec!["1"]),
        ("paid-advance", &worker, vec!["1"]),
        ("paid-status", &worker, vec![]),
        ("status", &worker, vec![]),
    ] {
        let saved = fs::read(path).unwrap();
        let rejected = invoke(command, path, &args);
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
        assert_eq!(fs::read(path).unwrap(), saved);
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}
