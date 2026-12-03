#![cfg(feature = "economy")]

use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{ClaimIndex, PayrollSettlement},
};

fn debtor(firm: Firm) -> PayrollSettlement {
    PayrollSettlement {
        firm,
        account: ArrearsAccount {
            cash: 10,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        },
        liquidating: false,
    }
}

#[test]
fn shared_wallet_headroom_follows_debtor_order_and_preserves_exact_balances() {
    for [first, second] in [[Firm::Farm, Firm::Market], [Firm::Market, Firm::Farm]] {
        let mut index = ClaimIndex::new(2).unwrap();
        index.set(first, 0, 8).unwrap();
        index.set(second, 0, 8).unwrap();
        index.set(second, 1, 4).unwrap();
        index.set(Firm::EastMarket, 0, 5).unwrap();
        let mut wallets = [u16::MAX - 10, 0];
        let mut debtors = [debtor(first), debtor(second)];

        assert_eq!(
            index.settle_batch(&mut debtors, &mut wallets).unwrap(),
            [8, 6]
        );
        assert_eq!(wallets, [u16::MAX, 4]);
        assert_eq!(debtors.map(|x| x.account.cash), [2, 4]);
        assert_eq!(debtors.map(|x| x.account.wages_paid), [8, 6]);
        assert_eq!(index.claim(first, 0), None);
        assert_eq!(index.claim(second, 0), Some(6));
        assert_eq!(index.claim(second, 1), None);
        assert_eq!(index.total(Firm::EastMarket), 5);
        let cash_after = debtors.iter().map(|x| x.account.cash).sum::<u64>()
            + wallets.iter().map(|&x| u64::from(x)).sum::<u64>();
        assert_eq!(cash_after, 20 + u64::from(u16::MAX - 10));

        let before = debtors;
        assert_eq!(
            index.settle_batch(&mut debtors, &mut wallets).unwrap(),
            [0, 0]
        );
        assert_eq!(debtors, before);
        assert_eq!(wallets, [u16::MAX, 4]);
    }
}

#[test]
fn invalid_later_debtors_never_commit_an_earlier_settlement() {
    let mut index = ClaimIndex::new(2).unwrap();
    index.set(Firm::Farm, 0, 8).unwrap();
    index.set(Firm::EastMarket, 0, 5).unwrap();
    let mut wallets = [0, 0];
    let claims_before = index.snapshot().collect::<Vec<_>>();
    let mut invalid_account = debtor(Firm::EastMarket);
    invalid_account.account.cursor = wallets.len();
    for invalid in [debtor(Firm::Farm), invalid_account] {
        let mut debtors = [debtor(Firm::Farm), invalid];
        let previous_accounts = debtors;
        assert!(index.settle_batch(&mut debtors, &mut wallets).is_err());
        assert_eq!(wallets, [0, 0]);
        assert_eq!(debtors, previous_accounts);
        assert_eq!(index.snapshot().collect::<Vec<_>>(), claims_before);
    }
    let east = PayrollSettlement {
        liquidating: true,
        ..debtor(Firm::EastMarket)
    };
    let mut debtors = [debtor(Firm::Farm), east];
    assert_eq!(
        index.settle_batch(&mut debtors, &mut wallets).unwrap(),
        [8, 0]
    );
    assert_eq!(wallets, [8, 0]);
    assert_eq!(debtors[1], east);
    assert_eq!(index.total(Firm::EastMarket), 5);
}
