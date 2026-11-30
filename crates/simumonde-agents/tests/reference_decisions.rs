#![cfg(feature = "behavior")]

use simumonde_agents::decision::{DecisionContext, replan_delay, select_activity};

#[test]
fn reference_activity_and_delay() {
    let fixture = include_str!("../../../fixtures/decisions-v0.4.126.tsv");
    let mut count = 0;
    for line in fixture.lines().skip(1) {
        let v: Vec<f64> = line.split('\t').map(|s| s.parse().unwrap()).collect();
        assert_eq!(v.len(), 14);
        let input = DecisionContext {
            time_seconds: v[0] * 3600.0,
            health: v[1] as u8,
            energy: v[2] as u8,
            hunger: v[3] as u8,
            social: v[4] as u8,
            employed: v[5] != 0.0,
            clinic_open: v[6] != 0.0,
            market_eligible: v[7] != 0.0,
            workplace_open: v[8] != 0.0,
        };
        let mut draws = 0;
        let activity = select_activity(input, || {
            draws += 1;
            v[9]
        });
        assert_eq!(activity.unwrap() as u8, v[11] as u8);
        assert_eq!(draws, v[12] as usize);
        assert_eq!(replan_delay(v[10], v[9]), Some(v[13]));
        count += 1;
    }
    assert_eq!(count, 22);
}

#[test]
fn invalid_time_and_delay() {
    let input = DecisionContext {
        time_seconds: f64::NAN,
        health: 100,
        energy: 100,
        hunger: 0,
        social: 100,
        employed: false,
        clinic_open: true,
        market_eligible: true,
        workplace_open: true,
    };
    assert_eq!(select_activity(input, || panic!("invalid time")), None);
    assert_eq!(replan_delay(-1.0, 0.0), None);
    assert_eq!(replan_delay(1.0, 1.0), None);
    assert_eq!(replan_delay(f64::INFINITY, 0.0), None);
}
