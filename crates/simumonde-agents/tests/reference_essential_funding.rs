#![cfg(feature = "economy")]

use simumonde_agents::{
    food_queue::fiscal::{
        EssentialAidBudget, EssentialArrearsAccount, EssentialFunding, FiscalLedger,
    },
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
    },
};

const MAX_SAFE: u64 = 9_007_199_254_740_991;

fn actor(firm: Firm) -> PayrollSettlement {
    PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash: 0,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        },
    }
}

fn selected(actor: &mut PayrollSettlement, open: bool) -> EssentialArrearsAccount<'_> {
    EssentialArrearsAccount {
        payroll: actor,
        open,
    }
}

#[test]
fn archived_essential_funding_respects_closure_and_pays_from_the_real_debtor() {
    // Measured archive case 71: treasury 123 -> 120, closed Farm
    // receives nothing; Clinic 0 -> 3 -> 0; one public transfer and
    // one payroll transfer. Refunding in the same budget would be zero.
    let mut budget = EssentialAidBudget::from_spent(0, 0).unwrap();
    let mut fiscal = FiscalLedger::from_legacy_without_tax(123, 0, 0).unwrap();
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Farm, 0, 3).unwrap();
    claims.set(Firm::Clinic, 1, 3).unwrap();
    let mut farm = actor(Firm::Farm);
    let mut clinic = actor(Firm::Clinic);
    let mut wallets = [0; 2];
    let entries = fiscal
        .fund_essential_arrears(
            &mut budget,
            &claims,
            selected(&mut farm, false),
            selected(&mut clinic, true),
        )
        .unwrap();
    assert_eq!(
        entries,
        [EssentialFunding {
            firm: Firm::Clinic,
            amount: 3,
            sequence: 1
        }]
    );
    assert_eq!(budget.spent(), [0, 3]);
    assert_eq!(fiscal.checkpoint().treasury, 120);
    assert_eq!(fiscal.checkpoint().revenue, 0);
    assert_eq!((farm.account.cash, clinic.account.cash), (0, 3));
    assert_eq!(claims.claim(Firm::Clinic, 1), Some(3));
    assert!(
        fiscal
            .fund_essential_arrears(
                &mut budget,
                &claims,
                selected(&mut farm, false),
                selected(&mut clinic, true)
            )
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        claims
            .settle(Firm::Clinic, &mut clinic.account, &mut wallets, false)
            .unwrap(),
        3
    );
    assert_eq!((clinic.account.cash, wallets), (0, [0, 3]));
    assert_eq!(claims.claim(Firm::Farm, 0), Some(3));
    assert_eq!(claims.claim(Firm::Clinic, 1), None);
    assert_eq!(
        fiscal.checkpoint().ledger_seq + clinic.account.ledger_seq,
        2
    );
    assert_eq!(
        fiscal.checkpoint().treasury + clinic.account.cash + u64::from(wallets[1]),
        123
    );
    assert!(
        fiscal
            .fund_essential_arrears(
                &mut budget,
                &claims,
                selected(&mut farm, true),
                selected(&mut clinic, true)
            )
            .unwrap()
            .is_empty()
    );
}

#[test]
fn per_firm_caps_are_separate_and_farm_has_stable_priority() {
    assert!(EssentialAidBudget::from_spent(121, 0).is_err());
    let mut budget = EssentialAidBudget::from_spent(118, 0).unwrap();
    let mut fiscal = FiscalLedger::from_legacy_without_tax(125, 0, 0).unwrap();
    let mut claims = ClaimIndex::new(1).unwrap();
    claims.set(Firm::Farm, 0, 20).unwrap();
    claims.set(Firm::Clinic, 0, 20).unwrap();
    let mut farm = actor(Firm::Farm);
    let mut clinic = actor(Firm::Clinic);
    assert_eq!(
        fiscal
            .fund_essential_arrears(
                &mut budget,
                &claims,
                selected(&mut farm, true),
                selected(&mut clinic, true)
            )
            .unwrap(),
        [
            EssentialFunding {
                firm: Firm::Farm,
                amount: 2,
                sequence: 1
            },
            EssentialFunding {
                firm: Firm::Clinic,
                amount: 3,
                sequence: 2
            },
        ],
    );
    assert_eq!(budget.spent(), [120, 3]);
    assert_eq!(fiscal.checkpoint().treasury, 120);
}

#[test]
fn late_ledger_ceiling_rejects_both_funding_transfers() {
    let mut budget = EssentialAidBudget::from_spent(0, 0).unwrap();
    let mut fiscal = FiscalLedger::from_legacy_without_tax(130, MAX_SAFE - 1, 0).unwrap();
    let public = fiscal.checkpoint();
    let mut claims = ClaimIndex::new(1).unwrap();
    claims.set(Firm::Farm, 0, 3).unwrap();
    claims.set(Firm::Clinic, 0, 3).unwrap();
    let mut farm = actor(Firm::Farm);
    let mut clinic = actor(Firm::Clinic);
    assert!(
        fiscal
            .fund_essential_arrears(
                &mut budget,
                &claims,
                selected(&mut farm, true),
                selected(&mut clinic, true)
            )
            .is_err()
    );
    assert_eq!(fiscal.checkpoint(), public);
    assert_eq!(budget.spent(), [0, 0]);
    assert_eq!((farm.account.cash, clinic.account.cash), (0, 0));
}
