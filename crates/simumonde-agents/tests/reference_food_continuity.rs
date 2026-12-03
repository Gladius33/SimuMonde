#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    FoodContinuity, FoodContinuityPolicy, FoodContinuityState, FoodMarket, FoodRescue,
    WholesaleSupplier,
};
use simumonde_agents::wage::{
    Firm,
    claim_index::{ClaimIndex, PayrollReserves},
};

const POLICY: FoodContinuityPolicy = FoodContinuityPolicy {
    central_suspended: true,
    central_administratively_open: true,
    east_administratively_open: true,
    farm_open: true,
    connected: true,
};

const MARKET: FoodMarket = FoodMarket {
    stock: 0,
    cash: 0,
    price: 2,
    ledger_seq: 0,
    sales: 0,
};

fn baseline(treasury: u64) -> FoodContinuityState {
    FoodContinuityState {
        treasury,
        rescue_spent: 0,
        public_ledger_seq: 0,
        east: None,
        east_suspended: false,
    }
}

fn reserve() -> PayrollReserves {
    ClaimIndex::new(1).unwrap().reserves(&[None]).unwrap()
}

fn money(state: FoodContinuityState, supply: WholesaleSupplier) -> u64 {
    state.treasury + state.east.map_or(0, |market| market.cash) + supply.cash
}

fn observe(runtime: &FoodContinuity, supply: WholesaleSupplier, starting: u64) -> [u64; 6] {
    let s = runtime.checkpoint();
    let east = s.east.unwrap();
    [
        s.treasury,
        s.rescue_spent,
        east.cash,
        east.stock,
        u64::from(s.east_suspended),
        money(s, supply) - starting,
    ]
}

#[test]
fn legacy_open_restock_resume_and_exact_restart_share_observed_cash_transfers() {
    // Measured observations from food-continuity.test.mjs on v0.4.126.
    // Reopening here uses a typed native snapshot, not historical World JSON.
    let mut rows = include_str!("../../../fixtures/food-continuity-v0.4.126.tsv")
        .lines()
        .skip(1);
    let expectations = |line: &str| {
        line.split('\t')
            .skip(1)
            .map(|field| field.parse::<u64>().unwrap())
            .collect::<Vec<_>>()
    };
    let mut supply = WholesaleSupplier {
        stock: 100,
        cash: 0,
    };
    let mut runtime = FoodContinuity::from_checkpoint(baseline(180)).unwrap();
    let old = money(runtime.checkpoint(), supply);
    assert_eq!(
        runtime.fund(POLICY, &supply, &reserve()).unwrap(),
        Some(FoodRescue::Opened { capital: 60 })
    );
    assert_eq!(
        observe(&runtime, supply, old).as_slice(),
        expectations(rows.next().unwrap())
    );
    assert_eq!(
        runtime
            .restock_east(POLICY, &mut supply, &reserve())
            .unwrap()
            .unwrap()
            .quantity,
        60
    );
    assert_eq!(
        observe(&runtime, supply, old).as_slice(),
        expectations(rows.next().unwrap())
    );
    runtime = FoodContinuity::from_checkpoint(runtime.checkpoint()).unwrap();
    assert_eq!(runtime.fund(POLICY, &supply, &reserve()).unwrap(), None);
    assert_eq!(
        observe(&runtime, supply, old).as_slice(),
        expectations(rows.next().unwrap())
    );

    let mut suspended = FoodContinuity::from_checkpoint(FoodContinuityState {
        east: Some(MARKET),
        east_suspended: true,
        ..baseline(180)
    })
    .unwrap();
    let old = money(suspended.checkpoint(), supply);
    assert_eq!(
        suspended.fund(POLICY, &supply, &reserve()).unwrap(),
        Some(FoodRescue::Restarted { capital: 6 })
    );
    assert_eq!(
        observe(&suspended, supply, old).as_slice(),
        expectations(rows.next().unwrap())
    );
    assert!(rows.next().is_none());
}

#[test]
fn gates_and_insufficient_budget_never_move_money_or_partly_restart() {
    let supply = WholesaleSupplier {
        stock: 100,
        cash: 0,
    };
    for policy in [
        FoodContinuityPolicy {
            central_administratively_open: false,
            ..POLICY
        },
        FoodContinuityPolicy {
            east_administratively_open: false,
            ..POLICY
        },
        FoodContinuityPolicy {
            farm_open: false,
            ..POLICY
        },
        FoodContinuityPolicy {
            connected: false,
            ..POLICY
        },
        FoodContinuityPolicy {
            central_suspended: false,
            ..POLICY
        },
    ] {
        let original = baseline(200);
        let mut runtime = FoodContinuity::from_checkpoint(original).unwrap();
        assert_eq!(runtime.fund(policy, &supply, &reserve()).unwrap(), None);
        assert_eq!(runtime.checkpoint(), original);
    }
    for (state, supplier) in [
        (baseline(139), supply),
        (baseline(200), WholesaleSupplier { stock: 0, ..supply }),
        (
            FoodContinuityState {
                public_ledger_seq: 9_007_199_254_740_991,
                ..baseline(200)
            },
            supply,
        ),
    ] {
        let mut runtime = FoodContinuity::from_checkpoint(state).unwrap();
        assert_eq!(runtime.fund(POLICY, &supplier, &reserve()).unwrap(), None);
        assert_eq!(runtime.checkpoint(), state);
    }
    let mut runtime = FoodContinuity::from_checkpoint(FoodContinuityState {
        east: Some(MARKET),
        east_suspended: true,
        ..baseline(125)
    })
    .unwrap();
    let before = runtime.checkpoint();
    assert_eq!(runtime.fund(POLICY, &supply, &reserve()).unwrap(), None);
    assert_eq!(runtime.checkpoint(), before);
}

#[test]
fn cumulative_cap_survives_restore_and_debt_determines_full_restart_need() {
    let mut claims = ClaimIndex::new(1).unwrap();
    claims.set(Firm::EastMarket, 0, 7).unwrap();
    let debt_reserve = claims.reserves(&[None]).unwrap();
    let original = FoodContinuityState {
        east: Some(MARKET),
        east_suspended: true,
        rescue_spent: 107,
        ..baseline(200)
    };
    let supply = WholesaleSupplier {
        stock: 100,
        cash: 0,
    };
    let mut runtime = FoodContinuity::from_checkpoint(original).unwrap();
    assert_eq!(
        runtime.fund(POLICY, &supply, &debt_reserve).unwrap(),
        Some(FoodRescue::Restarted { capital: 13 })
    );
    assert_eq!(runtime.checkpoint().rescue_spent, 120);
    assert_eq!(runtime.checkpoint().treasury, 187);
    assert_eq!(runtime.checkpoint().public_ledger_seq, 1);
    let again = FoodContinuityState {
        east: Some(MARKET),
        east_suspended: true,
        ..runtime.checkpoint()
    };
    let mut resumed = FoodContinuity::from_checkpoint(again).unwrap();
    assert_eq!(resumed.fund(POLICY, &supply, &debt_reserve).unwrap(), None);
    assert_eq!(resumed.checkpoint(), again);
    assert_eq!(claims.total(Firm::EastMarket), 7);
    assert!(
        FoodContinuity::from_checkpoint(FoodContinuityState {
            rescue_spent: 121,
            ..again
        })
        .is_err()
    );
}
