#![cfg(feature = "navigation")]

use simumonde_agents::LegacyPopulation;
use simumonde_agents::mobility::{MobilityError, MobilityWorld, ScheduleError};
use simumonde_agents::occupancy::{Occupancy, OccupancyError, Rectangle};
use simumonde_agents::road::RoadNetwork;

#[test]
fn scheduled_capacity_change_controls_entry_and_allows_occupants_to_leave() {
    let population = LegacyPopulation::new(1, 1).unwrap();
    let x = population.x()[0];
    let y = population.y()[0];
    let building = Rectangle {
        x: f64::from(x) + 1.0,
        y: f64::from(y) - 10.0,
        width: 10.0,
        height: 20.0,
    };
    let mut world = MobilityWorld::new(1, 1, RoadNetwork::default(), &[(building, 1)]).unwrap();
    world.set_observer([f64::from(x), f64::from(y)]).unwrap();
    world.set_goal(0, [x + 8.0, y]).unwrap();
    world.set_building_limit(0, 0).unwrap();
    assert_eq!(world.step(0.5, 1.0).unwrap().travelling, 0);
    assert_eq!(world.mobility().population().x(), &[x]);
    assert!(world.mobility().occupancy().queue(0).unwrap().is_empty());
    assert_eq!(
        world.set_building_limit(1, 5),
        Err(ScheduleError::Mobility(MobilityError::Occupancy(
            OccupancyError::Place
        )))
    );
    world.set_building_limit(0, 1).unwrap();
    assert_eq!(world.step(0.5, 1.0).unwrap().travelling, 1);
    assert_eq!(world.mobility().occupancy().counts().next(), Some(1));
    world.set_building_limit(0, 0).unwrap();
    world.set_goal(0, [x, y]).unwrap();
    assert_eq!(world.step(0.5, 1.0).unwrap().travelling, 1);
    assert_eq!(world.mobility().population().x(), &[x]);
    assert_eq!(world.mobility().occupancy().counts().next(), Some(0));
}

#[test]
fn sparse_gate_replays_overlapping_queues_and_late_closed_place() {
    let rectangle = Rectangle {
        x: 10.0,
        y: 10.0,
        width: 10.0,
        height: 10.0,
    };
    let mut places = vec![(rectangle, 5); 64];
    places[40].1 = 1;
    places[63] = (
        Rectangle {
            x: 17.0,
            ..rectangle
        },
        1,
    );
    let from = [0.0, 15.0];
    let inside_both = [18.0, 15.0];
    let beyond = [30.0, 15.0];

    let mut original = Occupancy::new(&places).unwrap();
    original.moved(from, inside_both).unwrap();
    assert!(!original.admit(0, from, beyond, 1.0).unwrap());
    assert_eq!(original.waiting_places(0).collect::<Vec<_>>(), [40, 63]);
    original.moved(inside_both, from).unwrap();
    original.set_limit(63, 0).unwrap();
    let snapshot = original.checkpoint();

    let mut replay = Occupancy::new(&places).unwrap();
    replay
        .restore_checkpoint(&snapshot, &[0.0; 3], &[15.0; 3], 1.0)
        .unwrap();
    for state in [&mut original, &mut replay] {
        assert_eq!(state.waiting_places(0).collect::<Vec<_>>(), [40]);
        assert!(!state.allows(from, beyond).unwrap());
        // Slot 0 has priority in 40. Closed place 63 still blocks its swept crossing.
        assert!(!state.admit(0, from, beyond, 2.0).unwrap());
        state.set_limit(63, 1).unwrap();
        assert!(state.allows(from, beyond).unwrap());
        assert!(!state.admit(1, from, beyond, 3.0).unwrap());
        assert!(state.admit(0, from, beyond, 3.0).unwrap());
        state.admitted(0, from, beyond).unwrap();
        assert!(state.admit(1, from, beyond, 4.0).unwrap());
        state.prune(5.0, 1.0).unwrap();
        assert!(state.admit(2, from, beyond, 5.0).unwrap());
        assert!(!state.has_waiting(1));
    }
    assert_eq!(original.checkpoint(), replay.checkpoint());
}
