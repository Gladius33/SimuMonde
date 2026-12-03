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
                "simumonde-regional-town-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("test directory: {error}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn invoke(command: &str, path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-regional-town"))
        .arg(command)
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}

fn run(command: &str, path: &Path, args: &[&str]) -> String {
    let output = invoke(command, path, args);
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    String::from_utf8(output.stdout).unwrap()
}

fn reject(command: &str, path: &Path, args: &[&str]) {
    let output = invoke(command, path, args);
    assert!(
        !output.status.success() && output.stdout.is_empty(),
        "{output:?}"
    );
}

#[test]
fn actual_regional_fifo_survives_split_and_wage_and_restock_fund_one_sale() {
    let dir = Temp::new();
    let start = dir.0.join("queued source");
    let direct = dir.0.join("direct");
    let split = dir.0.join("boundary split");
    assert_eq!(run("init", &start, &[]), run("init", &direct, &[]));
    let arrived = run("advance", &start, &["1"]);
    assert!(
        arrived
            .contains(r#""sim_time_s":86399.5,"regional_period":86100,"positions":[[830.4,900]"#)
    );
    assert!(arrived.contains(r#""central":{"stock":0,"cash":200,"sales":0}"#));
    let queued = fs::read(&start).unwrap();
    assert_eq!(run("status", &start, &[]), arrived);
    assert_eq!(fs::read(&start).unwrap(), queued);
    let midnight = run("split", &start, &[split.to_str().unwrap(), "1"]);
    assert_eq!(midnight, run("advance", &direct, &["2"]));
    assert_eq!(fs::read(&start).unwrap(), queued);
    assert_eq!(fs::read(&split).unwrap(), fs::read(&direct).unwrap());
    assert!(midnight.contains(r#""tick":2,"sim_time_s":86400,"regional_period":86400"#));
    assert!(midnight.contains(r#""hunger":[15, 0],"wallets":[0, 100],"central":{"stock":9,"cash":191,"sales":1},"farm_stock":0,"treasury":123,"wages_paid":[4,0]"#));
    assert!(midnight.contains(r#""regional_commits":1,"served_ids":[1],"wait_seconds":0.5"#));

    let later = run("advance", &split, &["1"]);
    assert!(later.contains(r#""central":{"stock":9,"cash":191,"sales":1}"#));
    assert!(later.contains(r#""regional_commits":0,"served_ids":[],"wait_seconds":0"#));
    assert_eq!(run("status", &split, &[]), later);
}

#[test]
fn real_joined_road_cut_blocks_freight_and_checked_reopen_restores_procurement() {
    let dir = Temp::new();
    let start = dir.0.join("road source");
    let blocked = dir.0.join("blocked at midnight");
    run("init", &start, &[]);
    let closed = run("road", &start, &["1", "10", "close"]);
    assert!(closed.contains(r#""closed_roads":[[1,10]],"#));
    assert!(closed.contains(r#""replanned":1"#));
    let closed_bytes = fs::read(&start).unwrap();
    assert!(run("status", &start, &[]).contains(r#""closed_roads":[[1,10]],"#));
    run("road", &start, &["10", "1", "close"]);
    assert_eq!(fs::read(&start).unwrap(), closed_bytes);
    reject("road", &start, &["0", "33", "close"]);
    assert_eq!(fs::read(&start).unwrap(), closed_bytes);
    let cut = run("split", &start, &[blocked.to_str().unwrap(), "2"]);
    assert!(cut.contains(r#""central":{"stock":0,"cash":196,"sales":0},"farm_stock":10"#));
    assert!(cut.contains(r#""wages_paid":[4,0]"#));
    assert_eq!(fs::read(&start).unwrap(), closed_bytes);

    let reopened = run("road", &start, &["10", "1", "open"]);
    assert!(reopened.contains(r#""closed_roads":[],"#));
    let at_boundary = run("advance", &start, &["2"]);
    assert!(at_boundary.contains(r#""central":{"stock":10,"cash":187,"sales":0},"farm_stock":0"#));
}

#[test]
fn incompatible_old_files_and_invalid_commands_never_publish() {
    let dir = Temp::new();
    let path = dir.0.join("valid");
    let occupied = dir.0.join("occupied");
    let unused = dir.0.join("unused");
    run("init", &path, &[]);
    fs::write(&occupied, b"unrelated").unwrap();
    let saved = fs::read(&path).unwrap();
    for (command, source, args) in [
        ("init", &path, vec![]),
        ("init", &occupied, vec![]),
        ("advance", &path, vec!["65"]),
        ("advance", &path, vec!["0"]),
        ("advance", &path, vec!["+2"]),
        ("advance", &occupied, vec!["2"]),
        ("split", &path, vec![path.to_str().unwrap(), "1"]),
        ("split", &path, vec![occupied.to_str().unwrap(), "1"]),
        ("split", &path, vec![unused.to_str().unwrap(), "0"]),
    ] {
        reject(command, source, &args);
        assert!(!unused.exists());
        assert_eq!(fs::read(&path).unwrap(), saved);
        assert_eq!(fs::read(&occupied).unwrap(), b"unrelated");
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
}

#[test]
fn explicit_legacy_selector_rejects_demo_layout_even_with_correct_population() {
    let dir = Temp::new();
    let demo = dir.0.join("synthetic");
    let new = dir.0.join("must-not-exist");
    run("init", &demo, &[]);
    let native = fs::read(&demo).unwrap();
    // Matching the resident count is insufficient: this file has a
    // different configured building capacity and is not an imported layout.
    for count in ["2", "0", "100001", "+2"] {
        let rejected = Command::new(env!("CARGO_BIN_EXE_simumonde-regional-town"))
            .args(["--legacy-central", count, "split"])
            .arg(&demo)
            .arg(&new)
            .arg("1")
            .output()
            .unwrap();
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
        assert!(!new.exists());
        assert_eq!(fs::read(&demo).unwrap(), native);
    }
}

#[test]
fn typed_backup_keeps_queued_owner_and_restarts_the_same_period_once() {
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};

    let dir = Temp::new();
    let live = dir.0.join("live");
    let backup = dir.0.join("backup");
    let absent = dir.0.join("must-not-exist");
    let staged = dir.0.join(".SimuMonde-stage-82-0");
    let invalid = dir.0.join("invalid");
    let source_path = |path: &Path| path.to_str().unwrap().to_owned();

    run("init", &live, &[]);
    let queued_status = run("advance", &live, &["1"]);
    assert!(queued_status.contains(r#""sim_time_s":86399.5"#));
    let before = fs::read(&live).unwrap();
    let backup_path = source_path(&backup);
    let absent_path = source_path(&absent);
    assert_eq!(
        run("backup", &live, &[&backup_path]).trim(),
        r#"{"outcome":"backed-up","scope":"native-central-regional-town"}"#
    );
    assert_eq!(fs::read(&backup).unwrap(), before);
    assert_eq!(run("status", &backup, &[]), queued_status);
    reject("backup", &live, &[&backup_path]);
    reject("backup", &live, &[&source_path(&live)]);
    reject("backup", &live, &[&source_path(&staged)]);
    assert!(!staged.exists());

    // Matching population is insufficient on a different configured layout.
    let wrong_layout = Command::new(env!("CARGO_BIN_EXE_simumonde-regional-town"))
        .args(["--legacy-central", "2", "backup"])
        .args([&live, &absent])
        .output()
        .unwrap();
    assert!(!wrong_layout.status.success());
    assert!(wrong_layout.stdout.is_empty());

    fs::write(&staged, &before).unwrap();
    reject("backup", &staged, &[&absent_path]);
    fs::write(&invalid, &before[..11]).unwrap();
    reject("backup", &invalid, &[&absent_path]);
    let mut broken = before.clone();
    *broken.last_mut().unwrap() ^= 1;
    fs::write(&invalid, broken).unwrap();
    reject("backup", &invalid, &[&absent_path]);
    command_checkpoint::save(&invalid, b"foreign payload", &CommandReceipts::default()).unwrap();
    reject("backup", &invalid, &[&absent_path]);

    // Give a late malformed FIFO timestamp a completely fresh valid CRC.
    let mut malformed = command_checkpoint::load(&live).unwrap().state;
    let queue_timestamp = malformed.len() - 8;
    assert_eq!(&malformed[queue_timestamp..], &86_399.5_f64.to_le_bytes());
    malformed[queue_timestamp..].copy_from_slice(&86_500.0_f64.to_le_bytes());
    command_checkpoint::save(&invalid, &malformed, &CommandReceipts::default()).unwrap();
    assert!(command_checkpoint::load(&invalid).is_ok());
    reject("backup", &invalid, &[&absent_path]);
    assert!(!absent.exists());
    assert_eq!(fs::read(&live).unwrap(), before);
    assert_eq!(fs::read(&backup).unwrap(), before);
    assert_eq!(fs::read(&staged).unwrap(), before);

    let after_backup = run("advance", &backup, &["1"]);
    assert!(after_backup.contains(r#""sim_time_s":86400,"regional_period":86400"#));
    assert!(after_backup.contains(r#""central":{"stock":9,"cash":191,"sales":1}"#));
    assert!(after_backup.contains(r#""wages_paid":[4,0]"#));
    assert!(after_backup.contains(r#""served_ids":[1],"wait_seconds":0.5"#));
    assert_eq!(fs::read(&live).unwrap(), before);
    assert_eq!(run("advance", &live, &["1"]), after_backup);
    assert_eq!(fs::read(&live).unwrap(), fs::read(&backup).unwrap());
    assert!(
        run("advance", &backup, &["1"])
            .contains(r#""regional_commits":0,"served_ids":[],"wait_seconds":0"#)
    );
}

#[test]
fn compare_published_joined_revisions_reports_only_verified_aggregate_changes() {
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};

    let dir = Temp::new();
    let left = dir.0.join("left");
    let right = dir.0.join("right");
    let road_version = dir.0.join("road-version");
    let invalid = dir.0.join("invalid");
    let orphan = dir.0.join(".SimuMonde-stage-17-1");
    run("init", &left, &[]);
    run("advance", &left, &["1"]); // real arrival waiting for the next period
    let old = fs::read(&left).unwrap();
    let right_arg = right.to_str().unwrap();
    run("backup", &left, &[right_arg]);

    let identical = run("compare", &left, &[right_arg]);
    assert!(identical.contains(r#""exact_bytes":true"#));
    assert_eq!(identical.matches(r#""tick":1,"time":86399.5"#).count(), 2);
    assert_eq!(
        identical
            .matches(r#""food_requests":1,"wallet_total":100"#)
            .count(),
        2
    );
    assert!(identical.contains(r#""regional_accounts_changed":false,"wage_claims_changed":false"#));

    let road_arg = road_version.to_str().unwrap();
    run("backup", &left, &[road_arg]);
    run("road", &road_version, &["1", "10", "close"]);
    let road_bytes = fs::read(&road_version).unwrap();
    let same_clock_other_roads = run("compare", &left, &[road_arg]);
    assert_eq!(
        same_clock_other_roads
            .matches(r#""tick":1,"time":86399.5"#)
            .count(),
        2
    );
    assert!(same_clock_other_roads.contains(r#""exact_bytes":false"#));
    assert!(same_clock_other_roads.contains(r#""roads_changed":true"#));

    run("advance", &right, &["1"]); // midnight payroll, restock, then the queued sale
    let now = fs::read(&right).unwrap();
    let progressed = run("compare", &left, &[right_arg]);
    assert_eq!(run("compare", &left, &[right_arg]), progressed);
    assert!(progressed.contains(r#""tick":1,"time":86399.5"#));
    assert!(progressed.contains(r#""tick":2,"time":86400"#));
    assert!(progressed.contains(r#""food_requests":0,"wallet_total":100"#));
    assert!(progressed.contains(r#""food_queue_changed":true,"wallets_changed":false"#));
    assert!(progressed.contains(r#""regional_accounts_changed":true,"wage_claims_changed":true"#));
    for private_column in [
        "positions",
        "hunger",
        "wallets",
        "served_ids",
        "resident_ids",
    ] {
        assert!(!progressed.contains(&format!("\"{private_column}\"")));
    }

    fs::write(&orphan, &now).unwrap();
    reject("compare", &left, &[orphan.to_str().unwrap()]);
    reject("compare", &orphan, &[right_arg]);
    let invalid_arg = invalid.to_str().unwrap();
    let mut broken = now.clone();
    *broken.last_mut().unwrap() ^= 1;
    fs::write(&invalid, &broken).unwrap();
    reject("compare", &left, &[invalid_arg]);
    command_checkpoint::save(&invalid, b"foreign payload", &CommandReceipts::default()).unwrap();
    reject("compare", &left, &[invalid_arg]);
    let mut malformed = command_checkpoint::load(&left).unwrap().state;
    let queue_timestamp = malformed.len() - 8;
    malformed[queue_timestamp..].copy_from_slice(&86_500.0_f64.to_le_bytes());
    command_checkpoint::save(&invalid, &malformed, &CommandReceipts::default()).unwrap();
    assert!(command_checkpoint::load(&invalid).is_ok());
    reject("compare", &left, &[invalid_arg]);
    let wrong_layout = Command::new(env!("CARGO_BIN_EXE_simumonde-regional-town"))
        .args(["--legacy-central", "2", "compare"])
        .args([&left, &right])
        .output()
        .unwrap();
    assert!(!wrong_layout.status.success() && wrong_layout.stdout.is_empty());

    assert_eq!(fs::read(&left).unwrap(), old);
    assert_eq!(fs::read(&right).unwrap(), now);
    assert_eq!(fs::read(&road_version).unwrap(), road_bytes);
    assert_eq!(fs::read(&orphan).unwrap(), now);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 5);
}
