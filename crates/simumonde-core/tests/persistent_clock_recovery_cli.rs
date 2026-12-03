use std::path::Path;
use std::process::{Command, Output};

fn clock(args: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-clock"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn explicit_stage_is_never_an_alternate_committed_checkpoint() {
    let dir = std::env::temp_dir().join(format!(
        "simumonde-clock-recovery-cli-{}",
        std::process::id()
    ));
    std::fs::create_dir(&dir).unwrap();
    let dest = dir.join("clock.chk");
    let stage = dir.join(".simumonde-stage-44-1");
    assert!(clock(&[Path::new("init"), &dest]).status.success());
    let advance = [
        Path::new("advance"),
        &dest,
        Path::new("recovery-test-key-001"),
        Path::new("250"),
    ];
    let applied = clock(&advance);
    assert!(applied.status.success());
    assert!(String::from_utf8_lossy(&applied.stdout).contains(r#""outcome":"applied""#));
    let committed = std::fs::read(&dest).unwrap();
    let truncated = b"SMCMIT02\x09\x00";
    std::fs::write(&stage, truncated).unwrap();
    let inspect = Path::new("recovery-check");
    let first = clock(&[inspect, &dest, &stage]);
    assert!(first.status.success());
    assert_eq!(
        String::from_utf8(first.stdout).unwrap().trim(),
        r#"{"scope":"checkpoint-envelope","committed":"valid-envelope","staging":"invalid-envelope","authority":"committed-path-only"}"#
    );
    assert!(clock(&[Path::new("status"), &dest]).status.success());
    let replayed = clock(&advance);
    assert!(replayed.status.success());
    assert!(String::from_utf8_lossy(&replayed.stdout).contains(r#""outcome":"replayed""#));

    assert_eq!(std::fs::read(&dest).unwrap(), committed);
    assert_eq!(std::fs::read(&stage).unwrap(), truncated);
    assert!(!clock(&[inspect, &stage, &stage]).status.success());

    // Even bytes from a valid clock cannot become a committed target.
    std::fs::write(&stage, &committed).unwrap();
    let absent = dir.join("absent.chk");
    let missing = clock(&[inspect, &absent, &stage]);
    assert!(missing.status.success());
    assert_eq!(
        String::from_utf8(missing.stdout).unwrap().trim(),
        r#"{"scope":"checkpoint-envelope","committed":"missing","staging":"valid-envelope","authority":"committed-path-only"}"#
    );
    assert!(!clock(&[Path::new("status"), &absent]).status.success());
    assert!(!absent.exists());
    assert_eq!(std::fs::read(&stage).unwrap(), committed);
    std::fs::remove_dir_all(dir).unwrap();
}
