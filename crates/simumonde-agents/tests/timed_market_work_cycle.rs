//! Synthetic vertical native economy test, not the legacy World loop.
#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    ClosedMarketWork, EastMarketStaffCycle, FoodError, FoodMarket, MarketAvailability,
    MarketBranch, MarketCashCycle, MarketOperatingState, MarketPeriodPolicy, MarketPeriodReport,
    TimedMarketPayroll, WholesaleSupplier,
};
use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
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

struct WorldSlice {
    clock: EastMarketStaffCycle,
    market: FoodMarket,
    supplier: WholesaleSupplier,
    debtor: PayrollSettlement,
    claims: ClaimIndex,
    wallets: [u16; 3],
    assignments: [Option<Firm>; 3],
    credits: [f32; 3],
    remainders: [f64; 3],
}

impl WorldSlice {
    fn new() -> Self {
        let mut claims = ClaimIndex::new(3).unwrap();
        claims.set(Firm::EastMarket, 0, 7).unwrap();
        Self {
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
            claims,
            wallets: [0; 3],
            assignments: [
                Some(Firm::EastMarket),
                Some(Firm::EastMarket),
                Some(Firm::Market),
            ],
            credits: [0.0, 0.0, 799.0],
            remainders: [0.0, 0.0, 2.0],
        }
    }

    fn advance(
        &mut self,
        now: u64,
        east_working: &[bool; 3],
    ) -> Result<Option<MarketPeriodReport>, FoodError> {
        self.market.advance_market_period(
            &mut self.clock,
            now,
            &mut self.supplier,
            POLICY,
            TimedMarketPayroll {
                debtor: &mut self.debtor,
                claims: &mut self.claims,
                wallets: &mut self.wallets,
                assignments: &mut self.assignments,
                east_work_seconds: &[0.0; 3],
                east_working,
            },
            ClosedMarketWork {
                credits: &mut self.credits,
                remainders: &mut self.remainders,
                slots: &[2],
            },
        )
    }

    fn money(&self) -> u64 {
        self.market.cash
            + self.supplier.cash
            + self.wallets.iter().map(|&x| u64::from(x)).sum::<u64>()
    }
}

#[test]
fn release_recomputes_central_payroll_reserve_without_stealing_east_debt() {
    let mut world = WorldSlice::new();
    assert!(world.advance(299, &[false, true, false]).unwrap().is_none());
    let first = world.advance(300, &[false, true, false]).unwrap().unwrap();
    assert_eq!(first.released, [0]);
    assert_eq!(
        world.assignments,
        [
            Some(Firm::Market),
            Some(Firm::EastMarket),
            Some(Firm::Market)
        ]
    );
    assert_eq!(first.market.cash.wages, 2);
    assert_eq!(first.market.cash.procurement.quantity, 16); // 30 − 2 paid − 12 provision.
    assert_eq!((world.market.cash, world.debtor.account.cash), (12, 12));
    assert_eq!(world.claims.claim(Firm::EastMarket, 0), Some(7));
    assert_eq!(world.claims.claim(Firm::Market, 0), None);
    assert_eq!(world.money(), 30);
    assert!(world.advance(300, &[false; 3]).unwrap().is_none());

    world.credits[2] = 399.0;
    let second = world.advance(600, &[false; 3]).unwrap().unwrap();
    assert_eq!(second.released, [1]);
    assert_eq!(second.market.cash.wages, 1);
    assert_eq!(second.market.cash.procurement.quantity, 0);
    assert_eq!((world.wallets, world.remainders), ([0, 0, 3], [0.0; 3]));
    assert_eq!(world.claims.total(Firm::EastMarket), 7);
    assert_eq!(
        (world.market.cash, world.supplier.cash, world.wallets[2]),
        (11, 16, 3)
    );
    assert_eq!(world.money(), 30);
}

#[test]
fn procurement_failure_rolls_back_staffing_clock_work_and_debts() {
    let mut world = WorldSlice::new();
    world.supplier.cash = u64::MAX;
    let before = (
        world.clock,
        world.market,
        world.supplier,
        world.debtor,
        world.wallets,
        world.assignments,
        world.credits,
        world.remainders,
    );
    let claims = world.claims.snapshot().collect::<Vec<_>>();
    assert_eq!(world.advance(300, &[false; 3]), Err(FoodError));
    assert_eq!(
        (
            world.clock,
            world.market,
            world.supplier,
            world.debtor,
            world.wallets,
            world.assignments,
            world.credits,
            world.remainders
        ),
        before
    );
    assert_eq!(world.claims.snapshot().collect::<Vec<_>>(), claims);
    world.supplier.cash = 0;
    assert_eq!(world.advance(600, &[false; 3]), Err(FoodError)); // Two periods due.
    assert_eq!(world.clock, before.0);
    let retried = world.advance(300, &[false; 3]).unwrap().unwrap();
    assert_eq!(retried.released, [0]);
    assert_eq!(retried.market.cash.wages, 2);
    assert_eq!(world.clock.last_period(), 300);
    assert_eq!(world.money(), 30);
}
