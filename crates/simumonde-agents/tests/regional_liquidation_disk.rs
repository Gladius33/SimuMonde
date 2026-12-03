#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        FoodMarket, MarketBranch, WholesaleSupplier,
        fiscal::FiscalLedger,
        regional_supply::{
            FarmLiquidationAttempt, FarmLiquidationFile, FarmLiquidationSnapshot,
            FarmLiquidationWrite, RegionalSupplyCheckpoint,
        },
    },
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
        payroll_checkpoint::PayrollWorkColumns,
    },
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::PathBuf;

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("simumonde-liq313-{}-{name}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn actors() -> [PayrollSettlement; 2] {
    [(Firm::Farm, 0, true), (Firm::Market, 100, false)].map(|(firm, cash, liquidating)| {
        PayrollSettlement {
            firm,
            liquidating,
            account: ArrearsAccount {
                cash,
                cursor: 0,
                wages_paid: 0,
                ledger_seq: 0,
            },
        }
    })
}

fn new_file() -> FarmLiquidationFile {
    let supply = RegionalSupplyCheckpoint {
        branch: MarketBranch::Central,
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { stock: 10, cash: 0 },
        market: FoodMarket {
            stock: 0,
            cash: 100,
            price: 4,
            ledger_seq: 0,
            sales: 0,
        },
        blocked_periods: 0,
    };
    let mut claims = ClaimIndex::new(1).unwrap();
    claims.set(Firm::Farm, 0, 6).unwrap();
    FarmLiquidationFile::new(
        supply,
        &FiscalLedger::from_legacy_without_tax(6000, 0, 0).unwrap(),
        0,
        FarmLiquidationSnapshot {
            accounts: &actors(),
            claims: &claims,
            wallets: &[0],
            credits: &[0.0],
            farm_remainders: &[0.25],
        },
    )
    .unwrap()
}

fn step(id: u64, limit: u64) -> FarmLiquidationAttempt<'static> {
    FarmLiquidationAttempt {
        id,
        world_seconds: 300 * id,
        seller_closed: true,
        buyer_open: true,
        limit,
        assignments: &[None],
    }
}

#[test]
fn actual_restarts_hold_operation_key_and_continue_only_eligible_remainder() {
    let temp = Temp::new("reopen");
    let path = temp.0.join("estate");
    let mut runtime = new_file();
    runtime.set_closed_and_save(&path, 1, 10, true).unwrap();
    let mut runtime = FarmLiquidationFile::open_file(&path).unwrap();
    let FarmLiquidationWrite::Applied(blocked) =
        runtime.advance_and_save(&path, step(1, 5)).unwrap()
    else {
        panic!("expected application")
    };
    assert!(blocked.sale.unwrap().route.is_empty());
    assert_eq!(blocked.settlement.payroll.allocated, 0);
    runtime.set_closed_and_save(&path, 1, 10, false).unwrap();
    let FarmLiquidationWrite::Applied(partial) =
        runtime.advance_and_save(&path, step(2, 5)).unwrap()
    else {
        panic!("expected application")
    };
    assert_eq!(partial.sale.unwrap().quantity, 5);
    assert_eq!(partial.settlement.payroll.allocated, 5);
    assert!(partial.settlement.residual.is_none());

    let mut runtime = FarmLiquidationFile::open_file(&path).unwrap();
    assert_eq!(runtime.last_attempt(), Some(2));
    assert_eq!(runtime.supply().farm.stock, 5);
    let unchanged = std::fs::read(&path).unwrap();
    assert_eq!(
        runtime.advance_and_save(&path, step(2, 120)).unwrap(),
        FarmLiquidationWrite::AlreadyCommitted
    );
    assert_eq!(std::fs::read(&path).unwrap(), unchanged);
    let FarmLiquidationWrite::Applied(finalized) =
        runtime.advance_and_save(&path, step(3, 120)).unwrap()
    else {
        panic!("expected application")
    };
    assert_eq!(finalized.sale.unwrap().quantity, 5);
    assert_eq!(finalized.settlement.payroll.allocated, 2);
    assert_eq!(finalized.settlement.residual.unwrap().amount, 3);

    let mut runtime = FarmLiquidationFile::open_file(&path).unwrap();
    let mut fiscal = FiscalLedger::from_legacy_without_tax(0, 0, 0).unwrap();
    let mut claims = ClaimIndex::new(1).unwrap();
    let mut accounts = actors();
    let mut wallets = [0];
    let mut remainders = [25.0];
    assert_eq!(
        runtime
            .liquidation()
            .restore(
                &mut fiscal,
                &mut claims,
                &mut accounts,
                &mut wallets,
                PayrollWorkColumns {
                    firm: Firm::Farm,
                    credits: &mut [0.0],
                    remainders: &mut remainders,
                }
            )
            .unwrap(),
        900
    );
    assert_eq!(wallets, [7]);
    assert_eq!(remainders, [0.0]);
    assert_eq!(accounts[0].account.cash, 0);
    assert_eq!(accounts[1].account.cash, 90);
    assert_eq!(runtime.supply().market.cash, 90);
    assert_eq!(fiscal.checkpoint().treasury, 6003);
    assert_eq!(fiscal.checkpoint().ledger_seq, 1);
    assert!(runtime.advance_and_save(&path, step(2, 5)).is_err());
    assert_eq!(
        runtime.advance_and_save(&path, step(3, 120)).unwrap(),
        FarmLiquidationWrite::AlreadyCommitted
    );
}

#[test]
fn failed_late_write_and_incoherent_cash_frame_publish_nothing() {
    let temp = Temp::new("reject");
    let path = temp.0.join("estate");
    let mut runtime = new_file();
    runtime.save_file(&path).unwrap();
    let before = runtime.supply();
    let raw = std::fs::read(&path).unwrap();
    assert!(
        runtime
            .advance_and_save(&temp.0.join("missing/state"), step(1, 120))
            .is_err()
    );
    assert_eq!(runtime.supply(), before);
    assert_eq!(runtime.last_attempt(), None);
    assert_eq!(std::fs::read(&path).unwrap(), raw);

    let mut body = command_checkpoint::load(&path).unwrap().state;
    // Outer tag + length, then regional tag/flags/marker, then farm cash.
    let farm_cash = 8 + 2 + 8 + 1 + 1 + 8;
    body[farm_cash] = 9;
    let bad = temp.0.join("bad");
    command_checkpoint::save(&bad, &body, &CommandReceipts::default()).unwrap();
    assert!(FarmLiquidationFile::open_file(&bad).is_err());
    assert!(matches!(
        runtime.advance_and_save(&path, step(1, 120)).unwrap(),
        FarmLiquidationWrite::Applied(_)
    ));
}
