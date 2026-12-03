#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    EastMarketStaffCycle, MarketAvailability, MarketOperatingState,
};
use simumonde_agents::wage::{Firm, claim_index::ClaimIndex};

const STATES: MarketOperatingState = MarketOperatingState {
    east: MarketAvailability::Closed,
    central: MarketAvailability::Open,
};

#[test]
fn elapsed_closed_market_staffing_matches_reference_cycle_observations() {
    let mut cycle = EastMarketStaffCycle::new(28_800);
    let mut staff = [Some(Firm::EastMarket); 2];
    let claims = ClaimIndex::new(2).unwrap();
    // Fresh v0.4.126 observations: two staff start in the east, the site is
    // closed, and _economy is invoked at these exact relative timestamps.
    // Columns are time, two employers, eastern headcount and last boundary.
    let rows = [
        (299, [5, 5], 2, 0),
        (300, [3, 5], 1, 300),
        (300, [3, 5], 1, 300),
        (599, [3, 5], 1, 300),
        (600, [3, 3], 0, 600),
    ];
    let owner = |firm| match firm {
        Some(Firm::Market) => 3,
        Some(Firm::EastMarket) => 5,
        _ => panic!("missing employer"),
    };
    for (time, employers, headcount, last) in rows {
        cycle
            .advance(28_800 + time, STATES, &mut staff, &[0.0; 2], &[false; 2])
            .unwrap();
        assert_eq!(staff.map(owner), employers);
        assert_eq!(
            claims
                .reserves(&staff)
                .unwrap()
                .for_firm(Firm::EastMarket)
                .employees,
            headcount
        );
        assert_eq!(cycle.last_period(), 28_800 + last);
    }
}

#[test]
fn busy_workers_stay_put_and_failed_batches_do_not_consume_the_due_period() {
    let mut cycle = EastMarketStaffCycle::new(0);
    let mut staff = [Some(Firm::EastMarket); 3];
    cycle
        .advance(100, STATES, &mut staff, &[0.0; 3], &[true, false, false])
        .unwrap();
    let before = (cycle, staff);
    assert!(
        cycle
            .advance(99, STATES, &mut staff, &[0.0; 3], &[true, false, false])
            .is_err()
    );
    assert!(
        cycle
            .advance(
                300,
                STATES,
                &mut staff,
                &[0.0, 0.0, f32::NAN],
                &[true, false, false]
            )
            .is_err()
    );
    assert_eq!((cycle, staff), before);
    let first = cycle
        .advance(300, STATES, &mut staff, &[0.0; 3], &[true, false, false])
        .unwrap();
    assert_eq!(first.released, [1]);
    let duplicate = cycle
        .advance(300, STATES, &mut staff, &[0.0; 3], &[true, false, false])
        .unwrap();
    assert_eq!(duplicate.periods, 0);
    assert!(duplicate.released.is_empty());
    assert_eq!(
        staff,
        [
            Some(Firm::EastMarket),
            Some(Firm::Market),
            Some(Firm::EastMarket)
        ]
    );
}

#[test]
fn catch_up_is_bounded_and_skipped_periods_do_not_leak_into_next_call() {
    let mut cycle = EastMarketStaffCycle::new(0);
    let mut staff = [Some(Firm::EastMarket); 70];
    let first = cycle
        .advance(21_099, STATES, &mut staff, &[0.0; 70], &[false; 70])
        .unwrap();
    assert_eq!(
        (first.periods, first.skipped_periods, first.released.len()),
        (64, 6, 64)
    );
    assert_eq!(first.released, (0..64).collect::<Vec<_>>());
    assert_eq!(cycle.last_period(), 21_099);
    assert_eq!(
        cycle
            .advance(21_398, STATES, &mut staff, &[0.0; 70], &[false; 70])
            .unwrap()
            .periods,
        0
    );
    let next = cycle
        .advance(21_399, STATES, &mut staff, &[0.0; 70], &[false; 70])
        .unwrap();
    assert_eq!(next.released, [64]);
}
