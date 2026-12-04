#![cfg(all(
    feature = "navigation",
    feature = "behavior",
    feature = "social",
    not(any(feature = "economy", feature = "physiology"))
))]

use simumonde_agents::mobility::{MobilityWorld, Weather};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const PROJECTION: &str = concat!(
    "SM-SOCIAL-SEED-V01\n77\t7\t79152\t100\t100\n",
    "1\t130\t100\t150\t100\t1\n",
    "2\t154\t100\t154\t100\t0\n",
    "3\t184\t100\t200\t100\t1\n",
);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "simumonde-social-seed-three-{}-{nonce}",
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

fn cli(command: &str, path: &Path, argument: Option<&Path>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-social"));
    child.arg(command).arg(path);
    if let Some(argument) = argument {
        child.arg(argument);
    }
    child.output().unwrap()
}

fn run(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn observe(output: &str) -> impl Iterator<Item = Vec<f64>> + '_ {
    output.lines().skip(1).map(|row| {
        row.split('\t')
            .map(|value| value.parse().unwrap())
            .collect()
    })
}

#[test]
fn three_resident_v01_seed_keeps_a_real_pair_and_one_unpaired_resident() {
    // Measured with the SHA-pinned archived v1 reader, from just the
    // old resident columns of a three-resident synthetic world. Confirmed
    // archived default speed 1 separately; 8 is then selected for the two
    // historical observations to match the reduced native demo's fixed step.
    let reference = include_str!("../../../fixtures/household-v01-three-resident-v0.4.126.tsv");
    let scratch = Scratch::new();
    let source = scratch.0.join("old.txt");
    let checkpoint = scratch.0.join("seed.chk");
    fs::write(&source, PROJECTION).unwrap();
    let initial = run(cli("migrate-v01-social", &source, Some(&checkpoint)));
    let snapshot = fs::read(&checkpoint).unwrap();
    assert!(
        !cli("migrate-v01-social", &source, Some(&checkpoint))
            .status
            .success()
    );
    assert_eq!(fs::read(&checkpoint).unwrap(), snapshot);

    let world = MobilityWorld::open_independent_household_visit_file(&checkpoint).unwrap();
    let state = world.household_visit_checkpoint();
    assert_eq!(state.weather, Weather::Clear);
    assert!(!state.navigation.paused);
    assert_eq!(state.navigation.observer, [100.0; 2]);
    for (index, row) in state.navigation.agents.iter().enumerate() {
        assert_eq!(row.moving, index % 2 == 0);
        assert_eq!(row.last_update, 79_152.0);
        assert_eq!((row.route_count, row.route_cursor), (0, 0));
    }

    let mut expected = observe(reference);
    for step in 0..3 {
        let status = if step == 0 {
            initial.clone()
        } else {
            run(cli("advance", &checkpoint, Some(Path::new("1"))))
        };
        assert_eq!(run(cli("status", &checkpoint, None)), status);
        let homes = run(cli("homes", &checkpoint, None));
        let rows: Vec<_> = observe(&status).zip(observe(&homes)).collect();
        assert_eq!(rows.len(), 3);
        for (row, home) in rows {
            let wanted = expected.next().unwrap();
            assert_eq!(home[0], row[4]);
            assert_eq!(&row[..5], &wanted[..5], "phase {step}");
            assert_eq!(&row[9..], &wanted[9..13], "phase {step}");
            for (value, wanted) in row[5..9]
                .iter()
                .chain(&home[1..])
                .zip(wanted[5..9].iter().chain(&wanted[13..]))
            {
                assert_eq!(
                    (*value as f32).to_bits(),
                    (*wanted as f32).to_bits(),
                    "phase {step}"
                );
            }
        }
    }
    assert!(expected.next().is_none());
    assert_eq!(fs::read_to_string(&source).unwrap(), PROJECTION);
}
