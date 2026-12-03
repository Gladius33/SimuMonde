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
