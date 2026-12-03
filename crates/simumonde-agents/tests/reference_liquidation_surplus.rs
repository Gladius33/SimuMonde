#![cfg(feature = "economy")]

use simumonde_agents::{
    food_queue::fiscal::{FiscalLedger, LiquidationInventory, PublicResidual},
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, ClosedPayrollWork, PayrollSettlement},
        payroll_checkpoint::PayrollCheckpoint,
    },
};

const MAX_SAFE: u64 = 9_007_199_254_740_991;

fn farm(cash: u64) -> PayrollSettlement {
    PayrollSettlement {
        firm: Firm::Farm,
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
fn historical_surplus_moves_42_once_after_final_payroll() {
    // Reference case 122: World(20), treasury 6000 -> 6042,
    // public ledger 0 -> 1, repeated distribution 0. Start this native
    // scenario one operation earlier with a genuine final payroll.
    let mut fiscal = FiscalLedger::from_legacy_without_tax(6000, 0, 86_400).unwrap();
    let mut claims = ClaimIndex::new(1).unwrap();
    let mut accounts = [farm(44)];
    let mut wallets = [0];
    let mut work = [401.0];
    let mut remainders = [0.0];
    claims
        .settle_closed_payroll(
            true,
            &mut accounts[0],
            ClosedPayrollWork {
                assignments: &[Some(Firm::Farm)],
                credits: &mut work,
                debtor_remainders: &mut remainders,
                wallets: &mut wallets,
            },
        )
        .unwrap();
    assert_eq!(wallets, [2]);
    assert_eq!(accounts[0].account.cash, 42);

    let estate = || LiquidationInventory {
        stock: 0,
        assignments: &[None], // staff already released by the caller
        work_credits: &work,
        debtor_remainders: &remainders,
    };
    assert_eq!(
        fiscal
            .distribute_closed_surplus(&mut accounts[0], &claims, estate())
            .unwrap(),
        PublicResidual {
            firm: Firm::Farm,
            amount: 42,
            sequence: Some(1)
        },
    );
    let snapshot = fiscal.checkpoint();
    assert_eq!(
        (snapshot.treasury, snapshot.ledger_seq, snapshot.revenue),
        (6042, 1, 0)
    );
    assert_eq!(
        snapshot.treasury + accounts[0].account.cash + u64::from(wallets[0]),
        6044
    );
    assert_eq!(accounts[0].account.wages_paid, 2);

    let saved = PayrollCheckpoint::capture(&claims, &accounts, &wallets).unwrap();
    let mut restored_claims = ClaimIndex::new(1).unwrap();
    let mut restored_accounts = [farm(999)];
    let mut restored_wallets = [0];
    saved
        .restore(
            &mut restored_claims,
            &mut restored_accounts,
            &mut restored_wallets,
        )
        .unwrap();
    let mut restored = FiscalLedger::from_checkpoint(snapshot, 86_400).unwrap();
    assert_eq!(
        restored
            .distribute_closed_surplus(&mut restored_accounts[0], &restored_claims, estate())
            .unwrap(),
        PublicResidual {
            firm: Firm::Farm,
            amount: 0,
            sequence: None
        },
    );
    assert_eq!(restored.checkpoint(), snapshot);
    assert_eq!(restored_accounts, accounts);
}

#[test]
fn refusing_an_unfinished_or_overflowing_estate_changes_nothing() {
    // Reference case 123's claims, stock, still active and treasury overflow
    // blockers, plus staff, fractional work and ledger overflow checks.
    for (stock, assignment, credit, carry, debt, liquidating, treasury, ledger) in [
        (1, None, 0.0, 0.0, 0, true, 6000, 0),
        (0, Some(Firm::Farm), 0.0, 0.0, 0, true, 6000, 0),
        (0, None, 0.0, 0.1, 0, true, 6000, 0),
        (0, None, 0.0, 0.0, 1, true, 6000, 0),
        (0, None, 0.0, 0.0, 0, false, 6000, 0),
        (0, None, 0.0, 0.0, 0, true, MAX_SAFE, 0),
        (0, None, 0.0, 0.0, 0, true, 6000, MAX_SAFE),
    ] {
        let mut fiscal = FiscalLedger::from_legacy_without_tax(treasury, ledger, 0).unwrap();
        let mut debtor = farm(42);
        debtor.liquidating = liquidating;
        let mut claims = ClaimIndex::new(1).unwrap();
        claims.set(Firm::Farm, 0, debt).unwrap();
        assert!(
            fiscal
                .distribute_closed_surplus(
                    &mut debtor,
                    &claims,
                    LiquidationInventory {
                        stock,
                        assignments: &[assignment],
                        work_credits: &[credit],
                        debtor_remainders: &[carry],
                    }
                )
                .is_err()
        );
        assert_eq!(fiscal.checkpoint().treasury, treasury);
        assert_eq!(fiscal.checkpoint().ledger_seq, ledger);
        assert_eq!(debtor.account.cash, 42);
        assert_eq!(claims.exact_total(Firm::Farm), u128::from(debt));
    }
}

#[test]
fn composite_pays_former_workers_and_sweeps_only_the_cleared_estate() {
    // Composes the established archive assertions: final wage payout,
    // preservation of unrelated debtors, and case 122's residual of 42.
    let mut fiscal = FiscalLedger::from_legacy_without_tax(6000, 0, 0).unwrap();
    let mut claims = ClaimIndex::new(1).unwrap();
    claims.set(Firm::Farm, 0, 1).unwrap();
    claims.set(Firm::EastMarket, 0, 5).unwrap();
    let mut debtor = farm(44);
    let mut wallets = [0];
    let mut credits = [200.0];
    let mut remainders = [0.1];
    let mut run = || {
        fiscal
            .settle_public_liquidation(
                true,
                0,
                &mut debtor,
                &mut claims,
                ClosedPayrollWork {
                    assignments: &[Some(Firm::EastMarket)],
                    credits: &mut credits,
                    debtor_remainders: &mut remainders,
                    wallets: &mut wallets,
                },
            )
            .unwrap()
    };
    let first = run();
    assert_eq!((first.payroll.total, first.payroll.allocated), (2, 2));
    assert_eq!(first.residual.unwrap().amount, 42);
    let next = run();
    assert_eq!(next.payroll.allocated, 0);
    assert_eq!(next.residual.unwrap().sequence, None);
    assert_eq!(fiscal.checkpoint().treasury, 6042);
    assert_eq!(fiscal.checkpoint().ledger_seq, 1);
    assert_eq!(debtor.account.cash, 0);
    assert_eq!(wallets, [2]);
    assert_eq!(credits, [200.0]);
    assert_eq!(remainders, [0.0]);
    assert_eq!(claims.claim(Firm::EastMarket, 0), Some(5));
}

#[test]
fn composite_preserves_payout_but_holds_residual_when_a_creditor_cannot_be_paid() {
    let mut fiscal = FiscalLedger::from_legacy_without_tax(MAX_SAFE, MAX_SAFE, 0).unwrap();
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Farm, 0, 2).unwrap();
    claims.set(Firm::Farm, 1, 2).unwrap();
    let mut debtor = farm(44);
    let mut wallets = [u16::MAX, 0];
    let report = fiscal
        .settle_public_liquidation(
            true,
            0,
            &mut debtor,
            &mut claims,
            ClosedPayrollWork {
                assignments: &[None, None],
                credits: &mut [0.0, 0.0],
                debtor_remainders: &mut [0.0, 0.0],
                wallets: &mut wallets,
            },
        )
        .unwrap();
    assert_eq!(report.payroll.allocated, 2);
    assert!(report.residual.is_none());
    assert_eq!(debtor.account.cash, 42);
    assert_eq!(wallets, [u16::MAX, 2]);
    assert_eq!(claims.claim(Firm::Farm, 0), Some(2));
    assert_eq!(claims.claim(Firm::Farm, 1), None);
    assert_eq!(fiscal.checkpoint().treasury, MAX_SAFE);
    assert_eq!(fiscal.checkpoint().ledger_seq, MAX_SAFE);
}

#[test]
fn late_treasury_or_public_ledger_overflow_rolls_back_both_phases() {
    for (treasury, ledger) in [(MAX_SAFE, 0), (6000, MAX_SAFE)] {
        let mut fiscal = FiscalLedger::from_legacy_without_tax(treasury, ledger, 0).unwrap();
        let initial = fiscal.checkpoint();
        let mut claims = ClaimIndex::new(1).unwrap();
        claims.set(Firm::Farm, 0, 1).unwrap();
        let mut debtor = farm(44);
        let mut work = [13.0];
        let mut remainders = [30.0];
        let mut wallets = [0];
        assert!(
            fiscal
                .settle_public_liquidation(
                    true,
                    0,
                    &mut debtor,
                    &mut claims,
                    ClosedPayrollWork {
                        assignments: &[None],
                        credits: &mut work,
                        debtor_remainders: &mut remainders,
                        wallets: &mut wallets,
                    }
                )
                .is_err()
        );
        assert_eq!(fiscal.checkpoint(), initial);
        assert_eq!(debtor, farm(44));
        assert_eq!(claims.claim(Firm::Farm, 0), Some(1));
        assert_eq!(work, [13.0]);
        assert_eq!(remainders, [30.0]);
        assert_eq!(wallets, [0]);
    }
}
