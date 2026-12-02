#![cfg(feature = "navigation")]

use simumonde_agents::LegacyPopulation;
use simumonde_agents::mobility::{MobilityError, MobilityWorld, ScheduleError};
use simumonde_agents::occupancy::{BuildingLoad, Occupancy, OccupancyError, Rectangle};
use simumonde_agents::road::RoadNetwork;

#[test]
fn restored_override_does_not_replace_the_configured_default() {
    let place = Rectangle {
        x: 10.0,
        y: 10.0,
        width: 10.0,
        height: 10.0,
    };
    let mut before = Occupancy::new(&[(place, 2)]).unwrap();
    before.set_limit(0, 0).unwrap();
    let snapshot = before.checkpoint();
    let mut restored = Occupancy::new(&[(place, 2)]).unwrap();
    restored
        .restore_checkpoint(&snapshot, &[15.0], &[15.0], 0.0)
        .unwrap();

    let inside = [15.0, 15.0];
    let outside = [0.0, 15.0];
    assert_eq!(
        restored.building_load(0),
        Some(BuildingLoad {
            capacity: 0,
            occupants: 1,
            over_capacity: 1
        })
    );
    assert!(!restored.allows(outside, inside).unwrap());
    assert!(restored.allows(inside, outside).unwrap());
    assert_eq!(restored.reset_limit(1), Err(OccupancyError::Place));
    assert_eq!(restored.checkpoint(), snapshot);
    restored.reset_limit(0).unwrap();
    assert_eq!(
        restored.building_load(0),
        Some(BuildingLoad {
            capacity: 2,
            occupants: 1,
            over_capacity: 0
        })
    );
    assert!(restored.allows(outside, inside).unwrap());
}

#[test]
fn scheduled_reset_can_close_a_building_whose_default_is_zero() {
    let population = LegacyPopulation::new(1, 1).unwrap();
    let [x, y] = [population.x()[0], population.y()[0]].map(f64::from);
    let place = Rectangle {
        x: x + 1.0,
        y: y - 10.0,
        width: 10.0,
        height: 20.0,
    };
    let mut world = MobilityWorld::new(1, 1, RoadNetwork::default(), &[(place, 0)]).unwrap();
    world.set_building_limit(0, 1).unwrap();
    let outside = [x, y];
    let inside = [x + 5.0, y];
    assert!(
        world
            .mobility()
            .occupancy()
            .allows(outside, inside)
            .unwrap()
    );
    assert_eq!(
        world.reset_building_limit(1),
        Err(ScheduleError::Mobility(MobilityError::Occupancy(
            OccupancyError::Place
        ))),
    );
    world.reset_building_limit(0).unwrap();
    assert!(
        !world
            .mobility()
            .occupancy()
            .allows(outside, inside)
            .unwrap()
    );
}
