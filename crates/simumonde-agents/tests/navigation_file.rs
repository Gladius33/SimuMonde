#![cfg(feature = "navigation")]

use simumonde_agents::mobility::{MobilityWorld, NavigationCheckpointError, NavigationFileError};
use simumonde_agents::movement::MovementError;
use simumonde_agents::occupancy::Rectangle;
use simumonde_agents::road::RoadNetwork;
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-navigation-file-{}-{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("create test directory: {error}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const PLACE: Rectangle = Rectangle {
    x: 1500.0,
    y: 1450.0,
    width: 10.0,
    height: 10.0,
};

fn world() -> MobilityWorld {
    let mut world = MobilityWorld::new(2, 1, RoadNetwork::default(), &[(PLACE, 3)]).unwrap();
    let x = world.mobility().population().x()[0];
    let y = world.mobility().population().y()[0];
    world.set_goal(0, [x + 25.0, y]).unwrap();
    world.set_observer([f64::from(x), f64::from(y)]).unwrap();
    world
}

#[test]
fn latest_disk_snapshot_continues_the_same_trip_in_a_fresh_world() {
    let scratch = Scratch::new();
    let path = scratch.0.join("navigation.sm");
    let mut original = world();
    original.save_navigation_file(&path).unwrap();
    let initial = fs::read(&path).unwrap();
    original.step(0.5, 1.0).unwrap();
    original.step(0.125, 1.0).unwrap();
    original.set_building_limit(0, 0).unwrap();
    original.save_navigation_file(&path).unwrap();
    assert_ne!(fs::read(&path).unwrap(), initial);
    assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
    let framed = command_checkpoint::load(&path).unwrap();
    assert_eq!(&framed.state[..10], b"SMNAVD01\x01\x00");

    let mut loaded = world();
    assert_eq!(loaded.tick(), 0);
    loaded.recover_navigation_file(&path).unwrap();
    assert_eq!(
        loaded.navigation_checkpoint().agents,
        original.navigation_checkpoint().agents
    );
    assert_eq!(
        loaded.infrastructure_checkpoint(),
        original.infrastructure_checkpoint()
    );
    assert_eq!(
        (loaded.time(), loaded.tick()),
        (original.time(), original.tick())
    );
    for elapsed in [0.125, 0.1, 0.5, 0.25] {
        assert_eq!(
            loaded.step(elapsed, 1.0).unwrap(),
            original.step(elapsed, 1.0).unwrap()
        );
        assert_eq!(
            loaded.navigation_checkpoint().agents,
            original.navigation_checkpoint().agents
        );
    }
}

#[test]
fn malformed_disk_state_is_rejected_before_changing_the_receiver() {
    let scratch = Scratch::new();
    let path = scratch.0.join("navigation.sm");
    let mut saved = world();
    saved.step(0.5, 1.0).unwrap();
    saved.save_navigation_file(&path).unwrap();
    let frame = command_checkpoint::load(&path).unwrap();
    let mut receiver = world();
    let before = receiver.navigation_checkpoint();
    let mut invalid = frame.state.clone();
    invalid[43..47].copy_from_slice(&u32::MAX.to_le_bytes()); // place count
    command_checkpoint::save(&path, &invalid, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        receiver.recover_navigation_file(&path),
        Err(NavigationFileError::World(
            NavigationCheckpointError::Layout
        ))
    ));

    let mut invalid = frame.state.clone();
    invalid.push(0);
    command_checkpoint::save(&path, &invalid, &CommandReceipts::default()).unwrap();
    assert!(matches!(
        receiver.recover_navigation_file(&path),
        Err(NavigationFileError::Format)
    ));

    let mut invalid = frame.state.clone();
    invalid[95..99].copy_from_slice(&f32::NAN.to_le_bytes()); // first agent x
    command_checkpoint::save(&path, &invalid, &CommandReceipts::default()).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(matches!(
        receiver.recover_navigation_file(&path),
        Err(NavigationFileError::World(
            NavigationCheckpointError::Agent {
                slot: 0,
                reason: MovementError::Geometry
            }
        ))
    ));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(receiver.navigation_checkpoint().agents, before.agents);
    assert_eq!(receiver.infrastructure_checkpoint(), before.infrastructure);
    assert_eq!(
        (receiver.time(), receiver.tick()),
        (before.time, before.tick)
    );
}
