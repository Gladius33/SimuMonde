#![cfg(all(
    feature = "navigation",
    feature = "behavior",
    feature = "social",
    not(any(feature = "economy", feature = "physiology"))
))]

use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self::reserve(now).expect("reserve a dedicated social CLI test directory")
    }

    fn reserve(timestamp: u128) -> io::Result<Self> {
        let temp = std::env::temp_dir();
        for _ in 0..128 {
            let sequence = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
            let path = temp.join(format!(
                "simumonde-social-{}-{timestamp}-{sequence}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "could not reserve an unused social CLI test directory",
        ))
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

#[test]
fn parallel_test_scratch_reservations_cannot_share_a_path_at_the_same_clock_tick() {
    use std::{collections::BTreeSet, sync::Barrier, thread};

    let barrier = Barrier::new(8);
    let hold = thread::scope(|scope| {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    Scratch::reserve(0).expect("exclusive directory with a repeated clock value")
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    let paths = hold
        .iter()
        .map(|scratch| &scratch.0)
        .collect::<BTreeSet<_>>();
    assert_eq!(paths.len(), hold.len());
    assert!(paths.iter().all(|path| path.is_dir()));
}

fn edit(file: &Path, id: &str, expected: &str, delta: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-social"))
        .arg("adjust-bond")
        .arg(file)
        .args([id, expected, delta])
        .output()
        .unwrap()
}

fn observed(output: &str) -> Vec<Vec<f64>> {
    output
        .lines()
        .skip(1)
        .map(|line| line.split('\t').map(|col| col.parse().unwrap()).collect())
        .collect()
}

#[test]
fn explicit_bond_edit_survives_new_process_and_selects_archived_destination() {
    let source = include_str!("../../../fixtures/household-cli-bond-edit-v0.4.126.tsv");
    let tmp = Scratch::new();
    for (delta, branch) in [
        ("0", "control"),
        ("+1", "visit"),
        ("-1", "weaker"),
        ("100", "max"),
        ("-100", "min"),
    ] {
        let path = tmp.0.join(format!("{branch}.bin"));
        let start = ok(command("init", &path, Some("absent")));
        let original = fs::read(&path).unwrap();
        let edited = ok(edit(&path, "2", "74", delta));
        let edited_bytes = fs::read(&path).unwrap();
        if delta == "0" {
            assert_eq!(edited_bytes, original);
        } else {
            assert_ne!(edited_bytes, original);
        }
        let start_rows = observed(&start);
        for (now, before) in observed(&edited).iter().zip(&start_rows) {
            assert_eq!(&now[..2], &before[..2]);
            assert_eq!(&now[3..], &before[3..]);
        }
        assert_eq!(ok(command("status", &path, None)), edited);
        assert_eq!(fs::read(&path).unwrap(), edited_bytes);
        let advanced = ok(command("advance", &path, Some("1")));
        for (phase, output) in [("edited", edited), ("advanced", advanced)] {
            let raw = source
                .lines()
                .find_map(|line| {
                    let (key, rest) = line.split_once('\t')?;
                    let (stage, numeric) = rest.split_once('\t')?;
                    (key == branch && stage == phase).then_some(numeric)
                })
                .unwrap();
            let expected: Vec<f64> = raw.split('\t').map(|col| col.parse().unwrap()).collect();
            let rows = observed(&output);
            assert_eq!(rows.len(), 2);
            let actual = &rows[1];
            assert_eq!(&actual[..2], &expected[..2]);
            assert_eq!(rows[0][2], expected[2]);
            assert_eq!(actual[2], expected[3]);
            assert_eq!(actual[3], expected[4]);
            for i in 0..4 {
                assert_eq!(
                    actual[5 + i] as f32,
                    expected[5 + i] as f32,
                    "{branch} {phase} column {i}"
                );
            }
            assert_eq!(actual[9], expected[9]);
            assert_eq!(actual[12], expected[10]);
        }
    }
}

#[test]
fn bond_edit_rejects_stale_unknown_or_malformed_requests_without_a_write() {
    let tmp = Scratch::new();
    let path = tmp.0.join("state.bin");
    ok(command("init", &path, Some("absent")));
    ok(edit(&path, "1", "74", "1"));
    let edited = fs::read(&path).unwrap();
    for (id, expected, delta) in [
        ("1", "74", "1"),
        ("3", "75", "1"),
        ("0", "75", "1"),
        ("1", "101", "1"),
        ("1", "75", "101"),
        ("2", "75", "1.5"),
    ] {
        let failed = edit(&path, id, expected, delta);
        assert!(!failed.status.success());
        assert!(failed.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), edited);
    }
    let extra = Command::new(env!("CARGO_BIN_EXE_simumonde-social"))
        .arg("adjust-bond")
        .arg(&path)
        .args(["2", "75", "20", "extra"])
        .output()
        .unwrap();
    assert!(!extra.status.success());
    assert_eq!(fs::read(&path).unwrap(), edited);
    let clamped = ok(edit(&path, "1", "75", "100"));
    let before = fs::read(&path).unwrap();
    assert_eq!(ok(edit(&path, "2", "100", "1")), clamped);
    assert_eq!(fs::read(&path).unwrap(), before);
    let mut bad = before;
    *bad.last_mut().unwrap() ^= 1;
    fs::write(&path, &bad).unwrap();
    assert!(!edit(&path, "1", "100", "-1").status.success());
    assert_eq!(fs::read(&path).unwrap(), bad);
}

fn set_home(file: &Path, id: &str, x: &str, y: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-social"))
        .arg("set-home")
        .arg(file)
        .args([id, x, y])
        .output()
        .unwrap()
}

#[test]
fn saved_residence_changes_the_next_visit_but_not_an_in_flight_trip() {
    let source = include_str!("../../../fixtures/household-residence-v0.4.126.tsv");
    let tmp = Scratch::new();
    for mode in ["unmoved", "before", "midtrip"] {
        let path = tmp.0.join(format!("{mode}.bin"));
        ok(command("init", &path, Some("meeting")));
        for tick in 0..3 {
            if (mode == "before" && tick == 0) || (mode == "midtrip" && tick == 1) {
                let before = ok(command("status", &path, None));
                assert_eq!(
                    ok(set_home(&path, "1", "180", "120")),
                    "id\thome_x\thome_y\n1\t180\t120\n2\t130\t100\n"
                );
                assert_eq!(ok(command("status", &path, None)), before);
            }
            let raw = source
                .lines()
                .filter_map(|line| line.split_once('\t'))
                .filter(|(branch, _)| *branch == mode)
                .nth(tick)
                .unwrap()
                .1;
            let expected: Vec<f64> = raw.split('\t').map(|col| col.parse().unwrap()).collect();
            let saved = fs::read(&path).unwrap();
            let homes = observed(&ok(command("homes", &path, None)));
            assert_eq!(homes[0], [1.0, expected[4], expected[5]]);
            assert_eq!(homes[1], [2.0, 130.0, 100.0]);
            let rows = observed(&ok(command("status", &path, None)));
            let actual = &rows[1];
            assert_eq!(&actual[..4], &expected[..4]);
            for i in 0..4 {
                assert_eq!(
                    actual[5 + i] as f32,
                    expected[6 + i] as f32,
                    "{mode} {tick} column {i}"
                );
            }
            assert_eq!(actual[9], expected[10]);
            assert_eq!(actual[12], expected[11]);
            assert_eq!(fs::read(&path).unwrap(), saved);
            if tick < 2 {
                ok(command("advance", &path, Some("1")));
            }
        }
    }
}

#[test]
fn residence_rejects_bad_identity_or_coordinates_without_publishing() {
    let tmp = Scratch::new();
    let path = tmp.0.join("residence.bin");
    ok(command("init", &path, Some("meeting")));
    let original = fs::read(&path).unwrap();
    for (id, x, y) in [
        ("0", "180", "120"),
        ("3", "180", "120"),
        ("1", "NaN", "120"),
        ("1", "180", "inf"),
        ("1", "-0.01", "0"),
        ("1", "2400.00001", "120"),
        ("1", "0", "1600.00001"),
    ] {
        let failed = set_home(&path, id, x, y);
        assert!(!failed.status.success());
        assert!(failed.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    ok(set_home(&path, "1", "100", "100"));
    assert_eq!(fs::read(&path).unwrap(), original);
    let mut damage = original;
    *damage.last_mut().unwrap() ^= 1;
    fs::write(&path, &damage).unwrap();
    assert!(!set_home(&path, "1", "180", "120").status.success());
    assert_eq!(fs::read(&path).unwrap(), damage);
}

#[test]
fn explicit_visit_publishes_actual_park_or_partner_route_then_resumes() {
    let source = include_str!("../../../fixtures/household-visit-request-v0.4.126.tsv");
    let tmp = Scratch::new();
    for bond in ["74", "75"] {
        let path = tmp.0.join(format!("{bond}.bin"));
        ok(command("init", &path, Some("absent")));
        if bond == "75" {
            ok(edit(&path, "2", "74", "1"));
        }
        let original = fs::read(&path).unwrap();
        for bad in ["0", "1", "3", "no-id"] {
            let failure = command("request-visit", &path, Some(bad));
            assert!(!failure.status.success());
            assert!(failure.stdout.is_empty());
            assert_eq!(fs::read(&path).unwrap(), original);
        }
        let first = ok(command("request-visit", &path, Some("2")));
        let filed = fs::read(&path).unwrap();
        assert_ne!(filed, original);
        assert_eq!(ok(command("status", &path, None)), first);
        assert!(!command("request-visit", &path, Some("2")).status.success());
        assert_eq!(fs::read(&path).unwrap(), filed);
        for (tick, raw) in source
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .filter_map(|(start, data)| (start == bond).then_some(data))
            .enumerate()
        {
            let expected: Vec<f64> = raw.split('\t').map(|col| col.parse().unwrap()).collect();
            let output = if tick == 0 {
                first.clone()
            } else {
                let result = ok(command("advance", &path, Some("1")));
                assert_eq!(ok(command("status", &path, None)), result);
                result
            };
            let rows = observed(&output);
            let actual = &rows[1];
            assert_eq!(&actual[..4], &expected[..4]);
            for i in 0..4 {
                assert_eq!(actual[5 + i] as f32, expected[4 + i] as f32);
            }
            assert_eq!(&actual[9..11], &expected[8..10]);
            assert_eq!(actual[12], expected[10]);
        }
    }
}

#[test]
fn paused_sated_or_travelling_resident_cannot_publish_a_visit_request() {
    use simumonde_agents::{mobility::MobilityWorld, road::RoadNetwork};
    let temp = Scratch::new();
    let path = temp.0.join("state.bin");
    ok(command("init", &path, Some("absent")));
    let original = fs::read(&path).unwrap();
    let mut world = MobilityWorld::new(2, 1, RoadNetwork::default(), &[]).unwrap();
    for condition in ["paused", "sated", "travelling", "night"] {
        fs::write(&path, &original).unwrap();
        world.recover_household_visit_file(&path).unwrap();
        let mut saved = world.household_visit_checkpoint();
        match condition {
            "paused" => saved.navigation.paused = true,
            "sated" => saved.visits[1].social = 43,
            "travelling" => saved.navigation.agents[1].goal = [200.0, 100.0],
            "night" => {
                saved.captured_time = 22.0 * 3600.0;
                saved.navigation.time = saved.captured_time;
            }
            _ => unreachable!(),
        }
        world.restore_household_visit_checkpoint(&saved).unwrap();
        world.save_household_visit_file(&path).unwrap();
        let rejected = fs::read(&path).unwrap();
        let output = command("request-visit", &path, Some("2"));
        assert!(!output.status.success(), "{condition}");
        assert!(output.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), rejected);
    }
    fs::write(&path, original).unwrap();
    ok(command("request-visit", &path, Some("2")));
}

#[test]
fn four_resident_profile_preserves_two_real_contact_histories_and_pair_specific_edit() {
    let source = include_str!("../../../fixtures/independent-two-households-v0.4.126.tsv");
    let temp = Scratch::new();
    for mode in ["unmodified", "second-edited"] {
        let path = temp.0.join(format!("{mode}.bin"));
        let direct = temp.0.join(format!("{mode}-direct.bin"));
        let initial = ok(command("init", &path, Some("four")));
        assert_eq!(ok(command("init", &direct, Some("four"))), initial);
        let mut output = initial.clone();
        if mode == "second-edited" {
            output = ok(edit(&path, "4", "74", "1"));
            assert_eq!(ok(edit(&direct, "4", "74", "1")), output);
            let before = observed(&initial);
            let after = observed(&output);
            assert_eq!(before[..2], after[..2]);
            assert_eq!([after[2][2], after[3][2]], [75.0; 2]);
            let edited = fs::read(&path).unwrap();
            assert!(!edit(&path, "3", "74", "1").status.success());
            assert_eq!(fs::read(&path).unwrap(), edited);
        }
        let mut rows = source.lines().skip(1).filter_map(|line| {
            let (branch, rest) = line.split_once('\t')?;
            (branch == mode).then_some(rest)
        });
        for ticks in [None, Some("1"), Some("5"), Some("4")] {
            if let Some(ticks) = ticks {
                output = ok(command("advance", &path, Some(ticks)));
            }
            let saved = fs::read(&path).unwrap();
            assert_eq!(ok(command("status", &path, None)), output);
            assert_eq!(fs::read(&path).unwrap(), saved);
            let actual = observed(&output);
            assert_eq!(actual.len(), 4);
            for row in actual {
                let expected: Vec<f64> = rows
                    .next()
                    .unwrap()
                    .split('\t')
                    .map(|col| col.parse().unwrap())
                    .collect();
                assert_eq!(&row[..5], &expected[..5], "{mode} {ticks:?}");
                for i in 5..9 {
                    assert_eq!(
                        row[i] as f32, expected[i] as f32,
                        "{mode} {ticks:?}, col {i}"
                    );
                }
                assert_eq!(&row[9..], &expected[9..], "{mode} {ticks:?}");
            }
        }
        assert!(rows.next().is_none());
        assert_eq!(ok(command("advance", &direct, Some("10"))), output);
        assert_eq!(fs::read(path).unwrap(), fs::read(direct).unwrap());
    }
}

#[test]
fn independent_social_commands_never_rewrite_a_valid_unsupported_population() {
    use simumonde_agents::{mobility::MobilityWorld, road::RoadNetwork};
    let temp = Scratch::new();
    let path = temp.0.join("over-limit.bin");
    MobilityWorld::new(33, 1, RoadNetwork::default(), &[])
        .unwrap()
        .create_household_visit_file(&path)
        .unwrap();
    let saved = fs::read(&path).unwrap();
    for output in [
        command("status", &path, None),
        command("advance", &path, Some("1")),
        edit(&path, "1", "60", "1"),
    ] {
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), saved);
    }
}

fn scoped_advance(file: &Path, ticks: &str, ids: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-social"))
        .arg("advance")
        .arg(file)
        .args([ticks, ids])
        .output()
        .unwrap()
}

#[test]
fn nightfall_prioritizes_home_only_when_enrolled_and_due_then_restarts() {
    let source = include_str!("../../../fixtures/household-nightfall-v0.4.126.tsv");
    let temp = Scratch::new();
    for mode in ["all", "selective"] {
        let path = temp.0.join(format!("{mode}.bin"));
        ok(command("init", &path, Some("nightfall")));
        let mut rows = source.lines().skip(1).filter_map(|line| {
            let (branch, rest) = line.split_once('\t')?;
            (branch == mode).then_some(rest)
        });
        for k in 0..3 {
            let output = if k == 0 && mode == "selective" {
                ok(scoped_advance(&path, "1", "4,3,1"))
            } else {
                ok(command("advance", &path, Some("1")))
            };
            let saved = fs::read(&path).unwrap();
            assert_eq!(ok(command("status", &path, None)), output);
            assert_eq!(fs::read(&path).unwrap(), saved);
            let actual = observed(&output);
            assert_eq!(actual.len(), 4);
            for row in actual {
                let expected: Vec<f64> = rows
                    .next()
                    .unwrap()
                    .split('\t')
                    .map(|col| col.parse().unwrap())
                    .collect();
                assert_eq!(row, expected, "{mode} {k}");
            }
        }
        assert!(rows.next().is_none());
    }
}

#[test]
fn malformed_or_wrong_population_schedule_is_rejected_before_publication() {
    let temp = Scratch::new();
    for preset in ["nightfall", "meeting"] {
        let path = temp.0.join(format!("{preset}.bin"));
        ok(command("init", &path, Some(preset)));
        let saved = fs::read(&path).unwrap();
        let out_of_range = if preset == "meeting" { "4" } else { "5" };
        for names in ["", "1,", ",1", "1, 2", "1,1", "0", "1,a", out_of_range] {
            let bad = scoped_advance(&path, "1", names);
            assert!(!bad.status.success(), "{preset} {names}");
            assert!(bad.stdout.is_empty());
            assert_eq!(fs::read(&path).unwrap(), saved);
        }
        ok(scoped_advance(&path, "1", "1"));
    }
}

fn migrate(source: &Path, destination: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-social"))
        .arg("migrate-v01-social")
        .arg(source)
        .arg(destination)
        .output()
        .unwrap()
}

const TWO_OLD_ROWS: &str = "1\t130\t100\t150\t100\t1\n2\t154\t100\t154\t100\t0\n";
const TWO_OLD_HEADER: &str = "SM-SOCIAL-SEED-V01\n91\t7\t79152\t100\t100\n";

#[test]
fn legacy_social_seed_migrates_archived_defaults_then_makes_real_native_decisions() {
    use simumonde_agents::mobility::{MobilityWorld, Weather};
    let fixture = include_str!("../../../fixtures/household-v01-seed-migration-v0.4.126.tsv");
    let temp = Scratch::new();
    for (count, seed) in [("2", 91), ("4", 77)] {
        let source = temp.0.join(format!("{count}.txt"));
        let dest = temp.0.join(format!("{count}.bin"));
        let mut projection =
            format!("SM-SOCIAL-SEED-V01\n{seed}\t7\t79152\t100\t100\n{TWO_OLD_ROWS}");
        if count == "4" {
            projection.push_str("3\t184\t100\t200\t100\t1\n4\t212\t100\t212\t100\t0\n");
        }
        fs::write(&source, &projection).unwrap();
        let initial = ok(migrate(&source, &dest));
        let initial_saved = fs::read(&dest).unwrap();
        assert_eq!(fs::read_to_string(&source).unwrap(), projection);
        assert!(!migrate(&source, &dest).status.success());
        assert_eq!(fs::read(&dest).unwrap(), initial_saved);
        let world = MobilityWorld::open_independent_household_visit_file(&dest).unwrap();
        let saved = world.household_visit_checkpoint();
        assert_eq!(saved.weather, Weather::Clear);
        assert!(!saved.navigation.paused);
        assert_eq!(saved.navigation.observer, [100.0; 2]);
        for (index, row) in saved.navigation.agents.iter().enumerate() {
            assert_eq!(row.moving, index % 2 == 0);
            assert_eq!(row.last_update, 79_152.0);
            assert_eq!((row.route_count, row.route_cursor), (0, 0));
        }

        let mut rows = fixture.lines().skip(1).filter_map(|line| {
            let (n, data) = line.split_once('\t')?;
            (n == count).then_some(data)
        });
        for k in 0..3 {
            let output = if k == 0 {
                initial.clone()
            } else {
                ok(command("advance", &dest, Some("1")))
            };
            assert_eq!(ok(command("status", &dest, None)), output);
            let homes = observed(&ok(command("homes", &dest, None)));
            let actual = observed(&output);
            assert_eq!(actual.len(), count.parse::<usize>().unwrap());
            for (row, home) in actual.into_iter().zip(homes) {
                let expected: Vec<f64> = rows
                    .next()
                    .unwrap()
                    .split('\t')
                    .map(|col| col.parse().unwrap())
                    .collect();
                assert_eq!(&row[..5], &expected[..5], "{count} {k}");
                assert_eq!(&row[9..], &expected[9..13], "{count} {k}");
                for (value, wanted) in row[5..9]
                    .iter()
                    .chain(&home[1..])
                    .zip(expected[5..9].iter().chain(&expected[13..]))
                {
                    assert_eq!(*value as f32, *wanted as f32, "{count} {k}");
                }
            }
        }
        assert!(rows.next().is_none());
    }
}

#[test]
fn legacy_social_projection_rejects_whole_saves_incompatible_values_and_alias_output() {
    let temp = Scratch::new();
    let source = temp.0.join("old.txt");
    let output = temp.0.join("new.bin");
    let valid = format!("{TWO_OLD_HEADER}{TWO_OLD_ROWS}");
    for data in [
        "{\"v\":1,\"capacity\":2}".into(),
        valid.replace("2\t154", "1\t154"),
        valid.replace("2\t154", "3\t154"),
        valid.replace("130", "NaN"),
        valid.replace("130", "2400.00001"),
        valid.replace("91\t7", "0\t7"),
        valid.replace("91\t7", "91\t9007199254740992"),
        valid.replace("91\t7", "91\t7\textra"),
        format!("{valid}\n"),
        format!("{valid}householdTrust\t61\n"),
        "x".repeat(2049),
    ] {
        fs::write(&source, &data).unwrap();
        let failed = migrate(&source, &output);
        assert!(!failed.status.success(), "accepted invalid projection");
        assert!(failed.stdout.is_empty());
        assert!(!output.exists());
        assert_eq!(fs::read_to_string(&source).unwrap(), data);
    }
    fs::write(&source, &valid).unwrap();
    assert!(!migrate(&source, &source).status.success());
    assert_eq!(fs::read_to_string(&source).unwrap(), valid);
    ok(migrate(&source, &output));
}

#[test]
fn unmatched_last_resident_takes_real_park_trip_and_preserves_pair_across_processes() {
    use simumonde_agents::mobility::MobilityWorld;
    let fixture = include_str!("../../../fixtures/household-singleton-v0.4.126.tsv");
    let temp = Scratch::new();
    for mode in ["ordinary", "requested"] {
        let path = temp.0.join(format!("{mode}.bin"));
        let direct = temp.0.join(format!("{mode}-direct.bin"));
        let mut output = ok(command("init", &path, Some("singleton")));
        assert_eq!(ok(command("init", &direct, Some("singleton"))), output);
        let fresh = fs::read(&path).unwrap();
        let rejected = edit(&path, "3", "60", "40");
        assert!(!rejected.status.success());
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("no household partner"));
        assert_eq!(fs::read(&path).unwrap(), fresh);
        assert!(!edit(&path, "4", "74", "1").status.success());
        assert_eq!(fs::read(&path).unwrap(), fresh);
        if mode == "requested" {
            output = ok(command("request-visit", &path, Some("3")));
            assert_eq!(ok(command("request-visit", &direct, Some("3"))), output);
        }
        let mut rows = fixture.lines().skip(1).filter_map(|line| {
            let (branch, values) = line.split_once('\t')?;
            (branch == mode).then_some(values)
        });
        for ticks in [None, Some("1"), Some("5")] {
            if let Some(ticks) = ticks {
                output = ok(command("advance", &path, Some(ticks)));
            }
            let saved = fs::read(&path).unwrap();
            assert_eq!(ok(command("status", &path, None)), output);
            assert_eq!(fs::read(&path).unwrap(), saved);
            let world = MobilityWorld::open_independent_household_visit_file(&path).unwrap();
            let population = world.mobility().population();
            assert_eq!(population.agent_ids(), [1, 2, 3]);
            assert_eq!(population.household_partner(0), Some(1));
            assert_eq!(population.household_partner(1), Some(0));
            assert_eq!(population.household_partner(2), None);
            assert_eq!(population.household_bond(2), None);
            let actual = observed(&output);
            assert_eq!(actual.len(), 3);
            for row in actual {
                let expected: Vec<f64> = rows
                    .next()
                    .unwrap()
                    .split('\t')
                    .map(|col| col.parse().unwrap())
                    .collect();
                assert_eq!(&row[..5], &expected[..5], "{mode} {ticks:?}");
                for i in 5..9 {
                    assert_eq!(
                        row[i] as f32, expected[i] as f32,
                        "{mode} {ticks:?}, col {i}"
                    );
                }
                assert_eq!(&row[9..], &expected[9..], "{mode} {ticks:?}");
            }
        }
        assert!(rows.next().is_none());
        assert_eq!(ok(command("advance", &direct, Some("6"))), output);
        assert_eq!(fs::read(direct).unwrap(), fs::read(path).unwrap());
    }
}

#[test]
fn legacy_social_projection_bounds_resident_count_and_byte_size_without_overwriting() {
    let temp = Scratch::new();
    let source = temp.0.join("old.txt");
    let output = temp.0.join("new.bin");
    let mut population = String::from(TWO_OLD_HEADER);
    for id in 1..=32 {
        population.push_str(&format!("{id}\t130\t100\t130\t100\t0\n"));
    }
    fs::write(&source, &population).unwrap();
    let report = ok(migrate(&source, &output));
    assert_eq!(observed(&report).len(), 32);
    let initial = fs::read(&output).unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(), population);
    let extra_resident = format!("{population}33\t130\t100\t130\t100\t0\n");
    let oversized = format!("{population}{}", " ".repeat(4096));
    for invalid in [extra_resident, oversized] {
        let fresh = temp.0.join("refused.bin");
        fs::write(&source, &invalid).unwrap();
        assert!(!migrate(&source, &fresh).status.success());
        assert!(!migrate(&source, &output).status.success());
        assert!(!fresh.exists());
        assert_eq!(fs::read(&output).unwrap(), initial);
        assert_eq!(fs::read_to_string(&source).unwrap(), invalid);
    }
}

fn checkpoint_command(verb: &str, left: &Path, right: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-social"))
        .arg(verb)
        .arg(left)
        .arg(right)
        .output()
        .unwrap()
}

#[test]
fn independent_household_backup_is_exact_no_clobber_and_continues() {
    let root = Scratch::new();
    let source = root.0.join("original.bin");
    let backup = root.0.join("preserved copy.bin");
    ok(command("init", &source, Some("singleton")));
    ok(command("advance", &source, Some("2")));
    let original = fs::read(&source).unwrap();
    let backup_status = ok(checkpoint_command("backup", &source, &backup));
    assert_eq!(
        backup_status.lines().collect::<Vec<_>>(),
        ["scope\toutcome", "standalone-household-visit\tbacked-up"]
    );
    assert_eq!(fs::read(&backup).unwrap(), original);
    assert_eq!(fs::read(&source).unwrap(), original);
    for dest in [&source, &backup, &root.0.join(".simumonde-stage-17-1")] {
        let refuse = checkpoint_command("backup", &source, dest);
        assert!(!refuse.status.success() && refuse.stdout.is_empty());
    }
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(fs::read(&backup).unwrap(), original);
    assert!(!root.0.join(".simumonde-stage-17-1").exists());

    let future = root.0.join("control.bin");
    fs::write(&future, &original).unwrap();
    assert_eq!(
        ok(command("advance", &backup, Some("5"))),
        ok(command("advance", &future, Some("5")))
    );
    assert_eq!(fs::read(&backup).unwrap(), fs::read(&future).unwrap());
    assert_eq!(fs::read(&source).unwrap(), original);
}

#[test]
fn independent_household_backup_refuses_untyped_corrupt_and_staged_sources() {
    use simumonde_core::command_checkpoint::CommandSession;
    let root = Scratch::new();
    let foreign = root.0.join("foreign.bin");
    CommandSession::create(&foreign, b"wrong-owner".to_vec()).unwrap();
    let staged = root.0.join(".simumonde-stage-17-1");
    let corrupt = root.0.join("corrupt.bin");
    fs::write(&corrupt, b"not a checkpoint").unwrap();
    let source = root.0.join("valid.bin");
    ok(command("init", &source, Some("four")));
    fs::copy(&source, &staged).unwrap();
    let destination = root.0.join("new.bin");
    for input in [&foreign, &staged, &corrupt] {
        let original = fs::read(input).unwrap();
        let reply = checkpoint_command("backup", input, &destination);
        assert!(!reply.status.success() && reply.stdout.is_empty());
        assert_eq!(fs::read(input).unwrap(), original);
        assert!(!destination.exists());
    }
}

#[test]
fn independent_household_recovery_does_not_promote_a_typed_valid_stage() {
    let root = Scratch::new();
    let committed = root.0.join("published.bin");
    let staged = root.0.join(".simumonde-stage-17-1");
    let next = root.0.join("next.bin");
    ok(command("init", &committed, Some("singleton")));
    ok(checkpoint_command("backup", &committed, &next));
    ok(command("advance", &next, Some("1")));
    fs::rename(&next, &staged).unwrap();
    let committed_bytes = fs::read(&committed).unwrap();
    let stage_bytes = fs::read(&staged).unwrap();
    assert_ne!(committed_bytes, stage_bytes);
    let observed = ok(checkpoint_command("recovery-verify", &committed, &staged));
    assert_eq!(
        observed.trim(),
        r#"{"scope":"standalone-household-recovery","committed":"valid-household","staging":"valid-household","authority":"committed-path-only"}"#
    );
    let absent = root.0.join("absent.bin");
    let observed = ok(checkpoint_command("recovery-verify", &absent, &staged));
    assert!(observed.contains(r#""committed":"missing","staging":"valid-household""#));
    assert!(!absent.exists());
    assert_eq!(fs::read(&staged).unwrap(), stage_bytes);
    assert_eq!(fs::read(&committed).unwrap(), committed_bytes);

    let reserved_as_committed = root.0.join(".simumonde-stage-17-2");
    let unsafe_selection = checkpoint_command("recovery-verify", &reserved_as_committed, &staged);
    assert!(!unsafe_selection.status.success() && unsafe_selection.stdout.is_empty());
    assert_eq!(fs::read(&staged).unwrap(), stage_bytes);
}

#[test]
fn independent_household_recovery_distinguishes_wrong_owner_receipts_and_checksum() {
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let root = Scratch::new();
    let committed = root.0.join("published.bin");
    let staged = root.0.join(".simumonde-stage-17-1");
    let wrong = root.0.join("wrong-owner.bin");
    ok(command("init", &committed, Some("four")));
    let original = fs::read(&committed).unwrap();
    let checked = command_checkpoint::decode_v2(&original).unwrap();
    let mut receipts = CommandReceipts::default();
    receipts
        .record_success("private-command-key", [1; 32], b"private-reply".to_vec())
        .unwrap();
    command_checkpoint::save(&wrong, &checked.state, &receipts).unwrap();
    fs::rename(&wrong, &staged).unwrap();
    let evidence = fs::read(&staged).unwrap();
    let observed = ok(checkpoint_command("recovery-verify", &committed, &staged));
    assert!(observed.contains(r#""staging":"incompatible-household""#));
    assert!(!observed.contains("private-"));
    assert_eq!(fs::read(&staged).unwrap(), evidence);

    let mut invalid = evidence;
    *invalid.last_mut().unwrap() ^= 1;
    fs::write(&staged, &invalid).unwrap();
    let observed = ok(checkpoint_command("recovery-verify", &committed, &staged));
    assert!(observed.contains(r#""staging":"invalid-envelope""#));
    assert_eq!(fs::read(&staged).unwrap(), invalid);
    assert_eq!(fs::read(&committed).unwrap(), original);
}

#[test]
fn independent_social_checkpoint_reopens_many_households_and_canonicalizes_selected_ids() {
    use simumonde_agents::{
        mobility::{MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS, MobilityWorld},
        road::RoadNetwork,
    };
    let temp = Scratch::new();
    let direct = temp.0.join("many-direct.bin");
    let selected = temp.0.join("many-selected.bin");
    let count = MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS;
    let world = MobilityWorld::new(count, 7, RoadNetwork::default(), &[]).unwrap();
    world.create_household_visit_file(&direct).unwrap();
    world.create_household_visit_file(&selected).unwrap();
    let before = ok(command("status", &direct, None));
    let residents = observed(&before);
    assert_eq!(residents.len(), count);
    assert!(
        residents
            .iter()
            .enumerate()
            .all(|(i, row)| row[4] == (i + 1) as f64)
    );
    let reverse = (1..=count)
        .rev()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(
        ok(command("advance", &direct, Some("2"))),
        ok(scoped_advance(&selected, "2", &reverse))
    );
    assert_eq!(fs::read(&direct).unwrap(), fs::read(&selected).unwrap());
    assert_eq!(
        observed(&ok(command("status", &selected, None))).len(),
        count
    );
}

fn advance_at_rate(file: &Path, ticks: &str, rate: &str, selection: Option<&str>) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-social"))
        .arg("advance-at-rate")
        .arg(file)
        .args([ticks, rate])
        .args(selection)
        .output()
        .unwrap()
}

#[test]
fn explicit_social_rate_controls_the_clock_but_does_not_change_default_next_run() {
    let temp = Scratch::new();
    let before = temp.0.join("original.bin");
    let explicit = temp.0.join("explicit.bin");
    let control = temp.0.join("control.bin");
    let base_status = ok(command("init", &before, Some("singleton")));
    let origin = observed(&base_status)[0][1];
    let saved = fs::read(&before).unwrap();
    assert_eq!(
        observed(&ok(advance_at_rate(&before, "1", "0.25", Some("3,1"))))[0][1],
        origin + 1.5
    );
    assert_eq!(
        observed(&ok(advance_at_rate(&before, "1", "1", None)))[0][1],
        origin + 7.5
    );
    assert_eq!(
        observed(&ok(command("advance", &before, Some("1"))))[0][1],
        origin + 55.5
    );

    fs::write(&explicit, &saved).unwrap();
    fs::write(&control, &saved).unwrap();
    assert_eq!(
        ok(advance_at_rate(&explicit, "3", "8", None)),
        ok(command("advance", &control, Some("3")))
    );
    assert_eq!(fs::read(&explicit).unwrap(), fs::read(&control).unwrap());
    let last = fs::read(&explicit).unwrap();
    for invalid in ["NaN", "inf", "0", "0.24", "8.001", "-1", ""] {
        let refused = advance_at_rate(&explicit, "1", invalid, None);
        assert!(!refused.status.success() && refused.stdout.is_empty());
        assert_eq!(fs::read(&explicit).unwrap(), last);
    }
}

#[test]
fn ordinary_social_commands_refuse_staging_and_symbolic_aliases_without_writes() {
    fn reject_all(path: &Path) {
        for result in [
            command("status", path, None),
            command("homes", path, None),
            command("advance", path, Some("1")),
            edit(path, "1", "74", "1"),
        ] {
            assert!(!result.status.success() && result.stdout.is_empty());
        }
    }

    let root = Scratch::new();
    let source = root.0.join("published.bin");
    ok(command("init", &source, Some("meeting")));
    let original = fs::read(&source).unwrap();
    let stage = root.0.join(".SIMUMONDE-STAGE-17-1");
    fs::write(&stage, &original).unwrap();
    reject_all(&stage);
    assert_eq!(fs::read(&stage).unwrap(), original);
    assert_eq!(fs::read(&source).unwrap(), original);

    #[cfg(unix)]
    {
        let alias = root.0.join("symbolic.bin");
        std::os::unix::fs::symlink(&source, &alias).unwrap();
        reject_all(&alias);
        assert!(
            fs::symlink_metadata(alias)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(&source).unwrap(), original);
    }
}

#[test]
fn explicit_native_household_v1_upgrade_copies_typed_state_without_replacing_inputs() {
    use simumonde_agents::mobility::{MobilityWorld, Weather};
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let temp = Scratch::new();
    let canonical = temp.0.join("known-current.bin");
    let source = temp.0.join("unchecked-v1.bin");
    let upgraded = temp.0.join("new-checked.bin");
    ok(command("init", &canonical, Some("singleton")));
    ok(command("advance", &canonical, Some("2")));
    let original = fs::read(&canonical).unwrap();
    let mut state = command_checkpoint::decode_v2(&original).unwrap().state;
    assert_eq!(&state[..8], b"SMVISD02");
    state[..8].copy_from_slice(b"SMVISD01");
    state[8..10].copy_from_slice(&1u16.to_le_bytes());
    assert_eq!(state.remove(42), 0); // V2 inserted its weather byte here.
    let mut v1 = b"SMCMIT01".to_vec();
    v1.extend_from_slice(&(state.len() as u32).to_le_bytes());
    v1.extend_from_slice(&state);
    v1.extend_from_slice(&CommandReceipts::<Vec<u8>>::default().encode_v1().unwrap());
    fs::write(&source, &v1).unwrap();

    let result = ok(checkpoint_command("upgrade-native-v1", &source, &upgraded));
    assert!(result.contains("upgraded-native-v1"));
    assert_eq!(fs::read(&source).unwrap(), v1);
    assert_eq!(fs::read(&upgraded).unwrap(), original);
    assert_eq!(
        MobilityWorld::open_independent_household_visit_file(&upgraded)
            .unwrap()
            .weather(),
        Weather::Clear
    );
    let absent = temp.0.join("absent.bin");
    let stage = temp.0.join(".simumonde-stage-17-1");
    assert!(
        !checkpoint_command("upgrade-native-v1", &canonical, &absent)
            .status
            .success()
    );
    assert!(
        !checkpoint_command("upgrade-native-v1", &source, &upgraded)
            .status
            .success()
    );
    assert!(
        !checkpoint_command("upgrade-native-v1", &source, &stage)
            .status
            .success()
    );
    assert!(!absent.exists() && !stage.exists());
    assert_eq!(fs::read(&upgraded).unwrap(), original);
    assert_eq!(
        ok(command("advance", &upgraded, Some("3"))),
        ok(command("advance", &canonical, Some("3")))
    );
    assert_eq!(fs::read(&upgraded).unwrap(), fs::read(&canonical).unwrap());
    assert_eq!(fs::read(&source).unwrap(), v1);
}

fn fork_advance(source: &Path, destination: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_simumonde-social"))
        .arg("fork-advance")
        .arg(source)
        .arg(destination)
        .args(arguments)
        .output()
        .unwrap()
}

#[test]
fn forked_social_continuation_is_exact_immutable_and_creates_only_after_success() {
    let dir = Scratch::new();
    let source = dir.0.join("original.bin");
    let control = dir.0.join("control.bin");
    let branch = dir.0.join("alternative.bin");
    ok(command("init", &source, Some("nightfall")));
    let original = fs::read(&source).unwrap();
    let absent = dir.0.join("absent.bin");
    for invalid in [
        &["1", "9", "2"][..],
        &["241", "1", "2"][..],
        &["5", "1", "2,2"][..],
        &["5", "1", "2", "unexpected"][..],
    ] {
        let rejected = fork_advance(&source, &absent, invalid);
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
        assert!(!absent.exists());
        assert_eq!(fs::read(&source).unwrap(), original);
    }
    ok(checkpoint_command("backup", &source, &control));
    assert_eq!(
        ok(fork_advance(&source, &branch, &["5", "1", "4,3,1"])),
        ok(advance_at_rate(&control, "5", "1", Some("1,3,4")))
    );
    let fork = fs::read(&branch).unwrap();
    assert_eq!(fs::read(&control).unwrap(), fork);
    assert_eq!(fs::read(&source).unwrap(), original);
    for dest in [&source, &branch] {
        let blocked = fork_advance(&source, dest, &["1", "1"]);
        assert!(!blocked.status.success() && blocked.stdout.is_empty());
    }
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(fs::read(&branch).unwrap(), fork);
}
