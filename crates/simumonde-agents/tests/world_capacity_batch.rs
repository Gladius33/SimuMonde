#![cfg(feature = "navigation")]

use simumonde_agents::LegacyPopulation;
use simumonde_agents::admission::Request;
use simumonde_agents::mobility::{MobilityError, MobilityWorld, ScheduleError};
use simumonde_agents::occupancy::{
    AdmissionCheckpoint, BuildingLoad, CapacityChange, OccupancyError, Rectangle,
};
use simumonde_agents::road::RoadNetwork;

fn queued_world() -> (MobilityWorld, AdmissionCheckpoint) {
    let population = LegacyPopulation::new(2, 1).unwrap();
    let x = f64::from(population.x()[0]);
    let y = f64::from(population.y()[0]);
    let place = Rectangle {
        x: x - 1.0,
        y: y - 1.0,
        width: 2.0,
        height: 2.0,
    };
    assert!(!place.contains([f64::from(population.x()[1]), f64::from(population.y()[1])]));
    let mut world = MobilityWorld::new(
        2,
        1,
        RoadNetwork::default(),
        &[(place, 1), (place, 2), (place, 1)],
    )
    .unwrap();
    let request = Request {
        id: 1,
        first: world.time() - 2.0,
        last: world.time() - 1.0,
    };
    let state = AdmissionCheckpoint {
        capacity_overrides: vec![(1, 1)],
        queues: vec![(0, vec![request]), (1, vec![request]), (2, vec![request])],
    };
    world.restore_admission_checkpoint(&state).unwrap();
    (world, state)
}

#[test]
fn a_late_invalid_or_duplicate_edit_does_not_close_a_live_world_building() {
    let (mut world, saved) = queued_world();
    let counts = world.mobility().occupancy().counts().collect::<Vec<_>>();
    let diagnostics = world.admission_diagnostics(1.0).unwrap();
    let clock = (world.time(), world.tick());
    for (later, error) in [
        (CapacityChange::Reset { place: 3 }, OccupancyError::Place),
        (
            CapacityChange::Reset { place: 0 },
            OccupancyError::DuplicatePlace,
        ),
    ] {
        assert_eq!(
            world.change_building_limits(&[CapacityChange::Set { place: 0, limit: 0 }, later]),
            Err(ScheduleError::Mobility(MobilityError::Occupancy(error)))
        );
        assert_eq!(world.admission_checkpoint(), saved);
        assert_eq!(world.admission_diagnostics(1.0).unwrap(), diagnostics);
        assert_eq!(
            world.mobility().occupancy().counts().collect::<Vec<_>>(),
            counts
        );
        assert_eq!((world.time(), world.tick()), clock);
    }
}

#[test]
fn edit_batch_closes_only_its_queue_and_restores_another_buildings_default() {
    let (mut world, saved) = queued_world();
    let before_x = world.mobility().population().x().to_vec();
    let before_y = world.mobility().population().y().to_vec();
    world
        .change_building_limits(&[
            CapacityChange::Set { place: 0, limit: 0 },
            CapacityChange::Reset { place: 1 },
        ])
        .unwrap();
    assert_eq!(
        world.admission_checkpoint(),
        AdmissionCheckpoint {
            capacity_overrides: vec![(0, 0)],
            queues: saved.queues[1..].to_vec()
        }
    );
    let occupancy = world.mobility().occupancy();
    assert_eq!(occupancy.counts().collect::<Vec<_>>(), [1, 1, 1]);
    assert_eq!(
        occupancy.building_load(0),
        Some(BuildingLoad {
            capacity: 0,
            occupants: 1,
            over_capacity: 1
        })
    );
    assert_eq!(
        occupancy.building_load(1),
        Some(BuildingLoad {
            capacity: 2,
            occupants: 1,
            over_capacity: 0
        })
    );
    assert_eq!(occupancy.waiting_places(1).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(world.mobility().population().x(), before_x);
    assert_eq!(world.mobility().population().y(), before_y);
}
