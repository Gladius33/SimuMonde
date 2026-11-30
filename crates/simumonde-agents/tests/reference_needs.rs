#![cfg(any(feature = "physiology", feature = "social"))]

use simumonde_agents::LegacyPopulation;
use simumonde_agents::needs::{ActivityContext, NeedsError};

#[test]
fn legacy_needs_trace() {
    let mut population = LegacyPopulation::new(1, 731).unwrap();
    for row in include_str!("../../../fixtures/needs-v0.4.126.tsv").lines() {
        let v: Vec<&str> = row.split('\t').collect();
        let now = v[0].parse::<f64>().unwrap();
        let context = ActivityContext {
            resting_at_destination: v[1] == "3" && v[2] == "1",
            socialising_at_destination: v[1] == "6" && v[2] == "1",
        };
        let delta = population.advance_needs(0, now, context).unwrap();
        assert_eq!(delta.elapsed, v[3].parse::<f64>().unwrap());
        assert_eq!(population.last_update()[0], now);
        #[cfg(feature = "physiology")]
        {
            assert_eq!(population.hunger()[0], v[4].parse::<u8>().unwrap());
            assert_eq!(population.energy()[0], v[5].parse::<u8>().unwrap());
            assert_eq!(
                population.hunger_acc()[0].to_bits(),
                v[7].parse::<u32>().unwrap()
            );
            assert_eq!(
                population.energy_acc()[0].to_bits(),
                v[8].parse::<u32>().unwrap()
            );
            assert_eq!(delta.hunger, v[10].parse::<i32>().unwrap());
            assert_eq!(delta.energy, v[11].parse::<i32>().unwrap());
            assert_eq!(population.health()[0], 71);
        }
        #[cfg(feature = "social")]
        {
            assert_eq!(population.social()[0], v[6].parse::<u8>().unwrap());
            assert_eq!(
                population.social_acc()[0].to_bits(),
                v[9].parse::<u32>().unwrap()
            );
            assert_eq!(delta.social, v[12].parse::<i32>().unwrap());
        }
    }
}

#[test]
fn rejected_inputs_do_not_mutate_time() {
    let mut population = LegacyPopulation::new(1, 731).unwrap();
    let context = ActivityContext {
        resting_at_destination: false,
        socialising_at_destination: false,
    };
    for now in [f64::NAN, f64::INFINITY, 27_000.0] {
        assert_eq!(
            population.advance_needs(0, now, context),
            Err(NeedsError::InvalidTime)
        );
    }
    assert_eq!(
        population.advance_needs(1, 30_000.0, context),
        Err(NeedsError::InvalidSlot)
    );
    assert_eq!(population.last_update()[0], 28_800.0);
    let delta = population.advance_needs(0, 29_550.0, context).unwrap();
    assert_eq!(delta.elapsed, 750.0);
}
