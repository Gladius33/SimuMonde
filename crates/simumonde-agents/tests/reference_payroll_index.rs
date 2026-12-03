#![cfg(feature = "economy")]

use simumonde_agents::wage::{
    Firm,
    claim_index::{ClaimIndex, IndexedClaim},
};

const MAX_SAFE: u64 = 9_007_199_254_740_991;

#[test]
fn historical_claim_totals_recover_after_saturation_and_deletion() {
    let mut index = ClaimIndex::new(10).unwrap();
    index.set(Firm::Farm, 0, MAX_SAFE).unwrap();
    index.set(Firm::Farm, 1, 9).unwrap();
    index.set(Firm::Clinic, 0, 7).unwrap();
    assert_eq!(index.total(Firm::Farm), MAX_SAFE);
    assert_eq!(index.exact_total(Firm::Farm), u128::from(MAX_SAFE) + 9);

    index.set(Firm::Farm, 0, 0).unwrap();
    assert_eq!(index.total(Firm::Farm), 9);
    index.set(Firm::Farm, 1, 2).unwrap();
    assert_eq!(index.total(Firm::Farm), 2);
    assert_eq!(index.total(Firm::Clinic), 7);
    // Negative debt is not representable in this typed API. Reject a native
    // out-of-domain amount without changing the prior valid balance.
    assert!(index.set(Firm::Farm, 1, MAX_SAFE + 1).is_err());
    assert_eq!(index.total(Firm::Farm), 2);
    index.clear();
    assert_eq!(index.total(Firm::Clinic), 0);
    assert_eq!(index.snapshot().count(), 0);
}

#[test]
fn claims_rebuild_totals_and_bad_restore_does_not_replace_them() {
    let mut index = ClaimIndex::new(20).unwrap();
    index.set(Firm::Farm, 1, 4).unwrap();
    index.set(Firm::Farm, 0, 8).unwrap();
    index.set(Firm::EastMarket, 0, 2).unwrap();
    let rows = index.snapshot().collect::<Vec<_>>();
    assert_eq!(
        rows.iter().map(|x| (x.firm, x.slot)).collect::<Vec<_>>(),
        [(Firm::Farm, 0), (Firm::Farm, 1), (Firm::EastMarket, 0)]
    );

    let mut restored = ClaimIndex::new(20).unwrap();
    restored.restore(&rows).unwrap();
    assert_eq!(restored.total(Firm::Farm), 12);
    assert_eq!(restored.total(Firm::EastMarket), 2);
    assert!(restored.restore(&[rows[1], rows[1]]).is_err());
    assert!(
        restored
            .restore(&[IndexedClaim {
                slot: 20,
                ..rows[0]
            }])
            .is_err()
    );
    assert!(
        restored
            .restore(&[IndexedClaim { due: 0, ..rows[0] }])
            .is_err()
    );
    assert_eq!(restored.snapshot().collect::<Vec<_>>(), rows);
    assert_eq!(restored.total(Firm::Farm), 12);
    assert_eq!(restored.claim(Firm::EastMarket, 0), Some(2));
}

#[test]
fn restored_index_is_updated_by_settlement_without_mixing_debtors() {
    use simumonde_agents::wage::ArrearsAccount;
    let mut claims = ClaimIndex::new(20).unwrap();
    claims.set(Firm::Farm, 0, 8).unwrap();
    claims.set(Firm::Farm, 1, 4).unwrap();
    claims.set(Firm::Clinic, 0, 6).unwrap();
    let rows = claims.snapshot().collect::<Vec<_>>();
    claims.clear();
    claims.restore(&rows).unwrap();

    let mut account = ArrearsAccount {
        cash: 5,
        wages_paid: 0,
        ledger_seq: 0,
        cursor: 0,
    };
    let mut wallets = [0; 20];
    assert_eq!(claims.total(Firm::Farm), 12);
    assert_eq!(
        claims.settle(Firm::Farm, &mut account, &mut wallets, false),
        Ok(5)
    );
    assert_eq!(claims.total(Firm::Farm), 7);
    assert_eq!(claims.total(Firm::Clinic), 6);
    assert_eq!(wallets.iter().map(|&x| u64::from(x)).sum::<u64>(), 5);
    assert_eq!(account.cash, 0);
    assert_eq!(
        claims.settle(Firm::Farm, &mut account, &mut wallets, false),
        Ok(0)
    );
    assert_eq!(claims.total(Firm::Farm), 7);

    account.cash = 7;
    assert_eq!(
        claims.settle(Firm::Farm, &mut account, &mut wallets, false),
        Ok(7)
    );
    assert_eq!(claims.total(Firm::Farm), 0);
    assert_eq!(claims.total(Firm::Clinic), 6);
    assert_eq!(claims.snapshot().count(), 1);
}

#[test]
fn invalid_indexed_settlement_is_atomic() {
    use simumonde_agents::wage::ArrearsAccount;
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Farm, 1, 4).unwrap();
    let mut wallets = [1, 0];
    let mut account = ArrearsAccount {
        cash: 5,
        wages_paid: 0,
        ledger_seq: 0,
        cursor: 2,
    };
    let before = account;
    assert!(
        claims
            .settle(Firm::Farm, &mut account, &mut wallets, false)
            .is_err()
    );
    account.cursor = 0;
    assert!(
        claims
            .settle(Firm::Farm, &mut account, &mut wallets[..1], false)
            .is_err()
    );
    assert_eq!(
        account,
        ArrearsAccount {
            cursor: 0,
            ..before
        }
    );
    assert_eq!(wallets, [1, 0]);
    assert_eq!(claims.total(Firm::Farm), 4);
    assert_eq!(
        claims.settle(Firm::Farm, &mut account, &mut wallets, true),
        Ok(0)
    );
    assert_eq!(
        account,
        ArrearsAccount {
            cursor: 0,
            ..before
        }
    );
    assert_eq!(wallets, [1, 0]);
    assert_eq!(claims.total(Firm::Farm), 4);
}

#[test]
fn restored_payroll_reserves_keep_debts_with_original_firms() {
    use simumonde_agents::wage::claim_index::PayrollPosition;
    let mut index = ClaimIndex::new(20).unwrap();
    // Agent zero has left the market. Agent one works for the clinic but
    // previously worked for the farm. Employer assignments are not debts.
    let mut employed = [Some(Firm::Farm); 20];
    employed[1] = Some(Firm::Clinic);
    employed[2] = Some(Firm::Market);
    index.set(Firm::Market, 0, 4).unwrap();
    index.set(Firm::Farm, 1, 7).unwrap();
    let snapshot = index.snapshot().collect::<Vec<_>>();
    let mut restored = ClaimIndex::new(20).unwrap();
    restored.restore(&snapshot).unwrap();
    let positions = restored.reserves(&employed).unwrap();
    assert_eq!(positions, index.reserves(&employed).unwrap());
    assert_eq!(
        positions.for_firm(Firm::Farm),
        PayrollPosition {
            employees: 18,
            arrears: 7,
            reserve: 115
        }
    );
    assert_eq!(
        positions.for_firm(Firm::Clinic),
        PayrollPosition {
            employees: 1,
            arrears: 0,
            reserve: 6
        }
    );
    assert_eq!(
        positions.for_firm(Firm::Market),
        PayrollPosition {
            employees: 1,
            arrears: 4,
            reserve: 10
        }
    );
}

#[test]
fn moving_an_employee_moves_the_provision_not_the_debt() {
    use simumonde_agents::wage::claim_index::PayrollPosition;
    let mut index = ClaimIndex::new(100).unwrap();
    let mut employed = [None; 100];
    employed[4] = Some(Firm::EastMarket);
    index.set(Firm::EastMarket, 4, 7).unwrap();
    assert_eq!(
        index
            .reserves(&employed)
            .unwrap()
            .for_firm(Firm::EastMarket),
        PayrollPosition {
            employees: 1,
            arrears: 7,
            reserve: 13
        }
    );

    employed[4] = Some(Firm::Market);
    let mut restored = ClaimIndex::new(100).unwrap();
    restored
        .restore(&index.snapshot().collect::<Vec<_>>())
        .unwrap();
    let positions = restored.reserves(&employed).unwrap();
    assert_eq!(
        positions.for_firm(Firm::EastMarket),
        PayrollPosition {
            employees: 0,
            arrears: 7,
            reserve: 7
        }
    );
    assert_eq!(
        positions.for_firm(Firm::Market),
        PayrollPosition {
            employees: 1,
            arrears: 0,
            reserve: 6
        }
    );
    assert!(restored.reserves(&employed[..99]).is_err());
    index.set(Firm::Market, 4, MAX_SAFE).unwrap();
    assert_eq!(
        index
            .reserves(&employed)
            .unwrap()
            .for_firm(Firm::Market)
            .reserve,
        MAX_SAFE
    );
}
