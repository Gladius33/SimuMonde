//! Synthetic native scenario; not the historical heterogeneous World loop.
#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    ClosedMarketWork, FoodMarket, MarketBranch, MarketCashCycle, MarketPayroll, WholesaleSupplier,
};
use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
};

struct Scenario {
    market: FoodMarket,
    supplier: WholesaleSupplier,
    debtor: PayrollSettlement,
    claims: ClaimIndex,
    wallets: [u16; 3],
    credits: [f32; 3],
    remainders: [f64; 3],
}

impl Scenario {
    fn new() -> Self {
        let mut claims = ClaimIndex::new(3).unwrap();
        claims.set(Firm::Market, 0, 3).unwrap();
        claims.set(Firm::EastMarket, 0, 7).unwrap();
        Self {
            market: FoodMarket {
                cash: 20,
                stock: 10,
                price: 4,
                ledger_seq: 5,
                sales: 0,
            },
            supplier: WholesaleSupplier {
                stock: 100,
                cash: 0,
            },
            debtor: PayrollSettlement {
                firm: Firm::Market,
                account: ArrearsAccount {
                    cash: 20,
                    wages_paid: 0,
                    ledger_seq: 5,
                    cursor: 0,
                },
                liquidating: false,
            },
            claims,
            wallets: [0; 3],
            credits: [799.0, 400.0, 301.0],
            remainders: [2.0, 0.0, 0.0],
        }
    }

    fn cycle(
        &mut self,
        open: bool,
        slots: &[usize],
    ) -> Result<
        simumonde_agents::food_queue::MarketWorkReport,
        simumonde_agents::food_queue::FoodError,
    > {
        self.market.close_work_cash_cycle(
            &mut self.supplier,
            MarketCashCycle {
                branch: MarketBranch::Central,
                open,
                connected: true,
            },
            MarketPayroll {
                debtor: &mut self.debtor,
                claims: &mut self.claims,
                wallets: &mut self.wallets,
                assignments: &[Some(Firm::EastMarket), Some(Firm::Market), None],
            },
            ClosedMarketWork {
                credits: &mut self.credits,
                remainders: &mut self.remainders,
                slots,
            },
        )
    }

    fn money(&self) -> u64 {
        self.market.cash
            + self.supplier.cash
            + self.wallets.iter().map(|&w| u64::from(w)).sum::<u64>()
    }
}

#[test]
fn closing_and_reopening_pays_each_earned_unit_once_and_preserves_procurement_reserve() {
    let mut scene = Scenario::new();
    let closed = scene.cycle(false, &[0, 1]).unwrap();
    assert_eq!(
        closed.closure.iter().map(|x| x.accrued).collect::<Vec<_>>(),
        [2, 1]
    );
    assert_eq!(closed.cash.wages, 6);
    assert_eq!(closed.cash.procurement.quantity, 0);
    assert_eq!(scene.credits, [0.0, 0.0, 301.0]);
    assert_eq!(scene.remainders, [1.0, 0.0, 0.0]);
    assert_eq!(scene.wallets, [5, 1, 0]); // Agent 0 now works for the east market.
    assert_eq!(scene.claims.total(Firm::EastMarket), 7);
    assert_eq!(scene.market.cash, 14);
    assert_eq!(scene.money(), 20);

    let reopened = scene.cycle(true, &[0, 1]).unwrap();
    assert!(reopened.closure.iter().all(|row| row.accrued == 0));
    assert_eq!(reopened.cash.wages, 0);
    assert_eq!(reopened.cash.procurement.quantity, 8);
    assert_eq!(scene.market.cash, 6);
    assert_eq!(scene.market.ledger_seq, scene.debtor.account.ledger_seq);
    assert_eq!(scene.market.cash, scene.debtor.account.cash);
    assert_eq!(scene.money(), 20);

    scene.credits[0] = 399.0;
    let continued = scene.cycle(true, &[0]).unwrap();
    assert_eq!(continued.cash.wages, 1);
    assert_eq!(continued.cash.procurement.quantity, 0);
    assert_eq!(scene.wallets, [6, 1, 0]);
    assert_eq!(scene.remainders[0], 0.0);
    assert_eq!(scene.claims.total(Firm::EastMarket), 7);
    assert_eq!(scene.money(), 20);
}

#[test]
fn late_procurement_failure_rolls_back_both_work_and_payroll() {
    let mut scene = Scenario::new();
    scene.supplier.cash = u64::MAX;
    let before = (
        scene.market,
        scene.supplier,
        scene.debtor,
        scene.wallets,
        scene.credits,
        scene.remainders,
    );
    let claims = scene.claims.snapshot().collect::<Vec<_>>();
    assert!(scene.cycle(true, &[0, 1]).is_err());
    assert_eq!(
        (
            scene.market,
            scene.supplier,
            scene.debtor,
            scene.wallets,
            scene.credits,
            scene.remainders
        ),
        before
    );
    assert_eq!(scene.claims.snapshot().collect::<Vec<_>>(), claims);
    scene.supplier.cash = 0;
    assert_eq!(scene.cycle(true, &[0, 1]).unwrap().cash.wages, 6);
}
