#![cfg(feature = "behavior")]

use simumonde_agents::decision::{
    Activity, DecisionGateContext, DestinationContinuity, JourneyStatus,
};

#[test]
fn historical_decision_gate() {
    let fixture = include_str!("../../../fixtures/decision-gate-v0.4.126.tsv");
    let mut count = 0;
    for line in fixture.lines().skip(1) {
        let v: Vec<u16> = line.split('\t').map(|s| s.parse().unwrap()).collect();
        assert_eq!(v.len(), 20);
        let b = |i: usize| v[i] != 0;
        let gate = DecisionGateContext {
            current_activity: v[0] as u8,
            health: v[1] as u8,
            hunger: v[2] as u8,
            energy: v[3] as u8,
            employed: b(4),
            workplace_open: b(5),
            clinic_open: b(6),
            market_open: b(7),
            alternative_market: b(8),
            market_has_stock: b(9),
            market_accessible: b(10),
            food_possible: b(11),
            inside_clinic: b(12),
            inside_market: b(13),
            food_waiting: b(14),
            journey: JourneyStatus {
                route_count: v[15] as u8,
                route_cursor: v[16] as u8,
                distance_squared: f64::from(v[17]),
            },
            deadline_reached: b(18),
        };
        assert_eq!(gate.should_redecide(), b(19), "row {count}");
        count += 1;
    }
    assert_eq!(count, 28);
}

#[test]
fn historical_destination_continuity() {
    let fixture = include_str!("../../../fixtures/destination-continuity-v0.4.126.tsv");
    let mut count = 0;
    for line in fixture.lines().skip(1) {
        let v: Vec<u16> = line.split('\t').map(|s| s.parse().unwrap()).collect();
        assert_eq!(v.len(), 11);
        let selected_activity = match v[1] {
            1 => Activity::Work,
            3 => Activity::Rest,
            4 => Activity::Food,
            5 => Activity::Care,
            6 => Activity::Social,
            _ => panic!("unknown activity"),
        };
        let continuity = DestinationContinuity {
            current_activity: v[0] as u8,
            selected_activity,
            journey: JourneyStatus {
                route_count: v[2] as u8,
                route_cursor: v[3] as u8,
                distance_squared: f64::from(v[4]),
            },
            goal_matches: v[5] != 0,
            at_workplace: v[6] != 0,
            has_admission_request: v[7] != 0,
        };
        assert_eq!(continuity.retained_delay(), (v[8] != 0).then_some(420));
        if continuity.retained_delay().is_some() {
            assert_eq!(v[9], 0);
            assert_eq!(v[10], 0);
        }
        count += 1;
    }
    assert_eq!(count, 13);
}
