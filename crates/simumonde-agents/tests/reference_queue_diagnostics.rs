#![cfg(feature = "navigation")]

use simumonde_agents::admission::{QueueError, Request, WaitingStats};
use simumonde_agents::occupancy::{AdmissionDiagnostic, Occupancy, OccupancyError, Rectangle};

const FIRST: Rectangle = Rectangle {
    x: 10.0,
    y: 10.0,
    width: 10.0,
    height: 10.0,
};

fn row(id: u32, first: f64, last: f64) -> Request {
    Request { id, first, last }
}

#[test]
fn historical_alternating_expirations_and_empty_diagnostics() {
    let mut o = Occupancy::new(&[(FIRST, 1)]).unwrap();
    o.restore(
        &[(
            0,
            vec![
                row(0, 1.0, 1.0),
                row(1, 2.0, 100.0),
                row(2, 3.0, 3.0),
                row(3, 4.0, 100.0),
                row(4, 5.0, 5.0),
            ],
        )],
        5,
        100.0,
    )
    .unwrap();
    o.prune(100.0, 50.0).unwrap();
    assert_eq!(
        o.queue(0).unwrap().requests().collect::<Vec<_>>(),
        [row(1, 2.0, 100.0), row(3, 4.0, 100.0)]
    );
    assert_eq!(
        o.waiting_report(100.0, 97.0).unwrap(),
        [AdmissionDiagnostic {
            place: 0,
            waiting: WaitingStats {
                waiting: 2,
                oldest_seconds: 98.0,
                mean_seconds: 97.0,
                overdue: 1
            },
            available: 1,
        }]
    );
    o.prune(151.0, 50.0).unwrap();
    assert_eq!(
        o.waiting_report(151.0, 1800.0).unwrap()[0]
            .waiting
            .mean_seconds,
        0.0
    );
    assert!(o.queue(0).unwrap().is_empty());
    assert!((0..5).all(|id| !o.has_waiting(id)));
}

#[test]
fn historical_failed_restore_preserves_reverse_memberships_until_cancelled() {
    let mut o = Occupancy::new(&[(FIRST, 1), (Rectangle { x: 40.0, ..FIRST }, 1)]).unwrap();
    let data = [
        (0, vec![row(0, 1.0, 1.0), row(1, 2.0, 2.0)]),
        (1, vec![row(0, 3.0, 3.0)]),
    ];
    o.restore(&data, 2, 10.0).unwrap();
    let before = o.admission_checkpoint();
    assert_eq!(
        o.restore(
            &[(0, vec![row(1, 1.0, 1.0)]), (1, vec![row(2, 1.0, 1.0)])],
            2,
            10.0
        ),
        Err(OccupancyError::Queue(QueueError::InvalidSnapshot))
    );
    assert_eq!(o.admission_checkpoint(), before);
    assert_eq!(o.waiting_places(0).collect::<Vec<_>>(), [0, 1]);
    o.cancel(0);
    assert_eq!(
        o.admission_checkpoint().queues,
        [(0, vec![row(1, 2.0, 2.0)])]
    );
    assert!(!o.has_waiting(0));
    assert!(o.has_waiting(1));
}
