#![cfg(feature = "navigation")]

use simumonde_agents::admission::Request;
use simumonde_agents::occupancy::{Occupancy, Rectangle};

const OUT: [f64; 2] = [0.0, 15.0];
const IN: [f64; 2] = [15.0, 15.0];
const PLACE: Rectangle = Rectangle {
    x: 10.0,
    y: 10.0,
    width: 10.0,
    height: 10.0,
};

fn request(id: u32, first: f64, last: f64) -> Request {
    Request { id, first, last }
}

fn requests(o: &Occupancy) -> Vec<Request> {
    o.queue(0).unwrap().requests().collect()
}

#[test]
fn historical_fifo_survives_middle_and_head_deletion_and_reentry() {
    let mut o = Occupancy::new(&[(PLACE, 1)]).unwrap();
    o.moved(OUT, IN).unwrap();
    for id in 0..4 {
        assert!(!o.admit(id, OUT, IN, 10.0).unwrap());
    }
    o.cancel(1);
    o.cancel(0);
    assert!(!o.admit(3, OUT, IN, 20.0).unwrap());
    assert!(!o.admit(1, OUT, IN, 20.0).unwrap());
    assert_eq!(
        requests(&o),
        [
            request(2, 10.0, 10.0),
            request(3, 10.0, 20.0),
            request(1, 20.0, 20.0)
        ]
    );
    o.moved(IN, OUT).unwrap();
    for id in [2, 3, 1] {
        assert!(o.admit(id, OUT, IN, 30.0).unwrap());
        o.admitted(id, OUT, IN).unwrap();
    }
    assert!(o.queue(0).unwrap().is_empty());
    assert!((0..4).all(|id| !o.has_waiting(id)));
}

#[test]
fn historical_fifo_prunes_consecutive_expirations_and_discards_closed_queues() {
    let mut o = Occupancy::new(&[(PLACE, 1)]).unwrap();
    o.restore(
        &[(
            0,
            vec![
                request(0, 1.0, 1.0),
                request(1, 2.0, 2.0),
                request(2, 3.0, 100.0),
                request(3, 4.0, 4.0),
            ],
        )],
        4,
        100.0,
    )
    .unwrap();
    o.prune(100.0, 50.0).unwrap();
    assert_eq!(requests(&o), [request(2, 3.0, 100.0)]);
    assert!(!o.admit(3, OUT, IN, 100.0).unwrap());
    assert!(o.admit(2, OUT, IN, 100.0).unwrap());
    o.set_limit(0, 0).unwrap();
    assert!(requests(&o).is_empty());
    o.set_limit(0, 1).unwrap();
    assert!(o.admit(3, OUT, IN, 100.0).unwrap());
}
