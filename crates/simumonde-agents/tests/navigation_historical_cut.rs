#![cfg(feature = "navigation")]

use simumonde_agents::{
    admission::Request,
    mobility::{Weather, geography::HistoricalLayout},
    navigation_session::{NavigationSession, NavigationSetup, NavigationSpeed},
    road::RoadClosureEdit,
};
use std::{fs, path::PathBuf};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn historical_navigation_cut_creates_one_native_owner_without_implicit_state() {
    let dir = std::env::temp_dir().join(format!(
        "simumonde-historical-cut-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    {
        let layout = HistoricalLayout::Base;
        let mut world = layout.create_world(3, 73).unwrap();
        let market = layout.admission_index("market").unwrap();
        world
            .edit_road_closures(&[RoadClosureEdit {
                endpoints: (0, 1),
                closed: true,
            }])
            .unwrap();
        let mut cut = world.navigation_checkpoint();
        cut.agents[0].position = [829.0, 851.0];
        cut.agents[0].goal = [831.0, 851.0];
        cut.agents[0].moving = true;
        cut.agents[1].position = [831.0, 851.0];
        cut.agents[1].goal = [831.0, 851.0];
        cut.tick = 6;
        cut.time = 28_802.0;
        cut.paused = true;
        cut.infrastructure.1.capacity_overrides = vec![(market, 1)];
        cut.infrastructure.1.queues = vec![(
            market,
            vec![Request {
                id: 0,
                first: 28_800.0,
                last: 28_801.0,
            }],
        )];
        let setup = NavigationSetup::historical(layout, 3, 73);
        let path = dir.join("navigation.bin");
        let bad = dir.join("bad.bin");
        let mut damaged = cut.clone();
        damaged.infrastructure.1.queues[0].1[0].id = 1;
        assert!(
            NavigationSession::create_from_cut(
                &bad,
                setup.clone(),
                damaged,
                NavigationSpeed::Double,
                Weather::Cloudy,
            )
            .is_err()
        );
        assert!(!bad.exists());

        NavigationSession::create_from_cut(
            &path,
            setup.clone(),
            cut.clone(),
            NavigationSpeed::Double,
            Weather::Cloudy,
        )
        .unwrap();
        let bytes = fs::read(&path).unwrap();
        let native = NavigationSession::open(&path, setup.clone()).unwrap();
        let state = native.status().unwrap();
        assert_eq!(state.clock.ticks, 6);
        assert_eq!(state.clock.debt_ms, 0.0);
        assert_eq!(state.speed, NavigationSpeed::Double);
        assert_eq!(state.weather, Weather::Cloudy);
        assert!(state.paused);
        let actual = native.navigation_cut().unwrap();
        assert_eq!(actual.agents, cut.agents);
        assert_eq!(actual.infrastructure, cut.infrastructure);
        assert_eq!((actual.time, actual.tick), (cut.time, cut.tick));
        assert!(
            NavigationSession::create_from_cut(
                &path,
                setup,
                cut,
                NavigationSpeed::Normal,
                Weather::Clear
            )
            .is_err()
        );
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn historical_seed_verification_refuses_same_tick_control_and_receipt_drift() {
    let dir = std::env::temp_dir().join(format!(
        "simumonde-historical-seed-verify-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    let layout = HistoricalLayout::Base;
    let world = layout.create_world(3, 73).unwrap();
    let setup = NavigationSetup::historical(layout, 3, 73);
    let cut = world.navigation_checkpoint();
    let seed = dir.join("seed");
    let mut native = NavigationSession::create_from_cut(
        &seed,
        setup.clone(),
        cut.clone(),
        NavigationSpeed::Normal,
        Weather::Clear,
    )
    .unwrap();
    let initial = fs::read(&seed).unwrap();
    let verify = |speed| {
        NavigationSession::verify_projected_seed(&seed, &setup, cut.clone(), speed, Weather::Clear)
    };
    assert_eq!(verify(NavigationSpeed::Normal).unwrap(), initial.len());
    assert!(verify(NavigationSpeed::Double).is_err());
    native.advance("exact-seed-zero-receipt", 0).unwrap();
    let changed = fs::read(&seed).unwrap();
    assert_ne!(changed, initial);
    assert_eq!(native.navigation_cut().unwrap().tick, cut.tick);
    assert!(verify(NavigationSpeed::Normal).is_err());
    assert_eq!(fs::read(&seed).unwrap(), changed);
}

#[test]
fn historical_admission_batch_shares_one_frontier_and_rejects_an_invalid_tail() {
    let dir = std::env::temp_dir().join(format!(
        "simumonde-historical-admission-batch-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    let layout = HistoricalLayout::Base;
    let world = layout.create_world(3, 73).unwrap();
    let setup = NavigationSetup::historical(layout, 3, 73);
    let path = dir.join("seed");
    let session = NavigationSession::create_from_cut(
        &path,
        setup,
        world.navigation_checkpoint(),
        NavigationSpeed::Normal,
        Weather::Clear,
    )
    .unwrap();
    let before = fs::read(&path).unwrap();
    let thresholds = [1.0, 0.0, 1.0, 1.25];
    let actual = session.admission_snapshot_batch(&thresholds).unwrap();
    assert_eq!(
        actual,
        thresholds.map(|t| session.admission_snapshot(t).unwrap())
    );
    assert!(session.admission_snapshot_batch(&[]).is_err());
    assert!(session.admission_snapshot_batch(&[0.0; 17]).is_err());
    assert!(
        session
            .admission_snapshot_batch(&[0.0, f64::INFINITY])
            .is_err()
    );
    assert!(session.admission_snapshot_batch(&[0.0, -0.5]).is_err());
    assert_eq!(fs::read(path).unwrap(), before);
}

#[test]
fn historical_native_capacity_is_atomic_replayable_and_validated_after_restart() {
    use simumonde_core::command_checkpoint::{decode_v2, encode_v2};
    use std::{process::Command, time::SystemTime};

    let dir = std::env::temp_dir().join(format!(
        "sim-cap-native-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    let path = dir.join("navigation.bin");
    let layout = HistoricalLayout::Base;
    let world = layout.create_world(3, 73).unwrap();
    let market = layout.admission_index("market").unwrap();
    let mut cut = world.navigation_checkpoint();
    cut.agents[0].position = [829.0, 851.0];
    cut.agents[0].goal = [831.0, 851.0];
    cut.agents[0].moving = true;
    cut.agents[1].position = [831.0, 851.0];
    cut.agents[1].goal = [831.0, 851.0];
    cut.tick = 6;
    cut.time = 28_802.0;
    cut.infrastructure.1.capacity_overrides = vec![(market, 1)];
    cut.infrastructure.1.queues = vec![(
        market,
        vec![Request {
            id: 0,
            first: 28_800.0,
            last: 28_801.0,
        }],
    )];
    drop(
        NavigationSession::create_from_cut(
            &path,
            NavigationSetup::historical(layout, 3, 73),
            cut.clone(),
            NavigationSpeed::Normal,
            Weather::Clear,
        )
        .unwrap(),
    );
    let cli = |key: &str, place: &str, limit: &str| {
        Command::new(env!("CARGO_BIN_EXE_simumonde-historical-navigation"))
            .args(["admission-capacity", "base"])
            .arg(&path)
            .args([key, place, limit])
            .output()
            .unwrap()
    };
    let initial = fs::read(&path).unwrap();
    for (place, limit) in [
        ("market", "-1"),
        ("market-east", "0"),
        ("market", "4294967296"),
    ] {
        let rejected = cli("capacity-close-market", place, limit);
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
    }
    assert_eq!(fs::read(&path).unwrap(), initial);

    let closed = cli("capacity-close-market", "market", "0");
    assert!(closed.status.success(), "{closed:?}");
    let closed_text = std::str::from_utf8(&closed.stdout).unwrap();
    assert!(closed_text.contains(r#""outcome":"applied""#));
    assert!(closed_text.contains(r#""limit":0,"world_tick":6"#));
    let native = NavigationSession::open_historical(&path, layout).unwrap();
    let closed_cut = native.navigation_cut().unwrap();
    assert_eq!(closed_cut.tick, cut.tick);
    assert_eq!(closed_cut.time, cut.time);
    assert_eq!(closed_cut.agents, cut.agents);
    assert_eq!(closed_cut.infrastructure.0, cut.infrastructure.0);
    assert_eq!(
        closed_cut.infrastructure.1.capacity_overrides,
        vec![(market, 0)]
    );
    assert!(closed_cut.infrastructure.1.queues.is_empty());
    let snapshot = native.admission_snapshot(0.0).unwrap();
    assert_eq!(snapshot.buildings[market].load.occupants, 1);
    assert_eq!(snapshot.buildings[market].load.capacity, 0);
    drop(native);

    let reopened = cli("capacity-reopen-market", "market", "2");
    assert!(reopened.status.success(), "{reopened:?}");
    let reopened_bytes = fs::read(&path).unwrap();
    let replayed = cli("capacity-close-market", "market", "0");
    assert!(replayed.status.success(), "{replayed:?}");
    assert_eq!(
        std::str::from_utf8(&replayed.stdout).unwrap(),
        closed_text.replace("applied", "replayed")
    );
    let conflict = cli("capacity-close-market", "market", "1");
    assert!(!conflict.status.success());
    assert!(conflict.stdout.is_empty());
    assert_eq!(fs::read(&path).unwrap(), reopened_bytes);
    let native = NavigationSession::open_historical(&path, layout).unwrap();
    assert_eq!(
        native.admission_snapshot(0.0).unwrap().buildings[market]
            .load
            .capacity,
        2
    );

    let mut forged = decode_v2(&reopened_bytes).unwrap();
    let mut receipts = forged.receipts.snapshot();
    receipts[0].response[2] ^= 1;
    forged.receipts.restore(receipts).unwrap();
    let forged = encode_v2(&forged).unwrap();
    assert!(native.preview_checkpoint(&forged).is_err());
    let forged_file = dir.join("forged.bin");
    fs::write(&forged_file, &forged).unwrap();
    assert!(NavigationSession::open_historical(&forged_file, layout).is_err());
    assert_eq!(fs::read(&path).unwrap(), reopened_bytes);
}

#[test]
fn historical_slow_rate_controls_persist_exact_simulation_time_without_replaying() {
    use simumonde_core::command_transaction::CommandOutcome;
    use std::{process::Command, time::SystemTime};

    let dir = std::env::temp_dir().join(format!(
        "sim-slow-nav-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    let path = dir.join("navigation.bin");
    let layout = HistoricalLayout::Base;
    let world = layout.create_world(3, 73).unwrap();
    let cut = world.navigation_checkpoint();
    drop(
        NavigationSession::create_from_cut(
            &path,
            NavigationSetup::historical(layout, 3, 73),
            cut.clone(),
            NavigationSpeed::Normal,
            Weather::Clear,
        )
        .unwrap(),
    );
    let cli = |key: &str, speed: &str| {
        Command::new(env!("CARGO_BIN_EXE_simumonde-historical-navigation"))
            .args(["speed", "base"])
            .arg(&path)
            .args([key, speed])
            .output()
            .unwrap()
    };
    let initial = fs::read(&path).unwrap();
    for invalid in ["NaN", "inf", "0.75", "0", "9", "10", "0.249999999999"] {
        let rejected = cli("slow-quarter-0001", invalid);
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
    }
    assert_eq!(fs::read(&path).unwrap(), initial);
    let first = cli("slow-quarter-0001", "0.25");
    assert!(first.status.success(), "{first:?}");
    assert!(
        std::str::from_utf8(&first.stdout)
            .unwrap()
            .contains(r#""speed":0.25}"#)
    );
    {
        let mut native = NavigationSession::open_historical(&path, layout).unwrap();
        assert_eq!(native.navigation_cut().unwrap().time, cut.time);
        assert!(
            native
                .advance_exact_step("slow-exact-step-0001", cut.tick, NavigationSpeed::Half)
                .is_err()
        );
        assert!(matches!(
            native
                .advance_exact_step("slow-exact-step-0001", cut.tick, NavigationSpeed::Quarter)
                .unwrap(),
            CommandOutcome::Applied(_)
        ));
    }
    let half = cli("slow-half-00000001", "0.5");
    assert!(half.status.success(), "{half:?}");
    let before_replay = fs::read(&path).unwrap();
    let replayed = cli("slow-quarter-0001", "0.25");
    assert!(replayed.status.success(), "{replayed:?}");
    assert!(
        std::str::from_utf8(&replayed.stdout)
            .unwrap()
            .contains(r#""outcome":"replayed""#)
    );
    assert!(!cli("slow-quarter-0001", "0.5").status.success());
    assert_eq!(fs::read(&path).unwrap(), before_replay);
    let mut native = NavigationSession::open_historical(&path, layout).unwrap();
    assert_eq!(native.status().unwrap().speed, NavigationSpeed::Half);
    assert_eq!(native.navigation_cut().unwrap().time, cut.time + 0.3);
    assert!(matches!(
        native
            .advance_exact_step("slow-exact-step-0001", cut.tick, NavigationSpeed::Quarter)
            .unwrap(),
        CommandOutcome::Replayed(_)
    ));
    assert_eq!(fs::read(&path).unwrap(), before_replay);
    native.advance("slow-half-step-00001", 100).unwrap();
    assert_eq!(
        native.navigation_cut().unwrap().time,
        (cut.time + 0.3) + 0.6
    );
}

fn travel_preview_scratch(label: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!(
        "simumonde-travel-preview-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    Scratch(dir)
}

#[test]
fn travel_preview_matches_published_state_but_refuses_same_tick_control_change() {
    let dir = travel_preview_scratch("verify");
    let source = dir.0.join("source");
    let candidate = dir.0.join("candidate");
    let layout = HistoricalLayout::Base;
    let world = layout.create_world(3, 73).unwrap();
    let setup = NavigationSetup::historical(layout, 3, 73);
    let mut cut = world.navigation_checkpoint();
    cut.agents[0].position = [700.0, 0.0];
    cut.agents[0].goal = [900.0, 0.0];
    cut.agents[0].moving = true;
    cut.observer = [700.0, 0.0];
    let mut owner = NavigationSession::create_from_cut(
        &source,
        setup,
        cut,
        NavigationSpeed::Half,
        Weather::Clear,
    )
    .unwrap();
    owner.advance("debt-before-preview", 25).unwrap();
    let original = fs::read(&source).unwrap();
    fs::write(&candidate, &original).unwrap();
    let command = |name, args: &[&std::ffi::OsStr]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_simumonde-historical-navigation"))
            .arg(name)
            .args(args)
            .output()
            .unwrap()
    };
    let args = [
        std::ffi::OsStr::new("base"),
        source.as_os_str(),
        std::ffi::OsStr::new("1"),
        std::ffi::OsStr::new("75,100"),
    ];
    let inspected = command("preview-travel", &args);
    assert!(inspected.status.success(), "{:?}", inspected.stderr);
    let text = String::from_utf8(inspected.stdout).unwrap();
    let ticks: Vec<_> = text
        .lines()
        .skip(1)
        .map(|r| r.split('\t').nth(2).unwrap())
        .collect();
    assert_eq!(ticks, ["0", "1", "2"]);
    assert_eq!(fs::read(&source).unwrap(), original);
    let mut actual = NavigationSession::open_historical(&candidate, layout).unwrap();
    actual.advance("travel-preview-trial-1", 75).unwrap();
    drop(actual);
    let mut actual = NavigationSession::open_historical(&candidate, layout).unwrap();
    actual.advance("travel-preview-trial-2", 100).unwrap();
    let actual_bytes = fs::read(&candidate).unwrap();
    let mut args = args.to_vec();
    args.push(candidate.as_os_str());
    let matched = command("verify-travel-preview", &args);
    assert!(matched.status.success(), "{:?}", matched.stderr);
    assert!(matched.stdout.ends_with(b"\tmatched\n"));
    assert_eq!(fs::read(&candidate).unwrap(), actual_bytes);
    actual
        .set_speed("unplanned-control", NavigationSpeed::Normal)
        .unwrap();
    let altered = fs::read(&candidate).unwrap();
    let denied = command("verify-travel-preview", &args);
    assert!(!denied.status.success());
    assert!(denied.stdout.is_empty());
    assert_eq!(fs::read(&candidate).unwrap(), altered);
    assert_eq!(fs::read(&source).unwrap(), original);
}

#[test]
fn travel_preview_paused_preserves_debt_and_refuses_invalid_entire_series() {
    let dir = travel_preview_scratch("paused");
    let path = dir.0.join("paused");
    let layout = HistoricalLayout::Base;
    let world = layout.create_world(3, 73).unwrap();
    let cut = world.navigation_checkpoint();
    let mut owner = NavigationSession::create_from_cut(
        &path,
        NavigationSetup::historical(layout, 3, 73),
        cut,
        NavigationSpeed::Normal,
        Weather::Clear,
    )
    .unwrap();
    owner.advance("paused-travel-debt", 25).unwrap();
    owner.set_paused("pause-travel-preview", true).unwrap();
    let before = fs::read(&path).unwrap();
    let preview = owner.preview_travel(1, &[100, 1000, 25]).unwrap();
    assert!(preview.paused);
    assert_eq!(preview.points.len(), 4);
    assert!(
        preview
            .points
            .iter()
            .all(|p| p.tick == 0 && p.debt_ms == 25.0)
    );
    assert!(owner.matches_travel_preview(&preview));
    for elapsed in [&[][..], &[10, 1001], &[1000; 17], &[1; 65]] {
        assert!(owner.preview_travel(1, elapsed).is_err());
    }
    assert!(owner.preview_travel(4, &[100]).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn projected_cut_preview_matches_a_real_fresh_session_without_publishing() {
    let dir = travel_preview_scratch("projected-api");
    let path = dir.0.join("candidate");
    let layout = HistoricalLayout::Base;
    let world = layout.create_world(3, 73).unwrap();
    let setup = NavigationSetup::historical(layout, 3, 73);
    let mut cut = world.navigation_checkpoint();
    cut.agents[0].position = [700.0, 0.0];
    cut.agents[0].goal = [900.0, 0.0];
    cut.agents[0].moving = true;
    cut.observer = [700.0, 0.0];
    let elapsed = [25, 75, 100];
    let preview = NavigationSession::preview_projected_cut(
        &setup,
        cut.clone(),
        NavigationSpeed::Half,
        Weather::Clear,
        1,
        &elapsed,
    )
    .unwrap();
    assert!(fs::read_dir(&dir.0).unwrap().next().is_none());
    assert_eq!(preview.points[1].debt_ms, 25.0);
    assert_eq!(preview.points[3].tick, 2);
    let mut owner = NavigationSession::create_from_cut(
        &path,
        setup,
        cut,
        NavigationSpeed::Half,
        Weather::Clear,
    )
    .unwrap();
    for (i, time) in elapsed.into_iter().enumerate() {
        owner
            .advance(&format!("projected-cut-trial-{i}"), time)
            .unwrap();
    }
    assert!(owner.matches_travel_preview(&preview));
}

#[test]
fn projected_travel_stdin_verifier_checks_complete_candidate_without_writes() {
    use std::{
        ffi::OsStr,
        io::Write,
        process::{Command, Stdio},
    };
    let dir = travel_preview_scratch("projected-cli");
    let file = dir.0.join("candidate");
    let mut projection = "SM-LEGACY-NAVIGATION-V1\ncut\tbase\t1\t73\t28800\t0\t0\t0.5\tclair\t700\t0\nresident\t1\t700\t0\t900\t0\t28800\t1\t0\t0".to_owned();
    for _ in 0..12 {
        projection.push_str("\t0");
    }
    projection.push_str("\nclosed\t0\t1\n");
    let command = |name, args: &[&OsStr], input: Option<&str>| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-historical-navigation"))
            .arg(name)
            .args(args)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .current_dir(&dir.0)
            .spawn()
            .unwrap();
        if let Some(input) = input {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
        }
        child.wait_with_output().unwrap()
    };
    let id = OsStr::new("1");
    let series = OsStr::new("25,75,100");
    let planned = command("preview-projected-travel", &[id, series], Some(&projection));
    assert!(planned.status.success(), "{:?}", planned.stderr);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    let rejected = command(
        "preview-projected-travel",
        &[id, OsStr::new("25,1001")],
        Some(&projection),
    );
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert!(
        command("seed", &[file.as_os_str()], Some(&projection))
            .status
            .success()
    );
    let direct = command(
        "preview-travel",
        &[OsStr::new("base"), file.as_os_str(), id, series],
        None,
    );
    assert!(direct.status.success());
    assert_eq!(planned.stdout, direct.stdout);
    let mut owner = NavigationSession::open_historical(&file, HistoricalLayout::Base).unwrap();
    for (i, time) in [25, 75, 100].into_iter().enumerate() {
        owner
            .advance(&format!("projected-cli-trial-{i}"), time)
            .unwrap();
    }
    let args = [id, series, file.as_os_str()];
    let before = fs::read(&file).unwrap();
    let verified = command("verify-projected-travel", &args, Some(&projection));
    assert!(verified.status.success(), "{:?}", verified.stderr);
    assert!(verified.stdout.ends_with(b"\tmatched\n"));
    assert_eq!(fs::read(&file).unwrap(), before);
    owner.advance("projected-cli-debt-extra", 25).unwrap();
    let changed = fs::read(&file).unwrap();
    let rejected = command("verify-projected-travel", &args, Some(&projection));
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert_eq!(fs::read(&file).unwrap(), changed);
}

#[test]
fn observed_step_commits_one_frontier_and_replays_its_original_observation() {
    use simumonde_core::command_checkpoint::{decode_v2, encode_v2};
    use simumonde_core::command_transaction::CommandOutcome;
    use std::{process::Command, time::SystemTime};

    let dir = std::env::temp_dir().join(format!(
        "sim-observed-step-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    fs::create_dir(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    for (geometry, layout) in [
        ("base", HistoricalLayout::Base),
        ("east", HistoricalLayout::EastMarket),
    ] {
        let path = dir.join(geometry);
        let reference = dir.join(format!("{geometry}-direct"));
        let setup = NavigationSetup::historical(layout, 3, 73);
        let cut = layout.create_world(3, 73).unwrap().navigation_checkpoint();
        let place = layout.admission_index("clinic").unwrap();
        let speed = NavigationSpeed::from_historical_factor(0.75).unwrap();
        drop(
            NavigationSession::create_from_cut(
                &path,
                setup.clone(),
                cut.clone(),
                speed,
                Weather::Clear,
            )
            .unwrap(),
        );
        let mut direct = NavigationSession::create_from_cut(
            &reference,
            setup,
            cut.clone(),
            speed,
            Weather::Clear,
        )
        .unwrap();
        let invoke = |key: &str, tick: &str, rate: &str, id: &str, venue: &str| {
            Command::new(env!("CARGO_BIN_EXE_simumonde-historical-navigation"))
                .args(["observed-step", geometry])
                .arg(&path)
                .args([key, tick, rate, id, venue])
                .output()
                .unwrap()
        };
        let initial = fs::read(&path).unwrap();
        for (tick, rate, id, venue) in [
            ("1", "0.75", "1", "clinic"),
            ("0", "1", "1", "clinic"),
            ("0", "0.75", "4", "clinic"),
            ("0", "0.75", "1", "park"),
            ("0", "0.75", "0", "clinic"),
        ] {
            let refused = invoke("observed-first-0001", tick, rate, id, venue);
            assert!(!refused.status.success(), "{refused:?}");
            assert!(refused.stdout.is_empty());
            assert_eq!(fs::read(&path).unwrap(), initial);
        }

        let applied = invoke("observed-first-0001", "0", "0.75", "1", "clinic");
        assert!(applied.status.success(), "{applied:?}");
        let printed = String::from_utf8(applied.stdout).unwrap();
        assert!(printed.contains(r#""outcome":"applied""#));
        let mut session = NavigationSession::open_historical(&path, layout).unwrap();
        let CommandOutcome::Replayed(receipt) = session
            .advance_observed_step("observed-first-0001", 0, speed, 1, place as u16)
            .unwrap()
        else {
            panic!("expected persisted receipt");
        };
        direct
            .advance_exact_step("reference-first-0001", 0, speed)
            .unwrap();
        let restored = session.navigation_cut().unwrap();
        let expected = direct.navigation_cut().unwrap();
        assert_eq!(restored.agents, expected.agents);
        assert_eq!(restored.infrastructure, expected.infrastructure);
        assert_eq!((receipt.tick, receipt.time), (expected.tick, expected.time));
        assert_eq!(receipt.position, expected.agents[0].position);
        let loads = direct.admission_snapshot(0.0).unwrap();
        assert_eq!(receipt.load, loads.buildings[place].load);
        assert_eq!(
            receipt.waiting as usize,
            loads.buildings[place].waiting.waiting
        );

        session
            .edit_capacity("new-capacity-after-step", place as u16, 1)
            .unwrap();
        drop(session);
        let newer = fs::read(&path).unwrap();
        let replayed = invoke("observed-first-0001", "0", "0.75", "1", "clinic");
        assert!(replayed.status.success(), "{replayed:?}");
        assert_eq!(
            String::from_utf8(replayed.stdout).unwrap(),
            printed.replace("applied", "replayed")
        );
        let conflict = invoke("observed-first-0001", "0", "0.75", "2", "clinic");
        assert!(!conflict.status.success() && conflict.stdout.is_empty());
        assert_eq!(fs::read(&path).unwrap(), newer);

        let mut forged = decode_v2(&newer).unwrap();
        let mut receipts = forged.receipts.snapshot();
        receipts[0].response[42..46].copy_from_slice(&u32::MAX.to_le_bytes());
        forged.receipts.restore(receipts).unwrap();
        let forged_file = dir.join(format!("{geometry}-forged"));
        fs::write(&forged_file, encode_v2(&forged).unwrap()).unwrap();
        assert!(NavigationSession::open_historical(&forged_file, layout).is_err());
    }
}

#[test]
fn observed_step_receipts_never_execute_missing_requests_or_emit_partial_results() {
    use simumonde_agents::navigation_session::{ObservedStepQuery, ObservedStepReceipt};
    use std::{
        io::Write,
        process::{Command, Stdio},
        time::SystemTime,
    };

    let dir = std::env::temp_dir().join(format!(
        "sim-observed-receipts-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    fs::create_dir(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    let path = dir.join("navigation");
    let layout = HistoricalLayout::Base;
    let world = layout.create_world(3, 73).unwrap();
    let receipt_key = "observed-receipt-original";
    let speed = NavigationSpeed::Normal;
    let place = layout.admission_index("clinic").unwrap() as u16;
    let mut owner = NavigationSession::create_from_cut(
        &path,
        NavigationSetup::historical(layout, 3, 73),
        world.navigation_checkpoint(),
        speed,
        Weather::Clear,
    )
    .unwrap();
    let opened = fs::read(&path).unwrap();
    let query = ObservedStepQuery {
        key: receipt_key,
        expected_tick: 0,
        expected_speed: speed,
        resident: 1,
        place,
    };
    assert_eq!(
        owner
            .check_observed_step_receipts(&[query])
            .unwrap()
            .receipts,
        [ObservedStepReceipt::UnknownOrEvicted]
    );
    assert_eq!(fs::read(&path).unwrap(), opened);
    owner
        .advance_observed_step(receipt_key, 0, speed, 1, place)
        .unwrap();
    let stale = NavigationSession::open_historical(&path, layout).unwrap();
    owner
        .advance_exact_step("observed-receipt-second-step", 1, speed)
        .unwrap();
    assert!(stale.check_observed_step_receipts(&[query]).is_err());
    let after = fs::read(&path).unwrap();

    let invoke = |rows: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-historical-navigation"))
            .args(["observed-step-receipts", "base"])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(rows.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let match_row = format!("{receipt_key}\t0\t1\t1\tclinic\n");
    let conflict = format!("{receipt_key}\t0\t1\t2\tclinic\n");
    let unknown = format!("{receipt_key}-unknown\t2\t1\t1\tclinic\n");
    let out = invoke(&format!("{match_row}{conflict}{unknown}{match_row}"));
    assert!(out.status.success(), "{out:?}");
    let out = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.contains(r#""currentTick":2,"results":[{"status":"matched","observation":{"tick":1"#)
    );
    assert!(
        out.contains(
            r#"{"status":"conflict"},{"status":"unknown-or-evicted"},{"status":"matched""#
        )
    );
    assert_eq!(out.matches(r#""status":"matched""#).count(), 2);
    for input in [
        format!("{match_row}{receipt_key}\t0\t1\t0\tclinic\n"),
        format!("{match_row}\n"),
        match_row.repeat(129),
        match_row.trim_end_matches('\n').to_owned(),
    ] {
        let denied = invoke(&input);
        assert!(
            !denied.status.success() && denied.stdout.is_empty(),
            "{denied:?}"
        );
    }
    assert_eq!(fs::read(&path).unwrap(), after);
}

#[test]
fn shared_frontier_reports_multiple_venues_but_refuses_a_same_tick_replacement() {
    use simumonde_agents::navigation_session::{MAX_FRONTIER_QUERIES, NavigationFrontierQuery};

    let dir = std::env::temp_dir().join(format!(
        "sim-shared-frontier-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    fs::create_dir(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    let path = dir.join("navigation");
    let layout = HistoricalLayout::EastMarket;
    let world = layout.create_world(3, 73).unwrap();
    let clinic = layout.admission_index("clinic").unwrap() as u16;
    let east = layout.admission_index("market-east").unwrap() as u16;
    let mut owner = NavigationSession::create_from_cut(
        &path,
        NavigationSetup::historical(layout, 3, 73),
        world.navigation_checkpoint(),
        NavigationSpeed::Normal,
        Weather::Clear,
    )
    .unwrap();
    let first = NavigationFrontierQuery {
        resident: 1,
        place: east,
    };
    let second = NavigationFrontierQuery {
        resident: 2,
        place: clinic,
    };
    let selection = [first, second, first];
    let stale = NavigationSession::open_historical(&path, layout).unwrap();
    let before = fs::read(&path).unwrap();
    let initial = stale.observe_published_frontier(0, &selection).unwrap();
    assert_eq!(initial.tick, 0);
    assert_eq!(
        (initial.rows[0].query, initial.rows[1].query),
        (first, second)
    );
    assert_eq!(initial.rows[0], initial.rows[2]);
    assert!(stale.observe_published_frontier(1, &selection).is_err());
    assert!(stale.observe_published_frontier(0, &[]).is_err());
    assert!(
        stale
            .observe_published_frontier(0, &[first; MAX_FRONTIER_QUERIES + 1])
            .is_err()
    );
    assert!(
        stale
            .observe_published_frontier(
                0,
                &[
                    first,
                    NavigationFrontierQuery {
                        resident: 9999,
                        place: clinic
                    }
                ]
            )
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), before);

    owner
        .edit_capacity("shared-frontier-replace", east, 0)
        .unwrap();
    assert!(stale.observe_published_frontier(0, &selection).is_err());
    let changed = fs::read(&path).unwrap();
    assert_ne!(before, changed);
    let reopened = NavigationSession::open_historical(&path, layout).unwrap();
    let current = reopened.observe_published_frontier(0, &selection).unwrap();
    assert_eq!(current.rows[0].load.capacity, 0);
    assert_ne!(current.rows[0].load.capacity, initial.rows[0].load.capacity);
    assert_eq!(current.rows[1], initial.rows[1]);
    assert_eq!(current.rows[0], current.rows[2]);
    assert_eq!(fs::read(&path).unwrap(), changed);
}

#[test]
fn paired_frontier_step_commits_once_replays_both_rows_and_rejects_relabelled_receipts() {
    use simumonde_agents::navigation_session::NavigationFrontierQuery;
    use simumonde_core::{
        command_checkpoint::{decode_v2, encode_v2},
        command_transaction::CommandOutcome,
    };
    use std::{
        io::Write,
        process::{Command, Stdio},
        time::SystemTime,
    };

    let dir = std::env::temp_dir().join(format!(
        "sim-frontier-pair-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    fs::create_dir(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    let path = dir.join("navigation");
    let layout = HistoricalLayout::EastMarket;
    let world = layout.create_world(4, 73).unwrap();
    let native = NavigationSession::create_from_cut(
        &path,
        NavigationSetup::historical(layout, 4, 73),
        world.navigation_checkpoint(),
        NavigationSpeed::Normal,
        Weather::Clear,
    )
    .unwrap();
    let clinic = layout.admission_index("clinic").unwrap() as u16;
    let east = layout.admission_index("market-east").unwrap() as u16;
    let pairs = [
        NavigationFrontierQuery {
            resident: 1,
            place: clinic,
        },
        NavigationFrontierQuery {
            resident: 3,
            place: east,
        },
    ];
    let record = "paired-frontier-0001";
    let call = |tick: &str, rate: &str, input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-historical-navigation"))
            .args(["frontier-pair-step", "east"])
            .arg(&path)
            .args([record, tick, rate])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let frozen = fs::read(&path).unwrap();
    for (tick, rate, input) in [
        ("1", "1", "1\tclinic\n3\tmarket-east\n"),
        ("0", "0.75", "1\tclinic\n3\tmarket-east\n"),
        ("0", "1", "1\tclinic\n3\tclinic\n"),
        ("0", "1", "1\tclinic\n999\tmarket-east\n"),
        ("0", "1", "1\tclinic\n3\tmarket-east\n3\tclinic\n"),
    ] {
        let result = call(tick, rate, input);
        assert!(
            !result.status.success() && result.stdout.is_empty(),
            "{result:?}"
        );
        assert_eq!(fs::read(&path).unwrap(), frozen);
    }
    drop(native);
    let valid = "1\tclinic\n3\tmarket-east\n";
    let applied = call("0", "1", valid);
    assert!(applied.status.success(), "{applied:?}");
    let applied = String::from_utf8(applied.stdout).unwrap();
    assert!(applied.contains(r#""outcome":"applied","geometry":"east","tick":1"#));
    let mut restarted = NavigationSession::open_historical(&path, layout).unwrap();
    let initial = restarted.observe_published_frontier(1, &pairs).unwrap();
    assert_eq!(
        restarted
            .advance_frontier_pair(record, 0, NavigationSpeed::Normal, pairs)
            .unwrap(),
        CommandOutcome::Replayed(initial),
    );
    restarted
        .edit_capacity("paired-frontier-capacity", clinic, 0)
        .unwrap();
    restarted
        .advance_exact_step("paired-frontier-next", 1, NavigationSpeed::Normal)
        .unwrap();
    drop(restarted);
    let later = fs::read(&path).unwrap();

    let replayed = call("0", "1", valid);
    assert!(replayed.status.success(), "{replayed:?}");
    assert_eq!(
        String::from_utf8(replayed.stdout).unwrap(),
        applied.replace("applied", "replayed")
    );
    let swapped = call("0", "1", "3\tmarket-east\n1\tclinic\n");
    assert!(!swapped.status.success() && swapped.stdout.is_empty());
    assert_eq!(fs::read(&path).unwrap(), later);

    let corrupted_path = dir.join("relabelled");
    let mut forged = decode_v2(&later).unwrap();
    let mut receipts = forged.receipts.snapshot();
    // Alter the second record's resident without changing the enclosing tick.
    // Response: 16-byte shared header followed by two 29-byte rows.
    receipts[0].response[45..47].copy_from_slice(&2_u16.to_le_bytes());
    forged.receipts.restore(receipts).unwrap();
    fs::write(&corrupted_path, encode_v2(&forged).unwrap()).unwrap();
    assert!(NavigationSession::open_historical(&corrupted_path, layout).is_err());
}
