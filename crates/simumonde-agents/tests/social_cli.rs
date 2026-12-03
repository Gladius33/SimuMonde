#![cfg(all(
    feature = "navigation",
    feature = "behavior",
    feature = "social",
    not(any(feature = "economy", feature = "physiology"))
))]

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("simumonde-social-{}-{now}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn command(verb: &str, file: &Path, argument: Option<&str>) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-social"))
        .arg(verb)
        .arg(file)
        .args(argument)
        .output()
        .unwrap()
}

fn ok(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn assert_reference(output: &str, scenario: &str, tick: usize) {
    let source = include_str!("../../../fixtures/ordered-social-contact-v0.4.126.tsv");
    let row = source
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once('\t'))
        .filter(|(label, _)| *label == scenario)
        .nth(tick)
        .unwrap()
        .1;
    let reference: Vec<f64> = row.split('\t').map(|col| col.parse().unwrap()).collect();
    for (slot, line) in output.lines().skip(1).enumerate() {
        let actual: Vec<f64> = line.split('\t').map(|col| col.parse().unwrap()).collect();
        assert_eq!(&actual[..4], &reference[..4]);
        assert_eq!(actual[4], (slot + 1) as f64);
        assert!((0.0..=1600.0).contains(&actual[6]));
        let source = &reference[4 + slot * 6..4 + (slot + 1) * 6];
        // f32 is printed with the shortest round-tripping decimal.
        assert_eq!(actual[5] as f32, source[0] as f32);
        assert_eq!(actual[7] as f32, source[1] as f32);
        assert!((0.0..=1600.0).contains(&actual[8]));
        assert_eq!(&actual[9..], &source[2..]);
    }
    assert_eq!(output.lines().count(), 3);
}

#[test]
fn separate_processes_match_historical_order_and_continuous_checkpoint_bytes() {
    let tmp = Scratch::new();
    for mode in ["meeting", "absent"] {
        let path = tmp.0.join(format!("{mode}.bin"));
        let direct = tmp.0.join(format!("{mode}-direct.bin"));
        let start = ok(command("init", &path, Some(mode)));
        assert_reference(&start, mode, 0);
        assert_eq!(ok(command("init", &direct, Some(mode))), start);
        let first = ok(command("advance", &path, Some("1")));
        assert_reference(&first, mode, 1);
        let reopened = fs::read(&path).unwrap();
        assert_eq!(ok(command("status", &path, None)), first);
        assert_eq!(fs::read(&path).unwrap(), reopened);
        let last = ok(command("advance", &path, Some("5")));
        assert_reference(&last, mode, 6);
        assert_eq!(ok(command("advance", &direct, Some("6"))), last);
        assert_eq!(fs::read(&path).unwrap(), fs::read(&direct).unwrap());
    }
}

#[test]
fn invalid_command_or_damage_does_not_replace_the_checkpoint() {
    let tmp = Scratch::new();
    let path = tmp.0.join("state.bin");
    ok(command("init", &path, Some("meeting")));
    let original = fs::read(&path).unwrap();
    for (verb, arg) in [
        ("init", "absent"),
        ("advance", "0"),
        ("advance", "241"),
        ("advance", "-1"),
    ] {
        let output = command(verb, &path, Some(arg));
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    let mut damage = original;
    *damage.last_mut().unwrap() ^= 1;
    fs::write(&path, &damage).unwrap();
    assert!(!command("advance", &path, Some("1")).status.success());
    assert_eq!(fs::read(&path).unwrap(), damage);
}
