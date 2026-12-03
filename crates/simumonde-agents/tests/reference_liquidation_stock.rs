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

use simumonde_agents::{
    food_queue::{
        fiscal::FiscalLedger,
        regional_supply::{FarmLiquidation, FarmLiquidationAccounts},
    },
    wage::claim_index::ClosedPayrollWork,
};

fn composition_estate(market_stock: u64) -> Estate {
    let baseline = Estate::new(market_stock, 100, 0);
    let mut saved = baseline.supply.checkpoint();
    saved.farm.stock = 10;
    let mut estate = Estate::open(saved);
    estate.claims.set(Firm::Farm, 0, 7).unwrap();
    estate
}

fn advance(
    estate: &mut Estate,
    fiscal: &mut FiscalLedger,
    wallet: &mut [u16; 1],
) -> Result<FarmLiquidation, RegionalSupplyError> {
    estate.supply.advance_farm_liquidation(
        true,
        true,
        120,
        FarmLiquidationAccounts {
            fiscal,
            seller: &mut estate.seller,
            buyer: &mut estate.buyer,
            claims: &mut estate.claims,
            work: ClosedPayrollWork {
                assignments: &[None],
                credits: &mut [0.0],
                debtor_remainders: &mut [0.0],
                wallets: wallet,
            },
        },
    )
}

#[test]
fn archived_ordered_farm_orchestration_sale_wages_and_surplus() {
    // Measured v0.4.126 orchestration estate: 10 sale, 7 wages, 3 to
    // treasury. Native separate wholesale/payroll/public ledgers emit
    // three entries collectively; historical radiation is out of scope.
    let mut estate = composition_estate(0);
    let mut fiscal = FiscalLedger::from_legacy_without_tax(6000, 0, 0).unwrap();
    let mut wallet = [0];
    let report = advance(&mut estate, &mut fiscal, &mut wallet).unwrap();
    let state = estate.supply.checkpoint();
    assert_eq!(report.sale.unwrap().quantity, 10);
    assert_eq!(report.settlement.payroll.allocated, 7);
    assert_eq!(report.settlement.residual.unwrap().amount, 3);
    assert_eq!(fiscal.checkpoint().treasury, 6003);
    assert_eq!(wallet, [7]);
    assert_eq!(
        (estate.seller.account.cash, estate.buyer.account.cash),
        (0, 90)
    );
    assert_eq!((state.farm.stock, state.market.stock), (0, 10));
    assert_eq!((state.farm.cash, state.market.cash), (0, 90));
    assert_eq!(
        state.market.ledger_seq + estate.seller.account.ledger_seq + fiscal.checkpoint().ledger_seq,
        3
    );
    assert_eq!(
        state.farm.cash + state.market.cash + u64::from(wallet[0]) + fiscal.checkpoint().treasury,
        6100
    );
    let replay = advance(&mut estate, &mut fiscal, &mut wallet).unwrap();
    assert_eq!(replay.sale.unwrap().quantity, 0);
    assert_eq!(replay.settlement.payroll.allocated, 0);
    assert_eq!(replay.settlement.residual.unwrap().sequence, None);
}

#[test]
fn blocked_buyer_retains_claims_until_capacity_reopens() {
    let mut estate = composition_estate(120);
    let mut fiscal = FiscalLedger::from_legacy_without_tax(6000, 0, 0).unwrap();
    let mut wallet = [0];
    let first = advance(&mut estate, &mut fiscal, &mut wallet).unwrap();
    assert_eq!(first.sale.unwrap().quantity, 0);
    assert_eq!(first.settlement.payroll.allocated, 0);
    assert!(first.settlement.residual.is_none());
    assert_eq!(estate.claims.claim(Firm::Farm, 0), Some(7));
    assert_eq!(estate.supply.checkpoint().farm.stock, 10);
    let mut open = estate.supply.checkpoint();
    open.market.stock = 0;
    estate.supply.restore(open).unwrap();
    let next = advance(&mut estate, &mut fiscal, &mut wallet).unwrap();
    assert_eq!(next.sale.unwrap().quantity, 10);
    assert_eq!(next.settlement.payroll.allocated, 7);
    assert_eq!(next.settlement.residual.unwrap().amount, 3);
}

#[test]
fn public_ledger_overflow_rolls_back_sale_and_payroll_together() {
    let mut estate = composition_estate(0);
    let saved = estate.supply.checkpoint();
    let mut fiscal = FiscalLedger::from_legacy_without_tax(6000, MAX_SAFE, 0).unwrap();
    let public = fiscal.checkpoint();
    let mut wallet = [0];
    assert!(advance(&mut estate, &mut fiscal, &mut wallet).is_err());
    assert_eq!(estate.supply.checkpoint(), saved);
    assert_eq!(fiscal.checkpoint(), public);
    assert_eq!(wallet, [0]);
    assert_eq!(estate.claims.claim(Firm::Farm, 0), Some(7));
    assert_eq!(estate.seller, account(Firm::Farm, 0, true));
    assert_eq!(estate.buyer, account(Firm::Market, 100, false));
}
