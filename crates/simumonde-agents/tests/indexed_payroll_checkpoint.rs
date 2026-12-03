#![cfg(feature = "economy")]

use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
    payroll_checkpoint::PayrollCheckpoint,
};

fn debtor(firm: Firm, cursor: usize) -> PayrollSettlement {
    PayrollSettlement {
        firm,
        account: ArrearsAccount {
            cash: 5,
            wages_paid: 2,
            ledger_seq: 10,
            cursor,
        },
        liquidating: false,
    }
}

#[test]
fn restored_payroll_rebuilds_totals_and_keeps_shared_wallet_priority() {
    let accounts = [debtor(Firm::Market, 1), debtor(Firm::Farm, 0)];
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Market, 0, 4).unwrap();
    claims.set(Firm::Farm, 0, 6).unwrap();
    claims.set(Firm::Farm, 1, 2).unwrap();
    let wallets = [u16::MAX - 5, 0];
    let checkpoint = PayrollCheckpoint::capture(&claims, &accounts, &wallets).unwrap();
    let mut restored = ClaimIndex::new(2).unwrap();
    restored.set(Firm::Farm, 1, 99).unwrap();
    let mut target_accounts = [accounts[1], accounts[0]];
    let mut target_wallets = [0; 2];
    checkpoint
        .restore(&mut restored, &mut target_accounts, &mut target_wallets)
        .unwrap();
    assert_eq!(restored.total(Firm::Farm), 8);
    assert_eq!(restored.total(Firm::Market), 4);
    assert_eq!(target_accounts, accounts);
    assert_eq!(target_wallets, wallets);

    assert_eq!(
        restored
            .settle_batch(&mut target_accounts, &mut target_wallets)
            .unwrap(),
        [4, 3]
    );
    assert_eq!(target_wallets, [u16::MAX, 2]);
    assert_eq!(restored.total(Firm::Market), 0);
    assert_eq!(restored.total(Firm::Farm), 5);
    assert_eq!(target_accounts.map(|debtor| debtor.account.cash), [1, 2]);
}

#[test]
fn invalid_checkpoints_leave_all_three_destinations_unchanged() {
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Farm, 0, 1).unwrap();
    let mut accounts = [debtor(Firm::Farm, 0), debtor(Firm::Market, 1)];
    let mut wallets = [6, 8];
    let old = PayrollCheckpoint::capture(&claims, &accounts, &wallets).unwrap();
    assert!(PayrollCheckpoint::capture(&claims, &accounts[1..], &wallets).is_err());
    let mut malformed = old.clone();
    malformed.version += 1;
    let mut other_owner = old.clone();
    other_owner.accounts[0].firm = Firm::Clinic;
    let mut duplicate_account = old.clone();
    duplicate_account.accounts[1] = duplicate_account.accounts[0];
    let mut duplicate_claim = old.clone();
    duplicate_claim.claims.push(duplicate_claim.claims[0]);
    let mut unknown_claim_owner = old.clone();
    unknown_claim_owner.claims[0].firm = Firm::Clinic;
    let mut invalid_cursor = old.clone();
    invalid_cursor.accounts[1].account.cursor = 2;
    let mut invalid_slot = old.clone();
    invalid_slot.claims[0].slot = 2;
    let mut wrong_size = old.clone();
    wrong_size.wallets.push(0);
    for invalid in [
        malformed,
        other_owner,
        duplicate_account,
        duplicate_claim,
        unknown_claim_owner,
        invalid_cursor,
        invalid_slot,
        wrong_size,
    ] {
        assert!(
            invalid
                .restore(&mut claims, &mut accounts, &mut wallets)
                .is_err()
        );
        assert_eq!(
            PayrollCheckpoint::capture(&claims, &accounts, &wallets).unwrap(),
            old
        );
    }
    let mut incompatible_index = ClaimIndex::new(3).unwrap();
    assert!(
        old.restore(&mut incompatible_index, &mut accounts, &mut wallets)
            .is_err()
    );
    assert_eq!(
        (accounts.as_slice(), wallets.as_slice()),
        (old.accounts.as_slice(), old.wallets.as_slice())
    );
    assert_eq!(incompatible_index.snapshot().count(), 0);
}
