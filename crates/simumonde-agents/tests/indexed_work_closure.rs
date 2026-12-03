#![cfg(feature = "economy")]

use simumonde_agents::wage::{ArrearsAccount, Firm, claim_index::ClaimIndex};

#[test]
fn the_original_debtor_pays_closure_arrears_without_a_manual_transfer() {
    let mut index = ClaimIndex::new(4).unwrap();
    index.set(Firm::Market, 0, 2).unwrap();
    index.set(Firm::EastMarket, 0, 8).unwrap();
    let mut credits = [799.0, 400.0, 450.0, 975.0];
    let mut remainders = [2.0, 0.0, 0.0, 0.0];
    let report = index
        .close_work(Firm::Market, &mut credits, &mut remainders, &[2, 0])
        .unwrap();
    assert_eq!(
        report
            .iter()
            .map(|x| (x.slot, x.accrued))
            .collect::<Vec<_>>(),
        [(2, 1), (0, 2)]
    );
    assert_eq!(index.total(Firm::Market), 5);
    assert_eq!(index.total(Firm::EastMarket), 8);
    assert_eq!(credits, [0.0, 400.0, 0.0, 975.0]);
    assert_eq!(remainders, [1.0, 0.0, 50.0, 0.0]);
    let mut account = ArrearsAccount {
        cash: 5,
        wages_paid: 0,
        ledger_seq: 0,
        cursor: 0,
    };
    let mut wallets = [0; 4];
    assert_eq!(
        index.settle(Firm::Market, &mut account, &mut wallets, false),
        Ok(5)
    );
    assert_eq!(wallets, [4, 0, 1, 0]);
    assert_eq!(index.total(Firm::Market), 0);
    assert_eq!(index.total(Firm::EastMarket), 8);
    assert_eq!(account.cash, 0);
    assert!(
        index
            .close_work(Firm::Market, &mut credits, &mut remainders, &[2, 0])
            .unwrap()
            .iter()
            .all(|x| x.accrued == 0)
    );
    assert_eq!(index.total(Firm::Market), 0);
    assert_eq!(remainders, [1.0, 0.0, 50.0, 0.0]);
}

#[test]
fn late_overflow_never_publishes_any_closure_balance() {
    const MAX_SAFE: u64 = 9_007_199_254_740_991;
    let mut index = ClaimIndex::new(2).unwrap();
    index.set(Firm::Market, 1, MAX_SAFE).unwrap();
    index.set(Firm::EastMarket, 0, 6).unwrap();
    let mut credits = [800.0, 401.0];
    let mut remainders = [29.0, 0.0];
    let columns = (credits, remainders);
    let claims = index.snapshot().collect::<Vec<_>>();
    for slots in [[0, 0], [0, 2], [0, 1]] {
        assert!(
            index
                .close_work(Firm::Market, &mut credits, &mut remainders, &slots)
                .is_err()
        );
        assert_eq!((credits, remainders), columns);
        assert_eq!(index.snapshot().collect::<Vec<_>>(), claims);
        assert_eq!(index.exact_total(Firm::Market), u128::from(MAX_SAFE));
        assert_eq!(index.exact_total(Firm::EastMarket), 6);
    }
}
