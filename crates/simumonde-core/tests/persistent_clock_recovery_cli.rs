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

#[test]
fn typed_verification_checks_receipt_contract_without_promoting_a_stage() {
    use simumonde_core::command_checkpoint::{CommandSession, load};

    let dir = std::env::temp_dir().join(format!(
        "simumonde-clock-typed-recovery-cli-{}",
        std::process::id()
    ));
    std::fs::create_dir(&dir).unwrap();
    let dest = dir.join("clock.chk");
    let other = dir.join("foreign.chk");
    let absent = dir.join("absent.chk");
    let stage = dir.join(".simumonde-stage-44-2");
    assert!(clock(&[Path::new("init"), &dest]).status.success());
    assert!(
        clock(&[
            Path::new("advance"),
            &dest,
            Path::new("typed-recovery-key-001"),
            Path::new("250")
        ])
        .status
        .success()
    );
    let committed = std::fs::read(&dest).unwrap();
    std::fs::write(&stage, &committed).unwrap();

    let check = |command: &str, path: &Path| {
        let out = clock(&[Path::new(command), path, &stage]);
        assert!(out.status.success(), "{:?}", out.stderr);
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    assert_eq!(
        check("recovery-verify", &dest),
        r#"{"scope":"typed-clock-v2-recovery","committed":"valid-clock-v2","staging":"valid-clock-v2","authority":"committed-path-only"}"#
    );
    assert_eq!(
        check("recovery-verify", &absent),
        r#"{"scope":"typed-clock-v2-recovery","committed":"missing","staging":"valid-clock-v2","authority":"committed-path-only"}"#
    );
    assert!(!absent.exists());

    // An ordinary native V2 envelope with genuine clock state but a non-clock
    // command digest. Structural validation must not mistake it for a clock receipt.
    let mut foreign = CommandSession::create(&other, load(&dest).unwrap().state).unwrap();
    foreign
        .submit("foreign-command-001", [42; 32], |_| {
            Ok::<_, ()>(1_u32.to_le_bytes().to_vec())
        })
        .unwrap();
    let foreign = std::fs::read(&other).unwrap();
    std::fs::write(&stage, &foreign).unwrap();
    assert_eq!(
        check("recovery-check", &dest),
        r#"{"scope":"checkpoint-envelope","committed":"valid-envelope","staging":"valid-envelope","authority":"committed-path-only"}"#
    );
    assert_eq!(
        check("recovery-verify", &dest),
        r#"{"scope":"typed-clock-v2-recovery","committed":"valid-clock-v2","staging":"incompatible-clock-v2","authority":"committed-path-only"}"#
    );
    assert_eq!(std::fs::read(&dest).unwrap(), committed);
    assert_eq!(std::fs::read(&stage).unwrap(), foreign);
    std::fs::remove_dir_all(dir).unwrap();
}
