#![cfg(feature = "navigation")]

use simumonde_agents::admission::Request;
use simumonde_agents::occupancy::{Occupancy, Rectangle};

fn three_queues() -> Occupancy {
    Occupancy::new(&[10.0, 40.0, 70.0].map(|x| {
        (
            Rectangle {
                x,
                y: 10.0,
                width: 10.0,
                height: 10.0,
            },
            1,
        )
    }))
    .unwrap()
}

fn restore_same_agent(occupancy: &mut Occupancy) {
    let rows = [1.0, 2.0, 3.0].map(|t| {
        (
            t as usize - 1,
            vec![Request {
                id: 0,
                first: t,
                last: t,
            }],
        )
    });
    occupancy.restore(&rows, 1, 10.0).unwrap();
}

/// Historical case 190, observable behavior only: Rust's index is not the
/// historical JavaScript Set/scalar representation.
#[test]
fn closing_other_queues_keeps_place_zero_and_allows_later_reentry() {
    let mut occupancy = three_queues();
    restore_same_agent(&mut occupancy);
    assert_eq!(occupancy.waiting_places(0).collect::<Vec<_>>(), [0, 1, 2]);
    occupancy.set_limit(1, 0).unwrap();
    occupancy.set_limit(2, 0).unwrap();
    assert_eq!(occupancy.waiting_places(0).collect::<Vec<_>>(), [0]);
    assert!(occupancy.has_waiting(0));
    occupancy.cancel(0);
    assert!(!occupancy.has_waiting(0));

    occupancy.set_limit(1, 1).unwrap();
    occupancy.moved([0.0, 0.0], [15.0, 15.0]).unwrap();
    occupancy.moved([0.0, 0.0], [45.0, 15.0]).unwrap();
    assert!(!occupancy.admit(0, [0.0, 15.0], [15.0, 15.0], 11.0).unwrap());
    assert!(
        !occupancy
            .admit(0, [30.0, 15.0], [45.0, 15.0], 12.0)
            .unwrap()
    );
    assert_eq!(occupancy.waiting_places(0).collect::<Vec<_>>(), [0, 1]);
}

/// Historical case 191: both cancellation paths clear all three memberships.
#[test]
fn historical_multi_queue_removal_leaves_no_reverse_membership() {
    let mut occupancy = three_queues();
    restore_same_agent(&mut occupancy);
    occupancy
        .cancel_distant(0, [200.0, 200.0], [200.0, 200.0], 0.0)
        .unwrap();
    assert!(occupancy.admission_checkpoint().queues.is_empty());
    assert!(!occupancy.has_waiting(0));

    restore_same_agent(&mut occupancy);
    occupancy.admitted(0, [0.0, 15.0], [100.0, 15.0]).unwrap();
    assert!(occupancy.admission_checkpoint().queues.is_empty());
    assert!(!occupancy.has_waiting(0));
}
