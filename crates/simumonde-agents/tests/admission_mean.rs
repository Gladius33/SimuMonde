#![cfg(feature = "navigation")]

use simumonde_agents::admission::AdmissionQueue;

#[test]
fn reporting_extreme_ages_keeps_the_mean_finite_and_the_queue_unchanged() {
    let mut queue = AdmissionQueue::default();
    queue.request(0, 0.0).unwrap();
    queue.request(1, 0.0).unwrap();
    queue.request(2, f64::MAX).unwrap();
    let saved: Vec<_> = queue.requests().collect();
    let stats = queue.report(f64::MAX, f64::MAX).unwrap();
    assert_eq!(stats.waiting, 3);
    assert_eq!(stats.oldest_seconds, f64::MAX);
    assert_eq!(stats.overdue, 2);
    assert_eq!(stats.mean_seconds, f64::MAX * (2.0 / 3.0));
    assert_eq!(queue.requests().collect::<Vec<_>>(), saved);
}
