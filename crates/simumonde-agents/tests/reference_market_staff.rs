#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    EastMarketStaffing, MarketAvailability, release_east_market_workers,
};
use simumonde_agents::wage::{Firm, claim_index::ClaimIndex};

#[test]
fn historical_closed_east_market_releases_only_idle_staff_and_retains_debt() {
    // Measured observations from v0.4.126 payroll-mobility.test.mjs case 197.
    // Employer numeric codes are mapped to native identity; other World
    // columns and the automatic cycle are not part of this test.
    let mut staff = [Some(Firm::EastMarket); 2];
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::EastMarket, 1, 9).unwrap();
    let wallets = [3_u64, 5];
    let market_cash = [100_u64, 120];
    let initial_cash = wallets.iter().sum::<u64>() + market_cash.iter().sum::<u64>();
    let scenarios = [
        (MarketAvailability::Open, MarketAvailability::Open),
        (MarketAvailability::Closed, MarketAvailability::Closed),
        (MarketAvailability::Closed, MarketAvailability::Open),
        (MarketAvailability::Closed, MarketAvailability::Open),
    ];
    let owner = |firm| match firm {
        Some(Firm::Market) => 3,
        Some(Firm::EastMarket) => 5,
        _ => panic!("unexpected market owner"),
    };
    let rows = include_str!("../../../fixtures/east-worker-release-v0.4.126.tsv")
        .lines()
        .skip(1);
    assert_eq!(rows.clone().count(), scenarios.len());
    for ((east, central), row) in scenarios.into_iter().zip(rows) {
        let expected = row
            .split('\t')
            .skip(1)
            .map(|field| field.parse::<u64>().unwrap())
            .collect::<Vec<_>>();
        let released = release_east_market_workers(
            EastMarketStaffing {
                east,
                central,
                release_limit: 1,
            },
            &mut staff,
            &[1.0, 0.0],
            &[false; 2],
        )
        .unwrap();
        let cash = wallets.iter().sum::<u64>() + market_cash.iter().sum::<u64>();
        assert_eq!(
            [
                released.len() as u64,
                owner(staff[0]),
                owner(staff[1]),
                claims.total(Firm::EastMarket),
                cash - initial_cash,
            ],
            expected.as_slice(),
            "{row}"
        );
    }
    let payroll = claims.reserves(&staff).unwrap();
    assert_eq!(payroll.for_firm(Firm::EastMarket).reserve, 15);
}

#[test]
fn one_release_leaves_one_idle_east_worker_without_touching_working_slots() {
    let mut staff = [Some(Firm::EastMarket); 3];
    let policy = EastMarketStaffing {
        east: MarketAvailability::Closed,
        central: MarketAvailability::Open,
        release_limit: 1,
    };
    let working = [true, false, false];
    // This captures the case 198 postcondition for two idle workers.
    // A caller still needs to invoke this release from the economy tick.
    assert_eq!(
        release_east_market_workers(policy, &mut staff, &[0.0; 3], &working).unwrap(),
        [1]
    );
    assert_eq!(
        staff,
        [
            Some(Firm::EastMarket),
            Some(Firm::Market),
            Some(Firm::EastMarket)
        ]
    );
    let claims = ClaimIndex::new(3).unwrap();
    assert_eq!(
        claims
            .reserves(&staff)
            .unwrap()
            .for_firm(Firm::EastMarket)
            .employees,
        2
    );
    let before = staff;
    assert!(
        release_east_market_workers(policy, &mut staff, &[0.0, 0.0, f32::NAN], &working).is_err()
    );
    assert_eq!(staff, before);
}

#[test]
fn one_bounded_staffing_step_has_the_reference_cycle_worker_count() {
    let mut staff = [Some(Firm::EastMarket); 2];
    let claims = ClaimIndex::new(2).unwrap();
    let policy = EastMarketStaffing {
        east: MarketAvailability::Closed,
        central: MarketAvailability::Open,
        release_limit: 1,
    };
    assert_eq!(
        release_east_market_workers(policy, &mut staff, &[0.0; 2], &[false; 2]).unwrap(),
        [0]
    );
    // Historical case 198 observes one worker still employed in the east.
    // The Rust test exercises the staffing stage, not an automatic World tick.
    assert_eq!(
        claims
            .reserves(&staff)
            .unwrap()
            .for_firm(Firm::EastMarket)
            .employees,
        1
    );
}
