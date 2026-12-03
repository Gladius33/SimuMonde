#![cfg(feature = "navigation")]

use simumonde_agents::occupancy::{
    BuildingLoad, CapacityChange, Occupancy, OccupancyError, Rectangle,
};

fn occupied_places() -> Occupancy {
    let places = [10.0, 40.0, 70.0].map(|x| {
        (
            Rectangle {
                x,
                y: 10.0,
                width: 10.0,
                height: 10.0,
            },
            1,
        )
    });
    let mut occupancy = Occupancy::new(&places).unwrap();
    for x in [15.0, 45.0, 75.0] {
        occupancy.moved([0.0, 0.0], [x, 15.0]).unwrap();
        assert!(!occupancy.admit(7, [x, 0.0], [x, 15.0], 10.0).unwrap());
    }
    occupancy
}

#[test]
fn rejects_bad_and_duplicate_places_without_clearing_or_renewing_queues() {
    let mut occupancy = occupied_places();
    let before = occupancy.admission_checkpoint();
    let close = CapacityChange::Set { place: 0, limit: 0 };

    assert_eq!(
        occupancy.change_limits(&[close, CapacityChange::Reset { place: 3 }]),
        Err(OccupancyError::Place)
    );
    assert_eq!(
        occupancy.change_limits(&[close, CapacityChange::Reset { place: 0 }]),
        Err(OccupancyError::DuplicatePlace)
    );
    assert_eq!(occupancy.change_limits(&[]), Ok(()));
    assert_eq!(occupancy.admission_checkpoint(), before);
    assert_eq!(occupancy.counts().collect::<Vec<_>>(), [1, 1, 1]);
    assert_eq!(occupancy.waiting_places(7).collect::<Vec<_>>(), [0, 1, 2]);
}

#[test]
fn applies_sparse_changes_and_only_evicts_queues_of_closed_places() {
    let mut occupancy = occupied_places();
    occupancy.set_limit(2, 5).unwrap();
    let unchanged_queue = occupancy.queue(1).unwrap().requests().collect::<Vec<_>>();
    occupancy
        .change_limits(&[
            CapacityChange::Reset { place: 2 },
            CapacityChange::Set { place: 0, limit: 0 },
        ])
        .unwrap();

    assert_eq!(
        occupancy.building_load(0),
        Some(BuildingLoad {
            capacity: 0,
            occupants: 1,
            over_capacity: 1,
        })
    );
    assert_eq!(occupancy.building_load(2).unwrap().capacity, 1);
    assert_eq!(
        occupancy.admission_checkpoint().capacity_overrides,
        [(0, 0)]
    );
    assert!(occupancy.queue(0).unwrap().is_empty());
    assert_eq!(
        occupancy.queue(1).unwrap().requests().collect::<Vec<_>>(),
        unchanged_queue
    );
    assert_eq!(occupancy.waiting_places(7).collect::<Vec<_>>(), [1, 2]);
    assert!(!occupancy.admit(8, [15.0, 0.0], [15.0, 15.0], 11.0).unwrap());
    assert!(!occupancy.has_waiting(8));
    occupancy.moved([15.0, 15.0], [15.0, 0.0]).unwrap();
    assert_eq!(occupancy.counts().collect::<Vec<_>>(), [0, 1, 1]);
    occupancy.cancel(7);
    assert!(occupancy.admission_checkpoint().queues.is_empty());
}
