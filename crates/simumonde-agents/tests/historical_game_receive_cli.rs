#![cfg(feature = "legacy-full")]

use simumonde_agents::{
    decision_transaction::{DecisionPlaces, Place},
    mobility::{ClinicWorld, DecisionFrame, MobilityWorld},
    road::RoadNetwork,
};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const LAYOUT: &str = "simumonde-historical-game-layout-v1\nagents 2\nvenue 100 100 40 40\n";

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir();
        for _ in 0..128 {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!(
                "simumonde-game-cli-{}-{time}-{id}",
                std::process::id()
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not create receiver test directory: {error}"),
            }
        }
        panic!("could not allocate a unique receiver test directory");
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn run(source: &Path, output: &Path, layout: &str) -> Output {
    invoke(&[source.as_os_str(), output.as_os_str()], layout)
}
fn invoke(args: &[&std::ffi::OsStr], layout: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-historical-game-receive"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(layout.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn historical_game_receiver_public_binary_replays_embedded_step_and_refuses_clobber() {
    let dir = Scratch::new();
    let plan = dir.0.join("planned.bin");
    let baseline = dir.0.join("reference.bin");
    let output = dir.0.join("new.bin");
    let place = Place {
        x: 100.0,
        y: 100.0,
        width: 40.0,
        height: 40.0,
    };
    let frame = DecisionFrame {
        places: DecisionPlaces {
            workplace: None,
            clinic: Some(place),
            food: None,
            park: place,
            has_admission_request: false,
            alternative_market_exists: false,
            selected_market_changed: false,
        },
        current_market: place,
        market_open: false,
        market_has_stock: false,
        market_accessible: false,
        food_waiting: false,
    };
    let frozen = {
        let world = MobilityWorld::new(2, 55, RoadNetwork::default(), &[]).unwrap();
        let mut game = ClinicWorld::new(world, place, 3).unwrap();
        game.step(0.125, 1.0, &[frame; 2], &mut Vec::new()).unwrap();
        game.create_planned_service_continuation(&plan, 0.125, 1.0, &[frame; 2])
            .unwrap();
        game.step(0.125, 1.0, &[frame; 2], &mut Vec::new()).unwrap();
        game.create_service_continuation(&baseline).unwrap();
        std::fs::read(&plan).unwrap()
    };

    let denied = run(&plan, &output, &LAYOUT.replace("agents 2", "agents 3"));
    assert!(!denied.status.success() && denied.stdout.is_empty() && !output.exists());
    let denied = run(&plan, &output, &LAYOUT.replace("100 100", "NaN 100"));
    assert!(!denied.status.success() && denied.stdout.is_empty() && !output.exists());
    let result = run(&plan, &output, LAYOUT);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8_lossy(&result.stdout)
            .contains(r#""scope":"one-historical-game-step","tick":2"#)
    );
    let published = std::fs::read(&output).unwrap();
    assert_eq!(published, std::fs::read(baseline).unwrap());
    assert!(!run(&plan, &output, LAYOUT).status.success());
    assert!(!run(&plan, &plan, LAYOUT).status.success());
    assert_eq!(std::fs::read(output).unwrap(), published);
    assert_eq!(std::fs::read(plan).unwrap(), frozen);
}

#[test]
fn historical_game_author_and_receiver_complete_an_exact_offline_round_trip() {
    let dir = Scratch::new();
    let source = dir.0.join("original.bin");
    let perfect_plan = dir.0.join("rust-plan.bin");
    let plan = dir.0.join("new-plan.bin");
    let decisions = dir.0.join("decisions.txt");
    let output = dir.0.join("result.bin");
    let uninterrupted = dir.0.join("native.bin");
    let venue = Place {
        x: 100.0,
        y: 100.0,
        width: 40.0,
        height: 40.0,
    };
    let park = Place {
        x: 25.0,
        y: 25.0,
        width: 10.0,
        height: 10.0,
    };
    let market = Place {
        x: 45.0,
        y: 25.0,
        width: 10.0,
        height: 10.0,
    };
    let rect = |p: Place| simumonde_agents::occupancy::Rectangle {
        x: p.x,
        y: p.y,
        width: p.width,
        height: p.height,
    };
    let layout = format!("{LAYOUT}place 25 25 10 10 3\nplace 45 25 10 10 2\n");
    let front = DecisionFrame {
        places: DecisionPlaces {
            workplace: None,
            clinic: Some(venue),
            food: None,
            park,
            has_admission_request: false,
            alternative_market_exists: false,
            selected_market_changed: false,
        },
        current_market: market,
        market_open: true,
        market_has_stock: true,
        market_accessible: false,
        food_waiting: false,
    };
    let back = DecisionFrame {
        places: DecisionPlaces {
            workplace: Some(park),
            ..front.places
        },
        ..front
    };
    let frames = [front, back];
    let world = MobilityWorld::new(
        2,
        55,
        RoadNetwork::default(),
        &[(rect(park), 3), (rect(market), 2)],
    )
    .unwrap();
    let mut original = ClinicWorld::new(world, venue, 3).unwrap();
    original.step(0.125, 1.0, &frames, &mut Vec::new()).unwrap();
    original.create_service_continuation(&source).unwrap();
    original
        .create_planned_service_continuation(&perfect_plan, 0.125, 1.0, &frames)
        .unwrap();
    original.step(0.125, 1.0, &frames, &mut Vec::new()).unwrap();
    original
        .create_service_continuation(&uninterrupted)
        .unwrap();
    let as_bytes = |p: &Path| std::fs::read(p).unwrap();
    let source_before = as_bytes(&source);

    let form = "simumonde-historical-game-plan-v1\nstep 0.125 1\nagent 1 - venue - 1 2 0 3\nagent 2 1 venue - 1 2 0 3\n";
    let author = |src: &Path, dest: &Path| {
        invoke(
            &[
                std::ffi::OsStr::new("--plan"),
                src.as_os_str(),
                dest.as_os_str(),
                decisions.as_os_str(),
            ],
            &layout,
        )
    };
    for invalid in [
        form.replace("agent 2", "agent 1"),
        form.replace("agent 2 1 venue", "agent 2 3 venue"),
        form.replace("step 0.125", "step NaN"),
        form.replace("0 3\n", "0 16\n"),
        format!("{form}agent 3 - venue - 1 2 0 3\n"),
        format!("{form}{}", " ".repeat(512)),
    ] {
        std::fs::write(&decisions, invalid).unwrap();
        let denied = author(&source, &plan);
        assert!(!denied.status.success() && denied.stdout.is_empty() && !plan.exists());
    }
    std::fs::write(&decisions, form).unwrap();
    assert!(!author(&source, &source).status.success());
    assert!(!author(&perfect_plan, &plan).status.success());
    let authored = author(&source, &plan);
    assert!(
        authored.status.success(),
        "{}",
        String::from_utf8_lossy(&authored.stderr)
    );
    assert_eq!(as_bytes(&plan), as_bytes(&perfect_plan));
    assert_eq!(as_bytes(&source), source_before);

    let received = run(&plan, &output, &layout);
    assert!(
        received.status.success(),
        "{}",
        String::from_utf8_lossy(&received.stderr)
    );
    assert_eq!(as_bytes(&output), as_bytes(&uninterrupted));
    assert_eq!(as_bytes(&plan), as_bytes(&perfect_plan));
}
