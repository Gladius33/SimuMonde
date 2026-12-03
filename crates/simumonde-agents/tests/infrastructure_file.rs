#![cfg(feature = "navigation")]

use simumonde_agents::admission::Request;
use simumonde_agents::mobility::infrastructure_codec::{
    InfrastructureBounds, InfrastructureCodecError, InfrastructureFileError, encode,
};
use simumonde_agents::mobility::{MobilityWorld, RoadChange};
use simumonde_agents::occupancy::{AdmissionCheckpoint, Rectangle};
use simumonde_agents::road::RoadNetwork;
use simumonde_core::command_checkpoint::{self, CheckpointError};
use simumonde_core::command_receipts::CommandReceipts;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn create() -> Self {
        let root = std::env::temp_dir();
        loop {
            let path = root.join(format!(
                "simu-infra-{}-{}",
                std::process::id(),
                TEMP_ID.fetch_add(1, Ordering::Relaxed)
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

fn world() -> MobilityWorld {
    let places = [(
        Rectangle {
            x: 1500.0,
            y: 1450.0,
            width: 10.0,
            height: 10.0,
        },
        3,
    )];
    let mut world = MobilityWorld::new(2, 1, RoadNetwork::default(), &places).unwrap();
    let x = world.mobility().population().x()[0];
    let y = world.mobility().population().y()[0];
    world.set_goal(0, [x + 25.0, y]).unwrap();
    world.set_observer([f64::from(x), f64::from(y)]).unwrap();
    world
}

#[test]
fn replacing_a_file_and_recovering_resumes_a_real_scheduled_trip() {
    let directory = Scratch::create();
    let path = directory.0.join("infrastructure.sm");
    let mut world = world();
    world.set_road_closed(1, 2, true).unwrap();
    world.set_building_limit(0, 0).unwrap();
    world.save_infrastructure_file(&path).unwrap();

    world.set_road_closed(1, 2, false).unwrap();
    let expected_admission = AdmissionCheckpoint {
        capacity_overrides: vec![(0, 2)],
        queues: vec![(
            0,
            vec![Request {
                id: 1,
                first: world.time(),
                last: world.time(),
            }],
        )],
    };
    world
        .restore_admission_checkpoint(&expected_admission)
        .unwrap();
    let latest = world.infrastructure_checkpoint();
    world.save_infrastructure_file(&path).unwrap();
    assert_eq!(&fs::read(&path).unwrap()[..8], b"SMCMIT02");
    assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
    // Inspect the persisted file from another world with the same layout and
    // authoritative population positions. The file doesn't replace either.
    let mut resumed = self::world();
    resumed.set_road_closed(1, 2, true).unwrap();
    resumed.set_building_limit(0, 0).unwrap();
    let clock = (resumed.time(), resumed.tick());
    let positions = resumed.mobility().population().x().to_vec();
    let change = resumed.recover_infrastructure_file(&path).unwrap();
    assert!(change.changed);
    assert_eq!(resumed.infrastructure_checkpoint(), latest);
    assert_eq!((resumed.time(), resumed.tick()), clock);
    assert_eq!(resumed.mobility().population().x(), positions);
    assert_eq!(
        resumed.recover_infrastructure_file(&path).unwrap(),
        RoadChange {
            changed: false,
            replanned: 0
        }
    );
    resumed.step(0.5, 1.0).unwrap();
    assert!(resumed.mobility().population().x()[0] > positions[0]);
}

#[test]
fn corrupted_unrelated_and_invalid_world_files_leave_live_infrastructure_intact() {
    let directory = Scratch::create();
    let path = directory.0.join("infrastructure.sm");
    let mut world = world();
    world.set_road_closed(1, 2, true).unwrap();
    let checkpoint = world.infrastructure_checkpoint();
    let clock = (world.time(), world.tick());
    let routes = world.mobility().population().route_nodes().to_vec();
    world.save_infrastructure_file(&path).unwrap();
    let bound_file = command_checkpoint::load(&path).unwrap();
    let payload_offset = bound_file
        .state
        .windows(8)
        .position(|bytes| bytes == b"SMINFRA1")
        .unwrap();
    let mut raw = fs::read(&path).unwrap();
    raw[12] ^= 1;
    fs::write(&path, raw).unwrap();
    assert!(matches!(
        world.recover_infrastructure_file(&path),
        Err(InfrastructureFileError::Storage(
            CheckpointError::ChecksumMismatch
        ))
    ));

    let empty = CommandReceipts::default();
    command_checkpoint::save(&path, b"unrelated clock state", &empty).unwrap();
    assert!(matches!(
        world.recover_infrastructure_file(&path),
        Err(InfrastructureFileError::Codec(
            InfrastructureCodecError::Format
        ))
    ));

    let bounds = InfrastructureBounds {
        places: 1,
        population: 2,
        now: world.time() + 1.0,
    };
    let mut future = checkpoint.clone();
    future.0.closed_edges.clear();
    future.1.queues.push((
        0,
        vec![Request {
            id: 1,
            first: world.time(),
            last: bounds.now,
        }],
    ));
    let mut bound_future = bound_file.state[..payload_offset].to_vec();
    bound_future.extend_from_slice(&encode(&future, bounds).unwrap());
    command_checkpoint::save(&path, &bound_future, &empty).unwrap();
    assert!(matches!(
        world.recover_infrastructure_file(&path),
        Err(InfrastructureFileError::Codec(
            InfrastructureCodecError::Admission
        ))
    ));

    let mut receipts = CommandReceipts::default();
    receipts
        .record_success("sample-command-a", [0; 32], Vec::new())
        .unwrap();
    command_checkpoint::save(&path, &encode(&checkpoint, bounds).unwrap(), &receipts).unwrap();
    assert!(matches!(
        world.recover_infrastructure_file(&path),
        Err(InfrastructureFileError::UnexpectedReceipts)
    ));
    assert_eq!(world.infrastructure_checkpoint(), checkpoint);
    assert_eq!(world.mobility().population().route_nodes(), routes);
    assert_eq!((world.time(), world.tick()), clock);
}

#[test]
fn binds_exact_layout_order_defaults_and_receiving_timeline() {
    let directory = Scratch::create();
    let path = directory.0.join("bound.sm");
    let a = Rectangle {
        x: -0.0,
        y: 1.0,
        width: 10.0,
        height: 10.0,
    };
    let b = Rectangle { x: 30.0, ..a };
    let places = [(a, 3), (b, 4)];
    let new = |seed, places: &[(Rectangle, u32)]| {
        MobilityWorld::new(2, seed, RoadNetwork::default(), places).unwrap()
    };
    let mut writer = new(7, &places);
    writer.set_building_limit(0, 0).unwrap();
    writer.set_road_closed(1, 2, true).unwrap();
    writer.save_infrastructure_file(&path).unwrap();

    for mismatch in [
        [(Rectangle { width: 11.0, ..a }, 3), (b, 4)],
        [(b, 4), (a, 3)],
        [(a, 9), (b, 4)],
    ] {
        let mut reader = new(7, &mismatch);
        let before = reader.infrastructure_checkpoint();
        assert!(matches!(
            reader.recover_infrastructure_file(&path),
            Err(InfrastructureFileError::LayoutMismatch)
        ));
        assert_eq!(reader.infrastructure_checkpoint(), before);
    }

    let mut different_seed = new(8, &places);
    assert!(matches!(
        different_seed.recover_infrastructure_file(&path),
        Err(InfrastructureFileError::TimelineMismatch)
    ));
    let mut later_tick = new(7, &places);
    later_tick.step(0.0, 1.0).unwrap();
    assert_eq!(later_tick.time(), writer.time());
    assert_ne!(later_tick.tick(), writer.tick());
    assert!(matches!(
        later_tick.recover_infrastructure_file(&path),
        Err(InfrastructureFileError::TimelineMismatch)
    ));
    // Equal tick with different time also fails. Neither clock is restored.
    writer.step(0.5, 1.0).unwrap();
    writer.save_infrastructure_file(&path).unwrap();
    assert_eq!(writer.tick(), later_tick.tick());
    assert_ne!(writer.time(), later_tick.time());
    assert!(matches!(
        later_tick.recover_infrastructure_file(&path),
        Err(InfrastructureFileError::TimelineMismatch)
    ));

    let mut compatible = new(7, &[(Rectangle { x: 0.0, ..a }, 3), (b, 4)]);
    compatible.step(0.5, 1.0).unwrap();
    let positions = compatible.mobility().population().x().to_vec();
    assert!(
        compatible
            .recover_infrastructure_file(&path)
            .unwrap()
            .changed
    );
    assert_eq!(
        compatible.infrastructure_checkpoint(),
        writer.infrastructure_checkpoint()
    );
    assert_eq!(compatible.mobility().population().x(), positions);
}

#[test]
fn unbound_v1_is_explicitly_rejected_but_remains_available_to_trusted_migration() {
    use simumonde_agents::mobility::infrastructure_codec::decode;
    let directory = Scratch::create();
    let path = directory.0.join("legacy.sm");
    let mut writer = world();
    writer.set_road_closed(1, 2, true).unwrap();
    let trusted = writer.infrastructure_checkpoint();
    let bounds = InfrastructureBounds {
        places: 1,
        population: 2,
        now: writer.time(),
    };
    command_checkpoint::save(
        &path,
        &encode(&trusted, bounds).unwrap(),
        &CommandReceipts::default(),
    )
    .unwrap();

    let mut reader = world();
    let before = reader.infrastructure_checkpoint();
    assert!(matches!(
        reader.recover_infrastructure_file(&path),
        Err(InfrastructureFileError::UnboundLegacy)
    ));
    assert_eq!(reader.infrastructure_checkpoint(), before);

    // Where provenance is independently known (here the writer is the test),
    // callers may upgrade using unchanged public V1 codec and typed restore.
    let old = command_checkpoint::load(&path).unwrap();
    reader
        .restore_infrastructure_checkpoint(&decode(&old.state, bounds).unwrap())
        .unwrap();
    reader.save_infrastructure_file(&path).unwrap();
    let mut reopened = world();
    assert!(reopened.recover_infrastructure_file(&path).unwrap().changed);
    assert_eq!(reopened.infrastructure_checkpoint(), trusted);
}
