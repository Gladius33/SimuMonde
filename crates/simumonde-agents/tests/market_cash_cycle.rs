#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{
    FoodMarket, MarketBranch, MarketCashCycle, MarketPayroll, WholesaleSupplier,
};
use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
};

const MAX_SAFE: u64 = 9_007_199_254_740_991;

fn linked() -> (FoodMarket, PayrollSettlement) {
    (
        FoodMarket {
            cash: 20,
            stock: 10,
            price: 4,
            ledger_seq: 5,
            sales: 0,
        },
        PayrollSettlement {
            firm: Firm::Market,
            account: ArrearsAccount {
                cash: 20,
                wages_paid: 0,
                ledger_seq: 5,
                cursor: 0,
            },
            liquidating: false,
        },
    )
}

const OPEN: MarketCashCycle = MarketCashCycle {
    branch: MarketBranch::Central,
    open: true,
    connected: true,
};

#[test]
fn shared_cash_and_ledger_remain_linked_and_two_payroll_mirrors_are_not_double_counted() {
    let (mut market, mut debtor) = linked();
    let mut supplier = WholesaleSupplier {
        stock: 100,
        cash: 0,
    };
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Market, 1, 4).unwrap();
    claims.set(Firm::EastMarket, 1, 7).unwrap();
    let mut wallets = [0, 0];
    let jobs = [Some(Firm::Market), Some(Firm::EastMarket)];
    for expected in [(4, 10), (0, 0)] {
        let report = market
            .payroll_cash_cycle(
                &mut supplier,
                OPEN,
                MarketPayroll {
                    debtor: &mut debtor,
                    claims: &mut claims,
                    wallets: &mut wallets,
                    assignments: &jobs,
                },
            )
            .unwrap();
        assert_eq!((report.wages, report.procurement.quantity), expected);
        assert_eq!(market.cash, 6);
        assert_eq!(market.cash, debtor.account.cash);
        assert_eq!(market.ledger_seq, 7);
        assert_eq!(market.ledger_seq, debtor.account.ledger_seq);
        assert_eq!(market.cash + supplier.cash + u64::from(wallets[1]), 20);
        assert_eq!(claims.total(Firm::Market), 0);
        assert_eq!(claims.total(Firm::EastMarket), 7);
        assert_eq!(debtor.account.wages_paid, 4);
        assert_eq!((market.stock, supplier.stock), (20, 90));
    }
}

#[test]
fn second_phase_failure_and_mismatched_debtors_leave_all_state_untouched() {
    let (mut market, mut debtor) = linked();
    let mut supplier = WholesaleSupplier {
        stock: 100,
        cash: MAX_SAFE + 1,
    };
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Market, 1, 4).unwrap();
    let mut wallets = [0, 0];
    let jobs = [Some(Firm::Market), None];
    let rows = claims.snapshot().collect::<Vec<_>>();
    for phase in 0..3 {
        if phase == 1 {
            supplier.cash = 0;
            debtor.firm = Firm::EastMarket;
        }
        if phase == 2 {
            debtor.firm = Firm::Market;
            debtor.account.ledger_seq += 1;
        }
        let before = (market, supplier, debtor, wallets);
        assert!(
            market
                .payroll_cash_cycle(
                    &mut supplier,
                    OPEN,
                    MarketPayroll {
                        debtor: &mut debtor,
                        claims: &mut claims,
                        wallets: &mut wallets,
                        assignments: &jobs,
                    }
                )
                .is_err()
        );
        assert_eq!((market, supplier, debtor, wallets), before);
        assert_eq!(claims.snapshot().collect::<Vec<_>>(), rows);
    }
}
