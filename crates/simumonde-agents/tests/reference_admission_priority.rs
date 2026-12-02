#![cfg(feature = "navigation")]

use simumonde_agents::admission::Request;
use simumonde_agents::occupancy::{Occupancy, Rectangle};

const FIRST: Rectangle = Rectangle {
    x: 10.0,
    y: 10.0,
    width: 10.0,
    height: 10.0,
};

/// V0.4.126 inventory row 171: admission priority survives a slot opening,
/// including a later entrant polling before the queue head has moved.
#[test]
fn historical_admission_head_retains_priority_when_a_slot_opens() {
    let mut occupancy = Occupancy::new(&[(FIRST, 1)]).unwrap();
    let outside = [0.0, 15.0];
    let inside = [15.0, 15.0];

    occupancy.moved([0.0, 0.0], inside).unwrap();
    assert!(!occupancy.admit(9, outside, inside, 1.0).unwrap());
    assert!(!occupancy.admit(2, outside, inside, 2.0).unwrap());
    occupancy.moved(inside, outside).unwrap();
    assert!(!occupancy.admit(2, outside, inside, 3.0).unwrap());
    assert!(occupancy.admit(9, outside, inside, 3.0).unwrap());

    occupancy.admitted(9, outside, inside).unwrap();
    occupancy.moved(outside, inside).unwrap();
    occupancy.moved(inside, outside).unwrap();
    assert!(occupancy.admit(2, outside, inside, 4.0).unwrap());
}

/// V0.4.126 inventory row 185: the free first place cannot mask a later
/// saturated place. The historical named queue is checked by Rust place index.
#[test]
fn historical_admission_detects_a_later_saturated_building() {
    let second = Rectangle { x: 40.0, ..FIRST };
    let mut occupancy = Occupancy::new(&[(FIRST, 2), (second, 1)]).unwrap();
    let outside = [0.0, 15.0];
    let goal = [45.0, 15.0];

    occupancy.moved([0.0, 0.0], goal).unwrap();
    assert!(!occupancy.admit(7, outside, goal, 10.0).unwrap());
    assert!(occupancy.queue(0).unwrap().is_empty());
    assert_eq!(
        occupancy.queue(1).unwrap().requests().collect::<Vec<_>>(),
        [Request {
            id: 7,
            first: 10.0,
            last: 10.0
        }],
    );

    occupancy.moved(goal, [60.0, 15.0]).unwrap();
    assert!(!occupancy.admit(8, outside, goal, 11.0).unwrap());
    assert!(occupancy.admit(7, outside, goal, 11.0).unwrap());
}
