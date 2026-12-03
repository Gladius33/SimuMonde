use super::*;
use crate::{admission::Request, road::RoadError};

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
        1,
    )];
    let mobility = Mobility::new(population, RoadNetwork::default(), &places).unwrap();
    let mut world = MobilityWorld::from_initial_mobility(mobility);
    world.set_goal(0, [700.0, 690.0]).unwrap();
    world.set_observer([0.0, 690.0]).unwrap();
    world
}

fn closing() -> [RoadClosureEdit; 2] {
    [
        RoadClosureEdit {
            endpoints: (1, 0),
            closed: true,
        },
        RoadClosureEdit {
            endpoints: (8, 13),
            closed: true,
        },
    ]
}

#[test]
fn scheduled_trip_stops_for_road_work_and_resumes_after_typed_restore() {
    let mut world = world();
    let open = world.road_closure_checkpoint();
    let queued = AdmissionCheckpoint {
        capacity_overrides: vec![],
        queues: vec![(
            0,
            vec![Request {
                id: 0,
                first: world.time(),
                last: world.time(),
            }],
        )],
    };
    world.restore_admission_checkpoint(&queued).unwrap();
    let starting = (world.time(), world.tick());
    assert_eq!(
        world.edit_road_closures(&closing()),
        Ok(RoadChange {
            changed: true,
            replanned: 1
        })
    );
    assert_eq!(
        world.road_closure_checkpoint().closed_edges,
        [(0, 1), (8, 13)]
    );
    assert_eq!(world.admission_checkpoint(), queued);
    assert_eq!((world.time(), world.tick()), starting);
    assert_eq!(world.mobility().population().route_count(), [255]);
    assert_eq!(world.step(0.5, 1.0).unwrap().tick, 1);
    assert_eq!(world.mobility().population().x(), [0.0]);

    let after_step = (world.time(), world.tick());
    let queues = world.admission_checkpoint();
    assert_eq!(
        world.restore_road_closures(&open),
        Ok(RoadChange {
            changed: true,
            replanned: 1
        })
    );
    assert_eq!((world.time(), world.tick()), after_step);
    assert_eq!(world.admission_checkpoint(), queues);
    assert_eq!(world.mobility().population().route_count(), [2]);
    for _ in 0..4 {
        world.step(0.5, 1.0).unwrap();
    }
    assert!(world.mobility().population().x()[0] > 0.0);
    assert_eq!(world.road_closure_checkpoint(), open);
}

#[test]
fn invalid_scheduled_restore_preserves_clock_roads_and_warm_paths() {
    let mut world = world();
    world.edit_road_closures(&closing()).unwrap();
    world.step(0.5, 1.0).unwrap();
    let before = world.road_closure_checkpoint();
    let counts = world.mobility().population().route_count().to_vec();
    let queues = world.admission_checkpoint();
    let clock = (world.time(), world.tick());
    let mut invalid = before.clone();
    invalid.closed_edges.push((13, 8));
    assert_eq!(
        world.restore_road_closures(&invalid),
        Err(ScheduleError::Mobility(MobilityError::Road(
            RoadError::DuplicateEdge
        )))
    );
    assert_eq!(world.road_closure_checkpoint(), before);
    assert_eq!(world.mobility().population().route_count(), counts);
    assert_eq!(world.admission_checkpoint(), queues);
    assert_eq!((world.time(), world.tick()), clock);
    assert_eq!(
        world.restore_road_closures(&before),
        Ok(RoadChange {
            changed: false,
            replanned: 0
        })
    );
}
