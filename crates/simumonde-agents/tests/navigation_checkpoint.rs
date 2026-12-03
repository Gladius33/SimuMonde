#![cfg(feature = "navigation")]

use simumonde_agents::admission::{QueueError, Request};
use simumonde_agents::mobility::{MobilityError, MobilityWorld, NavigationCheckpointError};
use simumonde_agents::movement::MovementError;
use simumonde_agents::occupancy::{AdmissionCheckpoint, OccupancyError, Rectangle};
use simumonde_agents::road::RoadNetwork;
use simumonde_agents::{LegacyPopulation, ROUTE_CAP};

fn fixtures() -> ([(Rectangle, u32); 2], [f32; 2]) {
    let seed = LegacyPopulation::new(4, 1).unwrap();
    let x = f64::from(seed.x()[0]);
    let y = f64::from(seed.y()[0]);
    (
        [
            (
                Rectangle {
                    x: x - 1.0,
                    y: y - 1.0,
                    width: 2.0,
                    height: 2.0,
                },
                3,
            ),
            (
                Rectangle {
                    x: 1500.0,
                    y: 1450.0,
                    width: 5.0,
                    height: 5.0,
                },
                2,
            ),
        ],
        [x as f32, y as f32],
    )
}

#[test]
fn restored_navigation_continues_bit_for_bit_and_rebuilds_derived_counts() {
    let (places, start) = fixtures();
    let mut source = MobilityWorld::new(4, 1, RoadNetwork::default(), &places).unwrap();
    source.set_observer(start.map(f64::from)).unwrap();
    source.set_goal(0, [start[0] + 30.0, start[1]]).unwrap();
    assert_eq!(
        source
            .mobility()
            .occupancy()
            .building_load(0)
            .unwrap()
            .occupants,
        1
    );
    source.step(0.5, 1.0).unwrap();
    source.step(0.125, 1.0).unwrap();
    assert!(source.mobility().population().x()[0] > start[0]);
    assert_eq!(
        source
            .mobility()
            .occupancy()
            .building_load(0)
            .unwrap()
            .occupants,
        0
    );
    assert!(source.moving()[0]);
    source.set_road_closed(8, 13, true).unwrap();
    source
        .restore_admission_checkpoint(&AdmissionCheckpoint {
            capacity_overrides: vec![(1, 4)],
            queues: vec![(
                1,
                vec![Request {
                    id: 2,
                    first: source.time(),
                    last: source.time(),
                }],
            )],
        })
        .unwrap();
    source.set_paused(true);
    let checkpoint = source.navigation_checkpoint();

    let mut reopened = MobilityWorld::new(4, 1, RoadNetwork::default(), &places).unwrap();
    reopened.restore_navigation_checkpoint(&checkpoint).unwrap();
    assert_eq!(reopened.navigation_checkpoint().agents, checkpoint.agents);
    assert_eq!(
        reopened
            .mobility()
            .occupancy()
            .building_load(0)
            .unwrap()
            .occupants,
        0
    );
    assert_eq!(
        reopened.mobility().grid().density(),
        source.mobility().grid().density()
    );
    assert_eq!(
        reopened.infrastructure_checkpoint(),
        checkpoint.infrastructure
    );
    assert_eq!(
        (reopened.time(), reopened.tick()),
        (checkpoint.time, checkpoint.tick)
    );
    assert_eq!(
        reopened.step(0.5, 1.0).unwrap(),
        source.step(0.5, 1.0).unwrap()
    );
    assert_eq!(reopened.tick(), checkpoint.tick);

    reopened.set_paused(false);
    source.set_paused(false);
    for elapsed in [0.125, 0.1, 0.5, 0.25, 0.375, 0.125] {
        assert_eq!(
            reopened.step(elapsed, 1.0).unwrap(),
            source.step(elapsed, 1.0).unwrap()
        );
        assert_eq!(
            reopened.navigation_checkpoint().agents,
            source.navigation_checkpoint().agents
        );
        assert_eq!(
            reopened.infrastructure_checkpoint(),
            source.infrastructure_checkpoint()
        );
    }
}

#[test]
fn bad_late_sections_or_rows_leave_navigation_and_infrastructure_unchanged() {
    let (places, start) = fixtures();
    let mut world = MobilityWorld::new(4, 1, RoadNetwork::default(), &places).unwrap();
    world.set_goal(0, [start[0] + 20.0, start[1]]).unwrap();
    world.step(0.5, 1.0).unwrap();
    let prior = world.navigation_checkpoint();
    let metrics = world.mobility().metrics();
    let grid = world.mobility().grid().density();
    let mut invalid = prior.clone();
    invalid.agents[0].position = start;
    invalid.agents[3].route_count = (ROUTE_CAP + 1) as u8;
    assert_eq!(
        world.restore_navigation_checkpoint(&invalid),
        Err(NavigationCheckpointError::Agent {
            slot: 3,
            reason: MovementError::Route
        })
    );

    let mut invalid = prior.clone();
    invalid.infrastructure.0.closed_edges.push((8, 13));
    invalid.infrastructure.1.capacity_overrides = vec![(1, 0)];
    invalid.infrastructure.1.queues.push((
        1,
        vec![Request {
            id: 0,
            first: world.time(),
            last: world.time(),
        }],
    ));
    assert_eq!(
        world.restore_navigation_checkpoint(&invalid),
        Err(NavigationCheckpointError::Mobility(
            MobilityError::Occupancy(OccupancyError::Queue(QueueError::InvalidSnapshot))
        ))
    );
    let mut invalid = prior.clone();
    invalid.agents[0].last_update = prior.time + 0.1;
    assert_eq!(
        world.restore_navigation_checkpoint(&invalid),
        Err(NavigationCheckpointError::Agent {
            slot: 0,
            reason: MovementError::Time
        })
    );
    let mut invalid = prior.clone();
    invalid.configured_places[0].1 += 1;
    assert_eq!(
        world.restore_navigation_checkpoint(&invalid),
        Err(NavigationCheckpointError::Layout)
    );
    let after = world.navigation_checkpoint();
    assert_eq!(after.agents, prior.agents);
    assert_eq!(after.infrastructure, prior.infrastructure);
    assert_eq!((after.time, after.tick), (prior.time, prior.tick));
    assert_eq!(world.mobility().metrics(), metrics);
    assert_eq!(world.mobility().grid().density(), grid);
}
