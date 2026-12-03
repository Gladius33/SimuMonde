#![cfg(feature = "economy")]

use simumonde_agents::food_queue::{FoodMarket, MarketBranch, WholesaleSupplier};
use simumonde_agents::wage::{ArrearsAccount, Firm, claim_index::ClaimIndex};

fn market() -> FoodMarket {
    FoodMarket {
        cash: 20,
        stock: 10,
        price: 4,
        ledger_seq: 0,
        sales: 0,
    }
}

#[test]
fn central_market_only_spends_surplus_and_can_still_pay_arrears() {
    let mut claims = ClaimIndex::new(20).unwrap();
    claims.set(Firm::Market, 1, 4).unwrap();
    let mut jobs = [Some(Firm::Farm); 20];
    jobs[0] = Some(Firm::Market);
    let payroll = claims.reserves(&jobs).unwrap();
    let mut market = market();
    let mut supplier = WholesaleSupplier {
        stock: 100,
        cash: 0,
    };

    assert_eq!(
        market
            .restock_from_payroll(&mut supplier, &payroll, MarketBranch::Central, true, true)
            .unwrap()
            .quantity,
        10
    );
    assert_eq!(market.cash, 10);
    assert_eq!(
        market
            .restock_from_payroll(&mut supplier, &payroll, MarketBranch::Central, true, true)
            .unwrap()
            .quantity,
        0
    );
    let mut account = ArrearsAccount {
        cash: market.cash,
        wages_paid: 0,
        ledger_seq: market.ledger_seq,
        cursor: 0,
    };
    let mut wallets = [0; 20];
    assert_eq!(
        claims.settle(Firm::Market, &mut account, &mut wallets, false),
        Ok(4)
    );
    assert_eq!(account.cash + supplier.cash + u64::from(wallets[1]), 20);
}

#[test]
fn east_market_uses_only_its_own_reserve_without_touching_a_disconnected_supplier() {
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Market, 0, 100).unwrap();
    claims.set(Firm::EastMarket, 0, 4).unwrap();
    let payroll = claims
        .reserves(&[Some(Firm::Market), Some(Firm::EastMarket)])
        .unwrap();
    let mut market = market();
    let mut supplier = WholesaleSupplier {
        stock: 100,
        cash: 0,
    };
    let before = supplier;
    let blocked = market
        .restock_from_payroll(&mut supplier, &payroll, MarketBranch::East, true, false)
        .unwrap();
    assert_eq!((blocked.quantity, blocked.blocked_demand), (0, 20));
    assert_eq!(supplier, before);
    assert_eq!(market.cash, 20);

    let restocked = market
        .restock_from_payroll(&mut supplier, &payroll, MarketBranch::East, true, true)
        .unwrap();
    assert_eq!(restocked.quantity, 10);
    assert_eq!(market.cash, 10);
    assert_eq!(market.cash + supplier.cash, 20);
    assert_eq!(claims.total(Firm::EastMarket), 4);
}
