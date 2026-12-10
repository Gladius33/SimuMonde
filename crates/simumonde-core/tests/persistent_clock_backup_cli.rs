use simumonde_core::command_checkpoint::{load, save};
use simumonde_core::command_receipts::CommandReceipts;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn clock(command: &str, paths: &[&Path], tail: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-clock"))
        .arg(command)
        .args(paths)
        .args(tail)
        .output()
        .unwrap()
}

#[test]
fn exact_backup_continues_commits_and_refuses_unpublished_or_invalid_sources() {
    let dir = Fixture(
        std::env::temp_dir().join(format!("simumonde-clock-backup-cli-{}", std::process::id())),
    );
    std::fs::create_dir(&dir.0).unwrap();
    let live = dir.0.join("live");
    let backup = dir.0.join("backup");
    let stage = dir.0.join(".SimuMonde-stage-82-0");
    let missing = dir.0.join("missing");
    assert!(clock("init", &[&live], &[]).status.success());
    let first = ["clock-backup-key-001", "250"];
    assert!(clock("advance", &[&live], &first).status.success());
    let before = std::fs::read(&live).unwrap();

    std::fs::write(&stage, &before[..12]).unwrap();
    assert!(clock("backup", &[&live, &backup], &[]).status.success());
    assert_eq!(std::fs::read(&backup).unwrap(), before);
    assert_eq!(std::fs::read(&live).unwrap(), before);
    assert_eq!(std::fs::read(&stage).unwrap(), before[..12]);
    assert!(!clock("backup", &[&live, &backup], &[]).status.success());
    assert!(!clock("backup", &[&live, &live], &[]).status.success());
    let bad_dest = dir.0.join(".simumonde-stage-44-1");
    assert!(!clock("backup", &[&live, &bad_dest], &[]).status.success());
    assert!(!bad_dest.exists());
    let replayed = clock("advance", &[&backup], &first);
    assert!(replayed.status.success());
    assert!(String::from_utf8_lossy(&replayed.stdout).contains(r#""outcome":"replayed""#));
    assert_eq!(std::fs::read(&backup).unwrap(), before);

    let continuation = ["clock-backup-key-002", "320"];
    let continued = clock("advance", &[&backup], &continuation);
    assert!(continued.status.success());
    assert_eq!(std::fs::read(&live).unwrap(), before);
    let direct = clock("advance", &[&live], &continuation);
    assert!(direct.status.success());
    assert_eq!(direct.stdout, continued.stdout);
    assert_eq!(
        std::fs::read(&live).unwrap(),
        std::fs::read(&backup).unwrap()
    );

    std::fs::write(&stage, &before).unwrap(); // complete but unpublished name
    let bad = dir.0.join("bad-source");
    let mut corrupt = before.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    let v1 = [b"SMCMIT01".as_slice(), &before[8..before.len() - 4]].concat();
    for invalid in [before[..11].to_vec(), corrupt, v1] {
        std::fs::write(&bad, &invalid).unwrap();
        assert!(!clock("backup", &[&bad, &missing], &[]).status.success());
        assert_eq!(std::fs::read(&bad).unwrap(), invalid);
        assert!(!missing.exists());
    }
    save(&bad, b"not a clock", &CommandReceipts::default()).unwrap();
    assert!(!clock("backup", &[&bad, &missing], &[]).status.success());
    let mut receipts = CommandReceipts::default();
    receipts
        .record_success("foreign-command-0001", [0; 32], vec![0; 4])
        .unwrap();
    save(&bad, &load(&live).unwrap().state, &receipts).unwrap();
    assert!(!clock("backup", &[&bad, &missing], &[]).status.success());
    assert!(!clock("backup", &[&stage, &missing], &[]).status.success());
    assert_eq!(std::fs::read(&stage).unwrap(), before);
    assert!(!missing.exists());
}

#[test]
fn reviewed_backup_rejects_even_receipt_only_drift_at_same_clock_state() {
    let dir = Fixture(std::env::temp_dir().join(format!(
        "simumonde-clock-reviewed-backup-{}",
        std::process::id()
    )));
    std::fs::create_dir(&dir.0).unwrap();
    let live = dir.0.join("live");
    let reviewed = dir.0.join("reviewed");
    let dest = dir.0.join("accepted");
    let rejected = dir.0.join("rejected");
    for path in [&live, &reviewed] {
        assert!(clock("init", &[path], &[]).status.success());
    }
    assert!(
        clock("advance", &[&live], &["clock-review-key-one", "300"])
            .status
            .success()
    );
    assert!(
        clock("advance", &[&reviewed], &["clock-review-key-two", "300"])
            .status
            .success()
    );
    let before = std::fs::read(&live).unwrap();
    let different = std::fs::read(&reviewed).unwrap();
    assert_ne!(before, different);
    assert_eq!(
        clock("status", &[&live], &[]).stdout,
        clock("status", &[&reviewed], &[]).stdout
    );
    let fail = clock("backup-reviewed", &[&live, &reviewed, &rejected], &[]);
    assert!(!fail.status.success() && fail.stdout.is_empty());
    assert!(String::from_utf8_lossy(&fail.stderr).contains("StalePublication"));
    assert!(!rejected.exists());
    assert_eq!(std::fs::read(&live).unwrap(), before);
    assert_eq!(std::fs::read(&reviewed).unwrap(), different);
    std::fs::write(&reviewed, &before).unwrap();
    assert!(
        clock("backup-reviewed", &[&live, &reviewed, &dest], &[])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&dest).unwrap(), before);
    assert!(
        !clock("backup-reviewed", &[&live, &reviewed, &dest], &[])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&dest).unwrap(), before);
}
