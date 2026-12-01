#![cfg(feature = "navigation")]

use simumonde_agents::admission::Request;
use simumonde_agents::occupancy::{Occupancy, OccupancyError, Rectangle};

fn world() -> Occupancy {
    let a = Rectangle {
        x: 10.0,
        y: 10.0,
        width: 10.0,
        height: 10.0,
    };
    let b = Rectangle { x: 30.0, ..a };
    Occupancy::new(&[(a, 1), (b, 1)]).unwrap()
}

fn joined(items: impl Iterator<Item = String>, sep: &str) -> String {
    let text = items.collect::<Vec<_>>().join(sep);
    if text.is_empty() { "-".into() } else { text }
}

#[test]
fn historical_multi_building_trace() {
    let mut o = world();
    let mut count = 0;
    for line in include_str!("../../../fixtures/occupancy-multi-v0.4.126.tsv")
        .lines()
        .skip(1)
    {
        let f: Vec<_> = line.split('\t').collect();
        assert_eq!(f.len(), 12);
        let id: u32 = f[1].parse().unwrap();
        let n = |i: usize| f[i].parse::<f64>().unwrap();
        let from = [n(2), n(3)];
        let to = [n(4), n(5)];
        let result = match f[0] {
            "move" => {
                o.moved(from, to).unwrap();
                "-"
            }
            "admit" => {
                if o.admit(id, from, to, n(6)).unwrap() {
                    "1"
                } else {
                    "0"
                }
            }
            "cancel" => {
                o.cancel(id);
                "-"
            }
            "admitted" => {
                o.admitted(id, from, to).unwrap();
                "-"
            }
            "prune" => {
                o.prune(n(6), n(7)).unwrap();
                "-"
            }
            "limit" => {
                o.set_limit(id as usize, f[7].parse().unwrap()).unwrap();
                "-"
            }
            _ => panic!("unknown operation"),
        };
        assert_eq!(result, f[8]);
        assert_eq!(joined(o.counts().map(|v| v.to_string()), ","), f[9]);
        let queues = joined(
            ["a", "b"].iter().enumerate().filter_map(|(j, name)| {
                let q = o.queue(j).unwrap();
                (!q.is_empty()).then(|| {
                    format!(
                        "{name}={}",
                        joined(
                            q.requests()
                                .map(|r| format!("{}:{}:{}", r.id, r.first, r.last)),
                            ","
                        )
                    )
                })
            }),
            ";",
        );
        assert_eq!(queues, f[10], "row {count}");
        let index = joined(
            (0..6).filter_map(|id| {
                let p = joined(o.waiting_places(id).map(|v| v.to_string()), ",");
                (p != "-").then(|| format!("{id}={p}"))
            }),
            ";",
        );
        assert_eq!(index, f[11], "row {count}");
        count += 1;
    }
    assert_eq!(count, 18);
}

#[test]
fn restore_rebuilds_index_without_partial_mutation() {
    let mut o = world();
    let r = Request {
        id: 1,
        first: 2.0,
        last: 3.0,
    };
    o.restore(&[(0, vec![r]), (1, vec![r])], 2, 4.0).unwrap();
    assert_eq!(o.waiting_places(1).collect::<Vec<_>>(), [0, 1]);
    assert!(o.restore(&[(0, vec![r]), (0, vec![r])], 2, 4.0).is_err());
    assert_eq!(o.waiting_places(1).collect::<Vec<_>>(), [0, 1]);
    o.cancel(1);
    assert_eq!(o.waiting_places(1).count(), 0);
    assert!(o.queue(0).unwrap().is_empty());
    assert!(o.queue(1).unwrap().is_empty());
}

#[test]
fn closed_geometry_and_atomic_movement() {
    let r = Rectangle {
        x: 10.0,
        y: 10.0,
        width: 10.0,
        height: 10.0,
    };
    assert!(r.intersects([0.0, 10.0], [10.0, 10.0]));
    assert!(!r.intersects([0.0, 9.0], [10.0, 9.0]));
    let mut o = world();
    assert_eq!(
        o.moved([15.0, 15.0], [35.0, 15.0]),
        Err(OccupancyError::Count)
    );
    assert_eq!(o.counts().collect::<Vec<_>>(), [0, 0]);
}
