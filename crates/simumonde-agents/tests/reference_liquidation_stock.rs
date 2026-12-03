#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        FoodMarket, MarketBranch, WholesaleSupplier,
        regional_supply::{
            FarmEstateSale, FarmEstateSaleAccounts, RegionalSupply, RegionalSupplyCheckpoint,
            RegionalSupplyError, RegionalSupplyFile,
        },
    },
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
    },
};

const MAX_SAFE: u64 = 9_007_199_254_740_991;

struct Estate {
    supply: RegionalSupply,
    claims: ClaimIndex,
    seller: PayrollSettlement,
    buyer: PayrollSettlement,
}

fn account(firm: Firm, cash: u64, liquidating: bool) -> PayrollSettlement {
    PayrollSettlement {
        firm,
        liquidating,
        account: ArrearsAccount {
            cash,
            cursor: 0,
            ledger_seq: 0,
            wages_paid: 0,
        },
    }
}

impl Estate {
    fn new(stock: u64, cash: u64, sequence: u64) -> Self {
        Self::open(RegionalSupplyCheckpoint {
            branch: MarketBranch::Central,
            closures: RoadNetwork::default().closure_checkpoint(),
            farm: WholesaleSupplier { stock: 50, cash: 0 },
            market: FoodMarket {
                stock,
                cash,
                price: 4,
                ledger_seq: sequence,
                sales: 0,
            },
            blocked_periods: 0,
        })
    }

    fn open(saved: RegionalSupplyCheckpoint) -> Self {
        let seller = account(Firm::Farm, saved.farm.cash, true);
        let buyer = account(Firm::Market, saved.market.cash, false);
        Self {
            supply: RegionalSupply::from_checkpoint(saved).unwrap(),
            claims: ClaimIndex::new(1).unwrap(),
            seller,
            buyer,
        }
    }

    fn sell(&mut self, closed: bool, limit: u64) -> Result<FarmEstateSale, RegionalSupplyError> {
        self.supply.sell_farm_estate_stock(
            closed,
            true,
            limit,
            FarmEstateSaleAccounts {
                seller: &mut self.seller,
                buyer: &mut self.buyer,
                claims: &self.claims,
                assignments: &[None],
            },
        )
    }
}

#[test]
fn historical_sale_preserves_money_stock_and_on_reopen_fills_no_extra_stock() {
    // v0.4.126 case 119: 50 + 100 stock, cash 0 + 30;
    // 20 exchanged, market price 2, one ledger entry, replay 0.
    let mut estate = Estate::new(100, 30, 0);
    let transfer = estate.sell(true, 120).unwrap().transfer.unwrap();
    let state = estate.supply.checkpoint();
    assert_eq!(
        (transfer.amount, transfer.sequence, state.market.price),
        (20, 1, 2)
    );
    assert_eq!((state.farm.cash, state.market.cash), (20, 10));
    assert_eq!(
        (estate.seller.account.cash, estate.buyer.account.cash),
        (20, 10)
    );
    assert_eq!((state.farm.stock, state.market.stock), (30, 120));

    let path = std::env::temp_dir().join(format!("simumonde-liq-stock-{}.bin", std::process::id()));
    RegionalSupplyFile::new(state)
        .unwrap()
        .save_file(&path)
        .unwrap();
    let reopened = RegionalSupplyFile::open_file(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    // Corridor balances reopen; payroll/lifecycle links are supplied
    // separately (no joint sale/settlement file is implied).
    let mut recovered = Estate::open(reopened.checkpoint());
    assert_eq!(recovered.sell(true, 120).unwrap().quantity, 0);
    assert_eq!(recovered.supply.checkpoint(), reopened.checkpoint());
}

#[test]
fn historical_retained_payroll_reserve_and_real_road_cut_constrain_sale() {
    // Case 121: 20 buyer cash and 15 original debtor arrears -> at
    // most five affordable units; the real native corridor can be cut.
    let mut estate = Estate::new(0, 20, 0);
    estate.claims.set(Firm::Market, 0, 15).unwrap();
    estate.supply.set_closed(1, 10, true).unwrap();
    let blocked = estate.supply.checkpoint();
    let result = estate.sell(true, 120).unwrap();
    assert!(result.route.is_empty());
    assert_eq!(result.quantity, 0);
    assert_eq!(estate.supply.checkpoint(), blocked);
    estate.supply.set_closed(1, 10, false).unwrap();
    assert_eq!(estate.sell(true, 120).unwrap().quantity, 5);
    assert_eq!(estate.buyer.account.cash, 15);
    assert_eq!(estate.claims.claim(Firm::Market, 0), Some(15));
    assert_eq!(estate.supply.checkpoint().farm.stock, 45);
}

#[test]
fn invalid_contract_and_exhausted_ledger_publish_nothing() {
    // Case 120: open seller, invalid buyer identity / limit and sequence overflow.
    let mut estate = Estate::new(0, 100, MAX_SAFE);
    let saved = estate.supply.checkpoint();
    let seller = estate.seller;
    let buyer = estate.buyer;
    assert!(estate.sell(false, 120).is_err());
    assert!(estate.sell(true, 0).is_err());
    estate.buyer.firm = Firm::Farm;
    assert!(estate.sell(true, 120).is_err());
    estate.buyer = buyer;
    assert!(matches!(
        estate.sell(true, 120),
        Err(RegionalSupplyError::CounterOverflow)
    ));
    assert_eq!(estate.supply.checkpoint(), saved);
    assert_eq!(estate.seller, seller);
    assert_eq!(estate.buyer, buyer);
}
