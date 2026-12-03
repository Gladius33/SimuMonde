#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_simumonde-regional-fiscal");

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-regional-cli-{}-{name}",
            std::process::id()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn command(action: &str, paths: &[&Path], at: Option<&str>) -> Output {
    let mut child = Command::new(BIN);
    child.arg(action).args(paths.iter().map(|p| p.as_os_str()));
    if let Some(value) = at {
        child.arg(OsStr::new(value));
    }
    child.output().unwrap()
}

fn ok(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn bad(output: Output) {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}

#[test]
fn process_restarts_and_split_match_direct_checkpoint_bytes() {
    let tmp = Temp::new("reopen");
    let (a, b, split, clone) = (
        tmp.0.join("a"),
        tmp.0.join("b"),
        tmp.0.join("split"),
        tmp.0.join("clone"),
    );
    assert!(ok(command("init", &[&a], None)).contains("\"last_period\":86100"));
    ok(command("init", &[&b], None));
    assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());

    let original = std::fs::read(&a).unwrap();
    let status = ok(command("status", &[&a], None));
    assert_eq!(status, ok(command("status", &[&a], None)));
    assert!(status.contains("\"spent\":[120,120]"));
    assert_eq!(std::fs::read(&a).unwrap(), original);
    assert!(ok(command("advance", &[&a], Some("86399"))).contains("\"outcome\":\"observed\""));
    let subperiod = std::fs::read(&a).unwrap();
    assert_ne!(subperiod, original);

    let result = ok(command("split", &[&a, &split], Some("86400")));
    for token in [
        "\"outcome\":\"committed\"",
        "\"last_period\":86400",
        "\"spent\":[4,5]",
        "\"treasury\":123",
        "\"tax_revenue\":2",
        "\"public_sequence\":6",
        "\"clinic_cash\":5",
        "\"farm\":[10,0]",
        "\"market\":[184,10]",
        "\"wallets\":[65535,104]",
        "\"claims\":[0,5,9]",
        "\"wages_paid\":[4,0,4]",
        "\"latest_public\":{\"period\":86400,\"funded\":9,\"levy\":2}",
    ] {
        assert!(result.contains(token), "missing {token} in {result}");
    }
    ok(command("advance", &[&b], Some("86400")));
    assert_eq!(std::fs::read(&a).unwrap(), subperiod);
    let committed = std::fs::read(&b).unwrap();
    assert_eq!(std::fs::read(&split).unwrap(), committed);
    ok(command("advance", &[&split], Some("86400")));
    assert_eq!(std::fs::read(&split).unwrap(), committed);
    ok(command("split", &[&split, &clone], Some("86400")));
    assert_eq!(std::fs::read(&clone).unwrap(), committed);
    let next = ok(command("advance", &[&split], Some("86700")));
    assert!(next.contains("\"public_sequence\":6"));
    assert!(next.contains("\"clinic_cash\":5"));
}

#[test]
fn unsupported_file_invalid_time_and_existing_outputs_are_not_modified() {
    let tmp = Temp::new("invalid");
    let wrong = tmp.0.join("wrong");
    let dst = tmp.0.join("existing");
    let none = tmp.0.join("never-created");
    command_checkpoint::save(&wrong, b"wrong-family", &CommandReceipts::default()).unwrap();
    std::fs::write(&dst, b"user data").unwrap();
    let before = std::fs::read(&wrong).unwrap();
    bad(command("status", &[&wrong], None));
    bad(command("advance", &[&wrong], Some("86400")));
    bad(command("split", &[&wrong, &none], Some("86400")));
    bad(command("init", &[&dst], None));
    assert!(!none.exists());
    assert_eq!(std::fs::read(&wrong).unwrap(), before);
    assert_eq!(std::fs::read(&dst).unwrap(), b"user data");

    ok(command("init", &[&none], None));
    let bytes = std::fs::read(&none).unwrap();
    bad(command("split", &[&none, &dst], Some("86400")));
    bad(command("split", &[&none, &none], Some("86400")));
    for input in ["86400.0", "0864x", "86700", "86099", "9007199254740992"] {
        bad(command("advance", &[&none], Some(input)));
    }
    assert_eq!(std::fs::read(&none).unwrap(), bytes);
    assert_eq!(std::fs::read(&dst).unwrap(), b"user data");
    assert_eq!(std::fs::read_dir(&tmp.0).unwrap().count(), 3); // no staging debris
}
