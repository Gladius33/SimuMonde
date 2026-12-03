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
