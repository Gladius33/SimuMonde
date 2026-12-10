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
