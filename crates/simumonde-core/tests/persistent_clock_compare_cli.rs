use simumonde_core::scheduler::Config;
use simumonde_core::scheduler_checkpoint::PersistentClock;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn compare(left: &Path, right: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-clock"))
        .arg("compare")
        .args([left, right])
        .output()
        .unwrap()
}

#[test]
fn same_clock_can_have_conflicting_receipts_and_no_ancestry_is_assumed() {
    let dir = Fixture(std::env::temp_dir().join(format!(
        "simumonde-clock-compare-cli-{}",
        std::process::id()
    )));
    std::fs::create_dir(&dir.0).unwrap();
    let left = dir.0.join("left");
    let right = dir.0.join("right");
    let copy = dir.0.join("copy");
    let mut l = PersistentClock::create(&left, Config::default()).unwrap();
    l.advance("common-command-0001", 0.0).unwrap();
    PersistentClock::backup(&left, &right).unwrap();
    let same = compare(&left, &right);
    assert!(same.status.success());
    assert_eq!(
        String::from_utf8(same.stdout).unwrap().trim(),
        r#"{"scope":"published-clock-v2","exact_bytes":true,"same_clock_state":true,"left_ticks":0,"right_ticks":0,"matching_receipts":1,"conflicting_receipts":0,"left_only_receipts":0,"right_only_receipts":0}"#
    );

    let mut r = PersistentClock::open(&right).unwrap();
    l.advance("conflict-command-01", 0.0).unwrap();
    r.advance_paused("conflict-command-01", 750.0).unwrap();
    l.advance("left-only-command-1", 0.0).unwrap();
    r.advance("right-only-command-1", 0.0).unwrap();
    PersistentClock::backup(&right, &copy).unwrap();
    let original_l = std::fs::read(&left).unwrap();
    let original_r = std::fs::read(&right).unwrap();
    let different_history = compare(&left, &right);
    assert!(different_history.status.success());
    assert_eq!(
        String::from_utf8(different_history.stdout).unwrap().trim(),
        r#"{"scope":"published-clock-v2","exact_bytes":false,"same_clock_state":true,"left_ticks":0,"right_ticks":0,"matching_receipts":1,"conflicting_receipts":1,"left_only_receipts":1,"right_only_receipts":1}"#
    );

    let orphan = dir.0.join(".SimuMonde-stage-33-1");
    std::fs::write(&orphan, &original_r).unwrap();
    assert!(!compare(&left, &orphan).status.success());
    assert!(!compare(&orphan, &left).status.success());
    #[cfg(unix)]
    {
        let alias = dir.0.join("alias");
        std::os::unix::fs::symlink(&right, &alias).unwrap();
        assert!(!compare(&left, &alias).status.success());
    }
    let mut corrupt = original_r.clone();
    *corrupt.last_mut().unwrap() ^= 8;
    let invalid = dir.0.join("invalid");
    std::fs::write(&invalid, &corrupt).unwrap();
    assert!(!compare(&left, &invalid).status.success());
    assert_eq!(std::fs::read(&left).unwrap(), original_l);
    assert_eq!(std::fs::read(&right).unwrap(), original_r);
    assert_eq!(std::fs::read(&copy).unwrap(), original_r);
    assert_eq!(std::fs::read(&orphan).unwrap(), original_r);
    assert_eq!(std::fs::read(&invalid).unwrap(), corrupt);
}
