#![cfg(all(
    feature = "navigation",
    feature = "behavior",
    feature = "social",
    not(any(feature = "economy", feature = "physiology"))
))]

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const REFERENCE: &str = include_str!("../../../fixtures/household-v01-twenty-five-v0.4.126.tsv");

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "simumonde-social-seed-25-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(command: &str, path: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_simumonde-social"))
        .arg(command)
        .arg(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{command}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn rows(output: &str) -> Vec<Vec<&str>> {
    output
        .lines()
        .skip(1)
        .map(|line| line.split('\t').collect())
        .collect()
}

#[test]
fn archived_v1_twenty_five_defaults_and_real_one_x_clock_survive_native_reopen() {
    // Sanitized observations from the SHA-verified archived v0.4.126
    // v1 reader, seed 91. Initialized from classic resident columns only,
    // with an explicit stationary projection. The archived 1× is its own
    // default, not manually set before the one half-second step.
    let reference = rows(REFERENCE);
    assert_eq!(reference.len(), 26);
    let initial = &reference[..25];
    let archived_next = &reference[25];
    assert!(reference.iter().all(|row| row[2] == "1"));

    let temp = Scratch::new();
    let source = temp.0.join("old.txt");
    let checkpoint = temp.0.join("native.chk");
    let mut projection = String::from("SM-SOCIAL-SEED-V01\n91\t7\t79152\t100\t100\n");
    for i in 0..25 {
        let x = 100 + i * 4;
        writeln!(projection, "{}\t{x}\t100\t{x}\t100\t0", i + 1).unwrap();
    }
    fs::write(&source, &projection).unwrap();
    let migrated = run(
        "migrate-v01-social",
        &source,
        &[checkpoint.to_str().unwrap()],
    );
    assert_eq!(run("status", &checkpoint, &[]), migrated);
    let status_rows = rows(&migrated);
    let homes_text = run("homes", &checkpoint, &[]);
    let home_rows = rows(&homes_text);
    assert_eq!(status_rows.len(), 25);
    assert_eq!(home_rows.len(), 25);
    for ((status, home), archived) in status_rows.iter().zip(&home_rows).zip(initial) {
        for (native_field, archived_field) in [
            (0, 0),
            (1, 1),
            (2, 5),
            (3, 3),
            (4, 4),
            (9, 6),
            (10, 7),
            (11, 8),
            (12, 9),
        ] {
            assert_eq!(status[native_field], archived[archived_field]);
        }
        assert_eq!(home[0], archived[4]);
        for (native, old_bits) in home[1..].iter().zip(&archived[10..]) {
            let actual: f32 = native.parse().unwrap();
            assert!(actual.is_finite());
            assert_eq!(actual.to_bits(), old_bits.parse::<u32>().unwrap());
        }
    }
    assert!(status_rows[..24].iter().all(|row| row[2] == "60"));
    assert_eq!(status_rows[24][2], "-1");

    // Compare the actual next clock, not the archived World decision loop.
    let moved = run("advance-at-rate", &checkpoint, &["1", "1"]);
    assert_eq!(run("status", &checkpoint, &[]), moved);
    let moved = rows(&moved);
    assert_eq!(moved.len(), 25);
    assert!(moved.iter().all(|row| row[..2] == archived_next[..2]));
    assert_eq!(moved[24][2], "-1");
    assert_eq!(fs::read_to_string(&source).unwrap(), projection);
}
