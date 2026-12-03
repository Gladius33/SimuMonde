#![cfg(all(
    feature = "economy",
    feature = "navigation",
    feature = "behavior",
    feature = "social"
))]

use simumonde_agents::food_queue::regional_supply::PairedMarketFile;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::{
    ffi::OsStr,
    path::PathBuf,
    process::{Command, Output},
};

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-416-paired-cli-{}-{name}",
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

fn invoke(args: &[&OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-paired-market"))
        .args(args)
        .output()
        .unwrap()
}

fn successful(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn actual_operator_demo_matches_archive_prefix_then_pays_and_restarts_byte_identically() {
    let dir = Temp::new("demo");
    let split = dir.0.join("split");
    let direct = dir.0.join("continuous");
    let output = successful(invoke(&[OsStr::new("demo"), split.as_os_str()]));
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.len(), 6);

    // Independent historical observations for the closure/handoff prefix;
    // new booked claims are left untouched until after those retail frames.
    let reference = include_str!("../../../fixtures/paired-market-lifecycle-v0.4.126.tsv");
    for (line, historic) in [lines[1], lines[2], lines[4]]
        .into_iter()
        .zip(reference.lines().skip(1))
    {
        let stage: Vec<&str> = line.split('\t').collect();
        let historic: Vec<&str> = historic.split('\t').collect();
        assert_eq!(&stage[3..9], &historic[1..7]);
        let wallets: u64 = historic[7..11]
            .iter()
            .map(|value| value.parse::<u64>().unwrap())
            .sum();
        assert_eq!(stage[11].parse::<u64>().unwrap(), wallets);
        assert_eq!(
            stage[12].parse::<usize>().unwrap(),
            historic[15].split(',').count()
        );
    }
    assert_eq!(
        lines[2].split_once('\t').unwrap().1,
        lines[3].split_once('\t').unwrap().1
    );
    let economic = lines[5].split_once('\t').unwrap().1;
    assert_eq!(economic, "6\t29100\t1\t1\t0\t3\t0\t5\t3\t5\t77\t1\t1\t2\t0");

    let before = std::fs::read(&split).unwrap();
    let direct_trace = successful(invoke(&[
        OsStr::new("demo"),
        direct.as_os_str(),
        OsStr::new("--uninterrupted"),
    ]));
    assert!(
        !direct_trace
            .lines()
            .any(|line| line.starts_with("resumed\t"))
    );
    assert_eq!(std::fs::read(&direct).unwrap(), before);
    let inspected = successful(invoke(&[OsStr::new("inspect"), split.as_os_str()]));
    assert_eq!(
        inspected.lines().nth(1).unwrap(),
        format!("inspect\t{economic}")
    );
    assert_eq!(std::fs::read(&split).unwrap(), before);

    let checked = PairedMarketFile::open(&split).unwrap();
    let state = checked.snapshot();
    assert_eq!(state.payroll.wallets, [22, 20, 18, 17]);
    assert!(state.payroll.claims.is_empty());
    assert_eq!(
        state
            .payroll
            .accounts
            .iter()
            .map(|debtor| debtor.account.wages_paid)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    assert_eq!(
        checked
            .customers()
            .unwrap()
            .waiting()
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [0]
    );

    let second = invoke(&[OsStr::new("demo"), split.as_os_str()]);
    assert!(!second.status.success());
    assert!(second.stdout.is_empty());
    assert_eq!(std::fs::read(&split).unwrap(), before);
}

#[test]
fn inspector_refuses_foreign_and_unpublished_records_and_does_not_change_them() {
    let dir = Temp::new("invalid");
    let foreign = dir.0.join("foreign");
    std::fs::write(&foreign, b"not remotely an economy").unwrap();
    for command in ["inspect", "demo"] {
        let output = invoke(&[OsStr::new(command), foreign.as_os_str()]);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(std::fs::read(&foreign).unwrap(), b"not remotely an economy");
    }
    let source = dir.0.join("valid");
    successful(invoke(&[OsStr::new("demo"), source.as_os_str()]));
    let body = command_checkpoint::load(&source).unwrap().state;
    let orphan = dir.0.join(".SimuMonde-stage-abandoned");
    command_checkpoint::save(&orphan, &body, &CommandReceipts::default()).unwrap();
    let bytes = std::fs::read(&orphan).unwrap();
    assert!(
        !invoke(&[OsStr::new("inspect"), orphan.as_os_str()])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&orphan).unwrap(), bytes);
}
