use simumonde_agents::{LegacyPopulation, MAX_AGENTS};

#[test]
fn selected_columns_match_legacy_fixture() {
    for line in include_str!("../../../fixtures/agents-v0.4.126.tsv").lines() {
        let v: Vec<u32> = line.split('\t').map(|s| s.parse().unwrap()).collect();
        let p = LegacyPopulation::new(v[0] as usize, v[1]).unwrap();
        let i = v[2] as usize;
        assert_eq!(p.rng_state(), v[3]);
        assert_eq!(p.agent_ids()[i], v[17]);
        assert_eq!(p.last_update()[i] as u32, v[18]);
        assert_eq!(p.next_decision()[i] as u32, v[19]);
        #[cfg(feature = "navigation")]
        {
            assert_eq!(p.x()[i].to_bits(), v[4]);
            assert_eq!(p.y()[i].to_bits(), v[5]);
            assert_eq!(p.goal_x()[i].to_bits(), v[6]);
            assert_eq!(p.goal_y()[i].to_bits(), v[7]);
            assert_eq!(p.home_x()[i].to_bits(), v[8]);
            assert_eq!(p.home_y()[i].to_bits(), v[9]);
        }
        #[cfg(feature = "physiology")]
        {
            assert_eq!(u32::from(p.health()[i]), v[10]);
            assert_eq!(u32::from(p.energy()[i]), v[11]);
            assert_eq!(u32::from(p.hunger()[i]), v[12]);
        }
        #[cfg(feature = "social")]
        {
            assert_eq!(u32::from(p.social()[i]), v[13]);
            assert_eq!(p.household_trust().len(), p.count().div_ceil(2));
        }
        #[cfg(feature = "economy")]
        {
            assert_eq!(u32::from(p.jobs()[i]), v[14]);
            assert_eq!(u32::from(p.employer()[i]), v[15]);
            assert_eq!(u32::from(p.wallet()[i]), v[16]);
        }
        #[cfg(feature = "behavior")]
        {
            assert_eq!(p.state()[i], 0);
            assert_eq!(p.activity()[i], 0);
        }
    }
}

fn expected_payload(count: usize) -> usize {
    let per_agent = 20
        + usize::from(cfg!(feature = "navigation")) * 38
        + usize::from(cfg!(feature = "physiology")) * 11
        + usize::from(cfg!(feature = "social")) * 5
        + usize::from(cfg!(feature = "economy")) * 8
        + usize::from(cfg!(feature = "behavior")) * 2;
    count * per_agent + usize::from(cfg!(feature = "social")) * count.div_ceil(2)
}

#[test]
fn payload_matches_selected_columns() {
    for count in [1, 3, MAX_AGENTS] {
        let p = LegacyPopulation::new(count, 731).unwrap();
        assert_eq!(p.count(), count);
        assert_eq!(p.payload_bytes(), expected_payload(count));
    }
}

#[test]
fn population_bounds_hold_for_every_profile() {
    assert!(LegacyPopulation::new(0, 0).is_err());
    assert!(LegacyPopulation::new(MAX_AGENTS + 1, 0).is_err());
}
