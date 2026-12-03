use super::*;
use crate::{
    admission::{QueueError, Request},
    occupancy::OccupancyError,
    road::RoadError,
};

fn world() -> MobilityWorld {
    let mut population = LegacyPopulation::new(1, 1).unwrap();
    population.x[0] = 0.0;
    population.y[0] = 690.0;
    let places = [(
        Rectangle {
            x: 200.0,
            y: 1200.0,
            width: 10.0,
            height: 10.0,
        },
        3,
    )];
    let mobility = Mobility::new(population, RoadNetwork::default(), &places).unwrap();
    let mut world = MobilityWorld::from_initial_mobility(mobility);
    world.set_goal(0, [700.0, 690.0]).unwrap();
    world.set_observer([0.0, 690.0]).unwrap();
    world
}

#[test]
fn restores_road_and_admission_together_before_resuming_a_scheduled_trip() {
    let mut world = world();
    let queue = AdmissionCheckpoint {
        capacity_overrides: vec![(0, 2)],
        queues: vec![(
            0,
            vec![Request {
                id: 0,
                first: world.time(),
                last: world.time(),
            }],
        )],
    };
    world.restore_admission_checkpoint(&queue).unwrap();
    let saved = world.infrastructure_checkpoint();

    world.set_road_closed(0, 1, true).unwrap();
    world.set_building_limit(0, 0).unwrap();
    world.step(0.5, 1.0).unwrap();
    assert_eq!(world.mobility().population().x(), [0.0]);
    assert!(world.admission_checkpoint().queues.is_empty());
    let clock = (world.time(), world.tick());
    assert_eq!(
        world.restore_infrastructure_checkpoint(&saved),
        Ok(RoadChange {
            changed: true,
            replanned: 1
        })
    );
    assert_eq!(world.infrastructure_checkpoint(), saved);
    assert_eq!(
        world
            .mobility()
            .occupancy()
            .waiting_places(0)
            .collect::<Vec<_>>(),
        [0]
    );
    assert_eq!((world.time(), world.tick()), clock);
    assert_eq!(world.mobility().population().x(), [0.0]);
    assert_eq!(world.mobility().population().y(), [690.0]);
    world.step(0.5, 1.0).unwrap();
    assert!(world.mobility().population().x()[0] > 0.0);
}

#[test]
fn malformed_second_section_leaves_road_routes_and_queues_unpublished() {
    let mut world = world();
    let mut saved = world.infrastructure_checkpoint();
    world.set_road_closed(0, 1, true).unwrap();
    let before = world.infrastructure_checkpoint();
    let route_count = world.mobility().population().route_count().to_vec();
    let clock = (world.time(), world.tick());
    saved.1.capacity_overrides = vec![(0, 0)];
    saved.1.queues = vec![(
        0,
        vec![Request {
            id: 0,
            first: world.time(),
            last: world.time(),
        }],
    )];
    assert_eq!(
        world.restore_infrastructure_checkpoint(&saved),
        Err(ScheduleError::Mobility(MobilityError::Occupancy(
            OccupancyError::Queue(QueueError::InvalidSnapshot)
        )))
    );
    assert_eq!(world.infrastructure_checkpoint(), before);
    assert_eq!(world.mobility().population().route_count(), route_count);
    assert_eq!((world.time(), world.tick()), clock);

    // In the other direction, a valid admission candidate cannot leak if the
    // road section rejects duplicate undirected entries.
    saved.0.closed_edges = vec![(0, 1), (1, 0)];
    saved.1.capacity_overrides = vec![(0, 2)];
    assert_eq!(
        world.restore_infrastructure_checkpoint(&saved),
        Err(ScheduleError::Mobility(MobilityError::Road(
            RoadError::DuplicateEdge
        )))
    );
    assert_eq!(world.infrastructure_checkpoint(), before);
    assert_eq!(world.mobility().population().route_count(), route_count);
}
