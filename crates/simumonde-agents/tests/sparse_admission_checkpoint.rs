#![cfg(feature = "navigation")]

use simumonde_agents::admission::{QueueError, Request};
use simumonde_agents::mobility::MobilityWorld;
use simumonde_agents::occupancy::{AdmissionCheckpoint, Occupancy, OccupancyError, Rectangle};
use simumonde_agents::road::RoadNetwork;

const ROOM: Rectangle = Rectangle {
    x: 10.0,
    y: 10.0,
    width: 10.0,
    height: 10.0,
};

#[test]
fn sparse_checkpoint_preserves_defaults_queues_and_diagnostics_atomically() {
    let places = [(ROOM, 3), (Rectangle { x: 40.0, ..ROOM }, 9)];
    let mut before = Occupancy::new(&places).unwrap();
    before.set_limit(0, 1).unwrap();
    let x = [15.0, 0.0, 0.0];
    let y = [15.0; 3];
    before.moved([0.0, 15.0], [15.0, 15.0]).unwrap();
    assert!(!before.admit(1, [0.0, 15.0], [15.0, 15.0], 10.0).unwrap());
    let saved = before.admission_checkpoint();
    assert_eq!(saved.capacity_overrides, [(0, 1)]);
    assert_eq!(
        saved.queues,
        [(
            0,
            vec![Request {
                id: 1,
                first: 10.0,
                last: 10.0
            }]
        )]
    );

    let mut restored = Occupancy::new(&places).unwrap();
    restored
        .restore_admission_checkpoint(&saved, &x, &y, 110.0)
        .unwrap();
    assert_eq!(restored.admission_checkpoint(), saved);
    assert_eq!(
        restored.waiting_report(110.0, 50.0).unwrap(),
        before.waiting_report(110.0, 50.0).unwrap()
    );
    assert_eq!(restored.building_load(1).unwrap().capacity, 9);
    for invalid in [
        AdmissionCheckpoint {
            capacity_overrides: vec![(0, 1), (0, 2)],
            ..saved.clone()
        },
        AdmissionCheckpoint {
            capacity_overrides: vec![(0, 0)],
            ..saved.clone()
        },
        AdmissionCheckpoint {
            queues: vec![saved.queues[0].clone(), saved.queues[0].clone()],
            ..saved.clone()
        },
    ] {
        assert_eq!(
            restored.restore_admission_checkpoint(&invalid, &x, &y, 110.0),
            Err(OccupancyError::Queue(QueueError::InvalidSnapshot))
        );
        assert_eq!(restored.admission_checkpoint(), saved);
    }
    restored
        .restore_admission_checkpoint(&AdmissionCheckpoint::default(), &x, &y, 110.0)
        .unwrap();
    assert_eq!(restored.building_load(0).unwrap().capacity, 3);
    assert_eq!(restored.building_load(0).unwrap().occupants, 1);
    assert!(!restored.has_waiting(1));
}

#[test]
fn scheduled_admission_restore_does_not_change_the_clock_or_population() {
    let mut world = MobilityWorld::new(1, 1, RoadNetwork::default(), &[(ROOM, 7)]).unwrap();
    let positions = world.mobility().population().x().to_vec();
    let (time, tick) = (world.time(), world.tick());
    world.set_building_limit(0, 0).unwrap();
    let closed = world.admission_checkpoint();
    world.reset_building_limit(0).unwrap();
    world.restore_admission_checkpoint(&closed).unwrap();
    assert_eq!(world.admission_checkpoint(), closed);
    assert_eq!((world.time(), world.tick()), (time, tick));
    assert_eq!(world.mobility().population().x(), positions);
    assert_eq!(world.admission_diagnostics(1.0).unwrap()[0].available, 0);
}
