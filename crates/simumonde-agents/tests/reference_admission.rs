#![cfg(feature = "navigation")]

use simumonde_agents::admission::{AdmissionQueue, QueueError, Request, WaitingStats};

#[test]
fn historical_fifo_trace() {
    let mut queue = AdmissionQueue::default();
    let mut count = 0;
    for line in include_str!("../../../fixtures/admission-fifo-v0.4.126.tsv")
        .lines()
        .skip(1)
    {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 5);
        let id = fields[1].parse().unwrap();
        let now = fields[2].parse().unwrap();
        let ttl = fields[3].parse().unwrap();
        match fields[0] {
            "request" => queue.request(id, now).unwrap(),
            "cancel" => {
                queue.cancel(id);
            }
            "prune" => {
                queue.prune(now, ttl).unwrap();
            }
            "clear" => queue.clear(),
            _ => panic!("invalid fixture operation"),
        }
        let actual = queue
            .requests()
            .map(|r| format!("{}:{}:{}", r.id, r.first, r.last))
            .collect::<Vec<_>>()
            .join(",");
        let expected = if fields[4] == "-" { "" } else { fields[4] };
        assert_eq!(actual, expected, "row {count}");
        assert_eq!(queue.first_id(), queue.requests().next().map(|r| r.id));
        assert_eq!(queue.len(), queue.requests().count());
        count += 1;
    }
    assert_eq!(count, 20);
}

#[test]
fn restore_rejects_bad_chronology_and_duplicates_atomically() {
    let mut queue = AdmissionQueue::default();
    let rows = [
        Request {
            id: 1,
            first: 2.0,
            last: 8.0,
        },
        Request {
            id: 0,
            first: 3.0,
            last: 3.0,
        },
    ];
    queue.restore(&rows, 2, 10.0).unwrap();
    for last in [1.0, 11.0, f64::NAN] {
        let bad = [Request { last, ..rows[0] }];
        assert_eq!(
            queue.restore(&bad, 2, 10.0),
            Err(QueueError::InvalidSnapshot)
        );
        assert_eq!(queue.requests().collect::<Vec<_>>(), rows);
    }
    assert_eq!(
        queue.restore(&[rows[0], rows[0]], 2, 10.0),
        Err(QueueError::InvalidSnapshot)
    );
    assert_eq!(queue.requests().collect::<Vec<_>>(), rows);
    assert_eq!(queue.first_id(), Some(1));
}

#[test]
fn diagnostics_use_first_arrival_and_do_not_mutate() {
    let mut queue = AdmissionQueue::default();
    queue.request(3, 100.0).unwrap();
    queue.request(2, 200.0).unwrap();
    queue.request(3, 300.0).unwrap();
    let before: Vec<_> = queue.requests().collect();
    assert_eq!(
        queue.report(400.0, 250.0).unwrap(),
        WaitingStats {
            waiting: 2,
            oldest_seconds: 300.0,
            mean_seconds: 250.0,
            overdue: 1,
        }
    );
    assert_eq!(queue.requests().collect::<Vec<_>>(), before);
    assert_eq!(
        queue.report(f64::NAN, 250.0),
        Err(QueueError::InvalidTime)
    );
    queue.clear();
    assert_eq!(
        queue.report(400.0, 250.0).unwrap(),
        WaitingStats::default()
    );
}
