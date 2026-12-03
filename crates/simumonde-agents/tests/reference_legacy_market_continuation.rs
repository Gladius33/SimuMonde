#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    MarketAvailability, MarketBranch, MarketCashCycle, MarketOperatingState, MarketPeriodPolicy,
    legacy_economy::{
        LegacyEconomyV3, LegacyExtraMarket, LegacyMarketContinuation, LegacyMarketCounters,
        import_economy_v3,
    },
};
use simumonde_agents::wage::Firm;

const ECONOMY: LegacyEconomyV3<'_> = LegacyEconomyV3 {
    v: 3,
    capacity: 4,
    treasury: 5988,
    business_cash: [0, 5, 6, 45],
    food: 22,
    food_price: 3,
    farm_stock: 123,
    sales: 0,
    wages_paid: 0,
    ledger_seq: 1,
    extra_market_accounts: &[LegacyExtraMarket {
        id: "market-east",
        stock: 0,
        cash: 12,
        price: 2,
    }],
    legacy_wage_arrears: &[(4, 8), (14, 7)],
    east_wage_arrears: &[(1, 9)],
    wallets: &[102, 88, 35, 47],
};
const COUNTERS: LegacyMarketCounters = LegacyMarketCounters {
    sales: 0,
    wages_paid: 0,
    ledger_seq: 0,
};
const IN: LegacyMarketContinuation<'_> = LegacyMarketContinuation {
    last_economy_at: 28_800,
    saved_time: 28_800,
    jobs: &[2, 0, 0, 1],
    employers: &[2, 0, 0, 1],
    work_seconds: &[0.0; 4],
    working: &[false; 4],
    debtor_remainders: &[0.0; 4],
    debtor_cursor: 0,
    debtor_liquidating: false,
    counters: COUNTERS,
};
const OPEN: MarketPeriodPolicy = MarketPeriodPolicy {
    cash: MarketCashCycle {
        branch: MarketBranch::East,
        open: true,
        connected: true,
    },
    staffing: MarketOperatingState {
        east: MarketAvailability::Open,
        central: MarketAvailability::Open,
    },
};

fn fields(values: &str) -> Vec<u64> {
    values
        .split(',')
        .map(|value| value.parse().unwrap())
        .collect()
}

#[test]
fn legacy_east_wage_then_procurement_matches_observed_reference_transfer() {
    // Measured on the same legacy economy fixture after deserialize, calling
    // settleEastArrears then restockMarket("market-east") explicitly. This
    // matches the native phases, not the historical complete economy tick.
    let row: Vec<_> = include_str!("../../../fixtures/legacy-east-continuation-v3-v0.4.126.tsv")
        .lines()
        .nth(1)
        .unwrap()
        .split('\t')
        .collect();
    let n = |index: usize| row[index].parse::<u64>().unwrap();
    let jobs: Vec<_> = fields(row[3]).into_iter().map(|x| x as u8).collect();
    let owners: Vec<_> = fields(row[4]).into_iter().map(|x| x as u8).collect();
    let imported = import_economy_v3(ECONOMY).unwrap();
    let mut runtime = imported
        .start_market(
            MarketBranch::East,
            LegacyMarketContinuation {
                saved_time: n(1),
                last_economy_at: n(2),
                jobs: &jobs,
                employers: &owners,
                debtor_cursor: n(5) as usize,
                ..IN
            },
        )
        .unwrap();
    assert_eq!(
        runtime.checkpoint().state.assignments,
        [Some(Firm::Clinic), None, None, Some(Firm::Farm)]
    );
    assert!(runtime.advance(n(1) + 299, OPEN, &[]).unwrap().is_none());
    let committed = runtime.advance(n(1) + 300, OPEN, &[]).unwrap().unwrap();
    assert_eq!(
        (
            committed.market.cash.wages,
            committed.market.cash.procurement.quantity
        ),
        (n(6), n(7))
    );
    let saved = runtime.checkpoint();
    let m = saved.state.market;
    assert_eq!(
        [m.cash, m.stock, u64::from(m.price)].as_slice(),
        fields(row[8])
    );
    assert_eq!(
        [saved.state.supplier.cash, saved.state.supplier.stock].as_slice(),
        fields(row[9])
    );
    assert_eq!(
        saved
            .state
            .wallets
            .iter()
            .map(|&x| u64::from(x))
            .collect::<Vec<_>>(),
        fields(row[10])
    );
    assert_eq!(m.ledger_seq - COUNTERS.ledger_seq, n(11));
    assert_eq!(
        saved.claims,
        imported
            .claims
            .snapshot()
            .filter(|row| row.firm != Firm::EastMarket)
            .collect::<Vec<_>>()
    );
    assert_eq!(imported.claims.claim(Firm::EastMarket, 1), Some(9)); // source projection unchanged.
}

#[test]
fn unsupported_phase_wrong_owner_and_missing_east_are_not_guessed() {
    let imported = import_economy_v3(ECONOMY).unwrap();
    for invalid in [
        LegacyMarketContinuation {
            saved_time: 28_799,
            ..IN
        },
        LegacyMarketContinuation {
            saved_time: 29_100,
            ..IN
        },
        LegacyMarketContinuation {
            employers: &[2, 5, 0, 1],
            ..IN
        },
        LegacyMarketContinuation {
            work_seconds: &[0.0; 3],
            ..IN
        },
        LegacyMarketContinuation {
            debtor_cursor: 4,
            ..IN
        },
        LegacyMarketContinuation {
            counters: LegacyMarketCounters {
                ledger_seq: 2,
                ..COUNTERS
            },
            ..IN
        },
    ] {
        assert!(imported.start_market(MarketBranch::East, invalid).is_err());
    }
    let no_east = import_economy_v3(LegacyEconomyV3 {
        extra_market_accounts: &[],
        east_wage_arrears: &[],
        ..ECONOMY
    })
    .unwrap();
    assert!(no_east.start_market(MarketBranch::East, IN).is_err());
    assert!(
        no_east
            .start_market(
                MarketBranch::Central,
                LegacyMarketContinuation {
                    jobs: &[2, 3, 0, 1],
                    employers: &[2, 5, 0, 1],
                    ..IN
                }
            )
            .is_err()
    );
}
