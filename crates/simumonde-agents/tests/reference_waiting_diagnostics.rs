#![cfg(feature = "navigation")]

use simumonde_agents::admission::{QueueError, WaitingStats};
use simumonde_agents::occupancy::{AdmissionDiagnostic, Occupancy, OccupancyError, Rectangle};

#[test]
fn historical_waiting_diagnostics_use_first_arrival_and_are_read_only() {
    let place = Rectangle {
        x: 10.0,
        y: 10.0,
        width: 10.0,
        height: 10.0,
    };
    let mut o = Occupancy::new(&[(place, 1)]).unwrap();
    let outside = [0.0, 15.0];
    let inside = [15.0, 15.0];
    o.moved([0.0, 0.0], inside).unwrap();
    for (id, now) in [(3, 100.0), (2, 200.0), (3, 300.0)] {
        assert!(!o.admit(id, outside, inside, now).unwrap());
    }
    let before = o.checkpoint();
    assert_eq!(
        o.waiting_report(400.0, 250.0).unwrap(),
        [AdmissionDiagnostic {
            place: 0,
            waiting: WaitingStats {
                waiting: 2,
                oldest_seconds: 300.0,
                mean_seconds: 250.0,
                overdue: 1
            },
            available: 0,
        }]
    );
    assert_eq!(o.waiting_age(3, 0, 400.0), Ok(Some(300.0)));
    assert_eq!(o.waiting_age(9, 0, 400.0), Ok(None));
    assert_eq!(o.checkpoint(), before);
    o.cancel(3);
    assert_eq!(
        o.waiting_report(400.0, 250.0).unwrap()[0].waiting.overdue,
        0
    );
    assert_eq!(
        o.waiting_report(f64::NAN, 1_800.0),
        Err(OccupancyError::Queue(QueueError::InvalidTime))
    );
}

#[test]
fn a_native_checkpoint_restores_waiting_observations_without_mutation() {
    let place = Rectangle {
        x: 10.0,
        y: 10.0,
        width: 10.0,
        height: 10.0,
    };
    let mut o = Occupancy::new(&[(place, 1)]).unwrap();
    o.moved([0.0, 15.0], [15.0, 15.0]).unwrap();
    assert!(!o.admit(0, [0.0, 15.0], [15.0, 15.0], 10.0).unwrap());
    let saved = o.checkpoint();
    let mut restored = Occupancy::new(&[(place, 3)]).unwrap();
    restored
        .restore_checkpoint(&saved, &[0.0, 15.0], &[15.0, 15.0], 110.0)
        .unwrap();
    assert_eq!(
        restored.waiting_report(110.0, 50.0).unwrap(),
        o.waiting_report(110.0, 50.0).unwrap()
    );
    assert_eq!(restored.checkpoint(), saved);
}
