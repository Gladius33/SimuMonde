//! Synthetic native market restart, not a legacy World save.
#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    EastMarketStaffCycle, FoodError, FoodMarket, MarketAvailability, MarketBranch, MarketCashCycle,
    MarketOperatingState, MarketPeriodCheckpoint, MarketPeriodPolicy, MarketPeriodRuntime,
    MarketPeriodState, WholesaleSupplier,
};
use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{IndexedClaim, PayrollSettlement},
};

const POLICY: MarketPeriodPolicy = MarketPeriodPolicy {
    cash: MarketCashCycle {
        branch: MarketBranch::Central,
        open: true,
        connected: true,
    },
    staffing: MarketOperatingState {
        east: MarketAvailability::Closed,
        central: MarketAvailability::Open,
    },
};

fn initial() -> MarketPeriodCheckpoint {
    MarketPeriodCheckpoint {
        state: MarketPeriodState {
            branch: MarketBranch::Central,
            clock: EastMarketStaffCycle::new(0),
            market: FoodMarket {
                cash: 30,
                stock: 10,
                price: 4,
                ledger_seq: 0,
                sales: 0,
            },
            supplier: WholesaleSupplier {
                stock: 100,
                cash: 0,
            },
            debtor: PayrollSettlement {
                firm: Firm::Market,
                account: ArrearsAccount {
                    cash: 30,
                    wages_paid: 0,
                    ledger_seq: 0,
                    cursor: 0,
                },
                liquidating: false,
            },
            wallets: vec![0; 3],
            assignments: vec![
                Some(Firm::EastMarket),
                Some(Firm::EastMarket),
                Some(Firm::Market),
            ],
            east_work_seconds: vec![0.0; 3],
            east_working: vec![false; 3],
            credits: vec![0.0, 400.0, 799.0],
            remainders: vec![0.0, 0.0, 2.0],
        },
        claims: vec![IndexedClaim {
            firm: Firm::EastMarket,
            slot: 0,
            due: 7,
        }],
    }
}

#[test]
fn fresh_owner_commits_the_same_next_real_period_as_continuous_runtime() {
    let mut continuous = MarketPeriodRuntime::from_checkpoint(initial()).unwrap();
    let first = continuous.advance(300, POLICY, &[2]).unwrap().unwrap();
    assert_eq!(first.released, [0]);
    assert_eq!(first.market.cash.wages, 2);
    assert_eq!(first.market.cash.procurement.quantity, 16);
    assert!(continuous.advance(450, POLICY, &[]).unwrap().is_none());

    let saved = continuous.checkpoint();
    let mut reloaded = MarketPeriodRuntime::from_checkpoint(saved.clone()).unwrap();
    assert_eq!(reloaded.checkpoint(), saved);
    assert_eq!(reloaded.advance(449, POLICY, &[]), Err(FoodError));
    assert!(reloaded.advance(450, POLICY, &[]).unwrap().is_none());
    let expected = continuous.advance(600, POLICY, &[1]).unwrap().unwrap();
    assert_eq!(expected.released, [1]);
    assert_eq!(
        (
            expected.market.cash.wages,
            expected.market.cash.procurement.quantity
        ),
        (1, 0)
    );
    assert_eq!(reloaded.advance(600, POLICY, &[1]).unwrap(), Some(expected));
    let end = reloaded.checkpoint();
    assert_eq!(end, continuous.checkpoint());
    assert_eq!(end.state.market.cash, 11);
    assert_eq!(end.state.supplier.cash, 16);
    assert_eq!(end.state.wallets, [0, 1, 2]);
    assert_eq!(end.state.remainders[2], 1.0);
    assert_eq!(end.claims, saved.claims);
}

#[test]
fn invalid_checkpoint_never_partly_replaces_the_running_market() {
    let mut runtime = MarketPeriodRuntime::from_checkpoint(initial()).unwrap();
    runtime.advance(300, POLICY, &[2]).unwrap();
    let original = runtime.checkpoint();
    let mut mismatched_cash = original.clone();
    mismatched_cash.state.debtor.account.cash += 1;
    let mut orphan_wallet = original.clone();
    orphan_wallet.state.wallets.push(0);
    let mut invalid_credit = original.clone();
    invalid_credit.state.credits[2] = f32::NAN;
    let mut duplicate_claim = original.clone();
    duplicate_claim.claims.push(duplicate_claim.claims[0]);
    let mut foreign_market = original.clone();
    foreign_market.state.branch = MarketBranch::East;
    for malformed in [
        mismatched_cash,
        orphan_wallet,
        invalid_credit,
        duplicate_claim,
        foreign_market,
    ] {
        assert_eq!(runtime.restore(malformed), Err(FoodError));
        assert_eq!(runtime.checkpoint(), original);
    }
    let mut reset = MarketPeriodRuntime::from_checkpoint(initial()).unwrap();
    reset.restore(original.clone()).unwrap();
    assert_eq!(reset.checkpoint(), original);
}
