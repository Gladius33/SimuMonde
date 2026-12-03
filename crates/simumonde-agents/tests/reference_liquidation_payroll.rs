#![cfg(feature = "economy")]

use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, ClosedPayrollWork, PayrollSettlement},
    payroll_checkpoint::PayrollCheckpoint,
};

fn debtor(firm: Firm, cash: u64) -> PayrollSettlement {
    PayrollSettlement {
        firm,
        liquidating: true,
        account: ArrearsAccount {
            cash,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        },
    }
}

#[test]
fn historical_final_payroll_rounds_each_creditor_once_without_touching_other_work() {
    // Measured via v0.4.126 liquidation-plan: active worker 100+300,
    // former creditor has booked 2 + one residual second.
    let mut index = ClaimIndex::new(2).unwrap();
    index.set(Firm::Farm, 1, 2).unwrap();
    let before = index.snapshot().collect::<Vec<_>>();
    let plan = index
        .plan_final_payroll(
            Firm::Farm,
            &[Some(Firm::Farm), Some(Firm::Market)],
            &[100.0, 799.0],
            &[300.0, 1.0],
        )
        .unwrap();
    assert_eq!(plan.total, 4);
    assert_eq!(
        plan.rows
            .iter()
            .map(|r| (r.slot, r.booked, r.seconds, r.due))
            .collect::<Vec<_>>(),
        [(0, 0, 400.0, 1), (1, 2, 1.0, 3)]
    );
    assert_eq!(index.snapshot().collect::<Vec<_>>(), before);
}

#[test]
fn historical_cash_plan_has_exact_ties_and_retains_wallet_blocked_cash() {
    let mut index = ClaimIndex::new(3).unwrap();
    for slot in 0..3 {
        index.set(Firm::Farm, slot, 3).unwrap();
    }
    let plan = |wallets| {
        index
            .plan_liquidation_cash(Firm::Farm, 5, &[None; 3], &[0.0; 3], &[0.0; 3], wallets)
            .unwrap()
    };
    assert_eq!(
        plan(&[0; 3])
            .payments
            .iter()
            .map(|p| p.amount)
            .collect::<Vec<_>>(),
        [2, 2, 1]
    );
    let limited = plan(&[u16::MAX, 0, 0]);
    assert_eq!(
        limited
            .payments
            .iter()
            .map(|p| p.amount)
            .collect::<Vec<_>>(),
        [0, 2, 2]
    );
    assert_eq!((limited.allocated, limited.remaining_cash), (4, 1));
    assert_eq!(limited.payments.iter().map(|p| p.unpaid).sum::<u64>(), 5);
}

#[test]
fn historical_closed_settlement_publishes_wallets_retained_debts_and_no_duplicate_fraction() {
    let mut index = ClaimIndex::new(2).unwrap();
    index.set(Firm::Farm, 1, 3).unwrap();
    index.set(Firm::Market, 1, 7).unwrap();
    let assignments = [Some(Firm::Farm), Some(Firm::Market)];
    let mut wallets = [0; 2];
    let mut credits = [100.0, 799.0];
    let mut rem = [100.0, 0.0];
    let mut account = debtor(Firm::Farm, 2);
    let plan = index
        .settle_closed_payroll(
            true,
            &mut account,
            ClosedPayrollWork {
                assignments: &assignments,
                credits: &mut credits,
                debtor_remainders: &mut rem,
                wallets: &mut wallets,
            },
        )
        .unwrap();
    assert_eq!(
        (
            plan.allocated,
            plan.total - plan.allocated,
            plan.remaining_cash
        ),
        (2, 2, 0)
    );
    assert_eq!(wallets, [1, 1]);
    assert_eq!(credits, [0.0, 799.0]);
    assert_eq!(rem, [0.0, 0.0]);
    assert_eq!(account.account.ledger_seq, 2);
    assert_eq!(index.claim(Firm::Farm, 1), Some(2));
    assert_eq!(index.claim(Firm::Market, 1), Some(7));

    // Carry the settled typed state into fresh native owners.
    let mut firms = [account, debtor(Firm::Market, 0)];
    let snapshot = PayrollCheckpoint::capture(&index, &firms, &wallets).unwrap();
    let mut reloaded = ClaimIndex::new(2).unwrap();
    snapshot
        .restore(&mut reloaded, &mut firms, &mut wallets)
        .unwrap();
    let replay = reloaded
        .settle_closed_payroll(
            true,
            &mut firms[0],
            ClosedPayrollWork {
                assignments: &assignments,
                credits: &mut credits,
                debtor_remainders: &mut rem,
                wallets: &mut wallets,
            },
        )
        .unwrap();
    assert_eq!((replay.allocated, replay.total), (0, 2));
    assert_eq!(wallets, [1, 1]);
    assert_eq!(reloaded.claim(Firm::Market, 1), Some(7));
}

#[test]
fn open_or_overflowed_settlement_is_atomic() {
    let mut index = ClaimIndex::new(2).unwrap();
    index.set(Firm::Farm, 0, 3).unwrap();
    let mut wallets = [0; 2];
    let mut credits = [401.0, 0.0];
    let mut rem = [7.0, 0.0];
    let mut account = debtor(Firm::Farm, 3);
    for closed in [false, true] {
        if closed {
            account.account.ledger_seq = 9_007_199_254_740_991;
        }
        let before = (
            account,
            wallets,
            credits,
            rem,
            index.snapshot().collect::<Vec<_>>(),
        );
        assert!(
            index
                .settle_closed_payroll(
                    closed,
                    &mut account,
                    ClosedPayrollWork {
                        assignments: &[Some(Firm::Farm), None],
                        credits: &mut credits,
                        debtor_remainders: &mut rem,
                        wallets: &mut wallets,
                    }
                )
                .is_err()
        );
        assert_eq!(
            (
                account,
                wallets,
                credits,
                rem,
                index.snapshot().collect::<Vec<_>>()
            ),
            before
        );
    }
}
