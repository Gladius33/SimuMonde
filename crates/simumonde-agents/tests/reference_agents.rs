#![cfg(feature = "legacy-full")]

use simumonde_agents::{LegacyPopulation, MAX_AGENTS, ROUTE_CAP};

#[test]
fn legacy_initialization_bits() {
    for line in include_str!("../../../fixtures/agents-v0.4.126.tsv").lines() {
        let v: Vec<u32> = line.split('\t').map(|s| s.parse().unwrap()).collect();
        let p = LegacyPopulation::new(v[0] as usize, v[1]).unwrap();
        let i = v[2] as usize;
        assert_eq!(p.rng_state(), v[3]);
        let actual = [
            p.x()[i].to_bits(),
            p.y()[i].to_bits(),
            p.goal_x()[i].to_bits(),
            p.goal_y()[i].to_bits(),
            p.home_x()[i].to_bits(),
            p.home_y()[i].to_bits(),
            u32::from(p.health()[i]),
            u32::from(p.energy()[i]),
            u32::from(p.hunger()[i]),
            u32::from(p.social()[i]),
            u32::from(p.jobs()[i]),
            u32::from(p.employer()[i]),
            u32::from(p.wallet()[i]),
            p.agent_ids()[i],
            p.last_update()[i] as u32,
            p.next_decision()[i] as u32,
        ];
        assert_eq!(actual.as_slice(), &v[4..]);
        assert!(p.household_trust().iter().all(|&x| x == 60));
        assert!(p.route_nodes().iter().all(|&x| x == 0));
        assert!(p.state().iter().all(|&x| x == 0));
        assert!(p.activity().iter().all(|&x| x == 0));
        assert!(p.route_count().iter().all(|&x| x == 0));
        assert!(p.route_cursor().iter().all(|&x| x == 0));
        assert!(p.work_seconds().iter().all(|&x| x == 0.0));
        assert!(p.hunger_acc().iter().all(|&x| x == 0.0));
        assert!(p.energy_acc().iter().all(|&x| x == 0.0));
        assert!(p.social_acc().iter().all(|&x| x == 0.0));
    }
}

#[test]
fn population_bounds_and_payload() {
    assert!(LegacyPopulation::new(0, 1).is_err());
    assert!(LegacyPopulation::new(MAX_AGENTS + 1, 1).is_err());
    let p = LegacyPopulation::new(MAX_AGENTS, 1).unwrap();
    assert_eq!(p.count(), MAX_AGENTS);
    assert_eq!(p.route_nodes().len(), MAX_AGENTS * ROUTE_CAP);
    assert_eq!(p.household_trust().len(), MAX_AGENTS / 2);
    assert_eq!(p.agent_ids()[MAX_AGENTS - 1], MAX_AGENTS as u32);
    assert_eq!(p.payload_bytes(), 84 * MAX_AGENTS + MAX_AGENTS / 2);
}

#[test]
fn odd_household_count() {
    let p = LegacyPopulation::new(3, 17).unwrap();
    assert_eq!(p.household_trust(), &[60, 60]);
    assert_eq!(p.payload_bytes(), 84 * 3 + 2);
}
