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
        let path = std::env::temp_dir().join(format!(
            "simumonde-game-cli-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn run(source: &Path, output: &Path, layout: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_simumonde-historical-game-receive"))
        .args([source, output])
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
