#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        FoodMarket, MarketBranch, WholesaleSupplier,
        fiscal::FiscalLedger,
        regional_supply::{
            FarmDissolution, FarmDissolutionBlocker, FarmLiquidationAttempt, FarmLiquidationFile,
            FarmLiquidationSnapshot, FarmLiquidationWrite, RegionalSupplyCheckpoint,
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
        let path = std::env::temp_dir().join(format!(
            "simumonde-394-dissolution-{}-{name}",
            std::process::id()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn actors(farm_cash: u64) -> [PayrollSettlement; 2] {
    [(Firm::Farm, farm_cash, true), (Firm::Market, 100, false)].map(|(firm, cash, liquidating)| {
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

fn estate(
    stock: u64,
    cash: u64,
    debtor_claim: u64,
    credits: [f32; 2],
    remainders: [f64; 2],
) -> FarmLiquidationFile {
    let mut claims = ClaimIndex::new(2).unwrap();
    claims.set(Firm::Farm, 0, debtor_claim).unwrap();
    // An obligation belonging to another employer is not part of this estate.
    claims.set(Firm::Market, 1, 7).unwrap();
    FarmLiquidationFile::new(
        RegionalSupplyCheckpoint {
            branch: MarketBranch::Central,
            closures: RoadNetwork::default().closure_checkpoint(),
            farm: WholesaleSupplier { stock, cash },
            market: FoodMarket {
                stock: 0,
                cash: 100,
                price: 4,
                ledger_seq: 0,
                sales: 0,
            },
            blocked_periods: 0,
        },
        &FiscalLedger::from_legacy_without_tax(6000, 0, 0).unwrap(),
        0,
        FarmLiquidationSnapshot {
            accounts: &actors(cash),
            claims: &claims,
            credits: &credits,
            farm_remainders: &remainders,
            wallets: &[20, 50],
        },
    )
    .unwrap()
}

fn restore_money(owner: &FarmLiquidationFile) -> u64 {
    let mut fiscal = FiscalLedger::from_legacy_without_tax(0, 0, 0).unwrap();
    let mut claims = ClaimIndex::new(2).unwrap();
    let mut accounts = actors(0);
    let mut wallets = [0; 2];
    let mut credits = [0.0; 2];
    let mut remainders = [0.0; 2];
    owner
        .liquidation()
        .restore(
            &mut fiscal,
            &mut claims,
            &mut accounts,
            &mut wallets,
            PayrollWorkColumns {
                firm: Firm::Farm,
                credits: &mut credits,
                remainders: &mut remainders,
            },
        )
        .unwrap();
    assert_eq!(claims.claim(Firm::Market, 1), Some(7));
    fiscal.checkpoint().treasury
        + accounts
            .iter()
            .map(|account| account.account.cash)
            .sum::<u64>()
        + wallets.into_iter().map(u64::from).sum::<u64>()
}

fn observe(
    label: &str,
    owner: &FarmLiquidationFile,
    result: Option<&FarmDissolution>,
    initial_money: u64,
) {
    let (_, reference) = include_str!("../../../fixtures/farm-dissolution-v0.4.126.tsv")
        .lines()
        .skip(1)
        .filter_map(|row| row.split_once('\t'))
        .find(|(row, _)| *row == label)
        .unwrap();
    let life = if owner.is_dissolved() {
        "dissolved"
    } else {
        "liquidating"
    };
    let (applied, blockers) = match result {
        Some(FarmDissolution::Dissolved) => ("true", "-".into()),
        Some(FarmDissolution::AlreadyDissolved) => ("false", "-".into()),
        Some(FarmDissolution::Blocked(blockers)) => (
            "rejected",
            blockers
                .iter()
                .map(|blocker| {
                    use FarmDissolutionBlocker::*;
                    match blocker {
                        Employees => "employees",
                        Stock => "stock",
                        Cash => "cash",
                        Arrears => "arrears",
                        AccruedSeconds => "accruedSeconds",
                        RemainderSeconds => "remainderSeconds",
                    }
                })
                .collect::<Vec<_>>()
                .join(","),
        ),
        None => ("-", "-".into()),
    };
    assert_eq!(
        format!(
            "{life}\t{blockers}\t{applied}\t{}",
            restore_money(owner) - initial_money
        ),
        reference
    );
}

fn step(id: u64) -> FarmLiquidationAttempt<'static> {
    FarmLiquidationAttempt {
        id,
        world_seconds: 300 * id,
        seller_closed: true,
        buyer_open: true,
        limit: 120,
        assignments: &[None, Some(Firm::Market)],
    }
}

#[test]
fn cleared_estate_is_an_irreversible_durable_tombstone_without_money_movement() {
    let temp = Temp::new("retired");
    let path = temp.0.join("estate");
    // Credit belonging to the other job remains outside this estate.
    let mut live = estate(7, 0, 5, [0.0, 200.0], [0.0; 2]);
    assert!(matches!(
        live.advance_and_save(&path, step(1)).unwrap(),
        FarmLiquidationWrite::Applied(_)
    ));
    assert_eq!(live.supply().farm, WholesaleSupplier { stock: 0, cash: 0 });
    let initial_money = restore_money(&live);
    let old = command_checkpoint::load(&path).unwrap().state;
    assert_eq!(&old[..8], b"SMRLIQ01");
    drop(live);

    let mut estate = FarmLiquidationFile::open_file(&path).unwrap();
    observe("clear", &estate, None, initial_money);
    assert!(
        estate
            .dissolve_and_save(&temp.0.join("missing/state"), true, step(1).assignments)
            .is_err()
    );
    assert!(
        estate
            .dissolve_and_save(&path, false, step(1).assignments)
            .is_err()
    );
    assert!(estate.dissolve_and_save(&path, true, &[None]).is_err());
    assert!(!estate.is_dissolved());
    assert_eq!(command_checkpoint::load(&path).unwrap().state, old);

    let outcome = estate
        .dissolve_and_save(&path, true, step(1).assignments)
        .unwrap();
    observe("retired", &estate, Some(&outcome), initial_money);
    assert_eq!(estate.last_attempt(), Some(1));
    let now = command_checkpoint::load(&path).unwrap().state;
    assert_eq!(&now[..8], b"SMRLIQ02");
    assert_eq!(old[8..], now[8..], "only the lifecycle tag changes");
    drop(estate);

    let mut reopened = FarmLiquidationFile::open_file(&path).unwrap();
    let outcome = reopened
        .dissolve_and_save(&path, true, step(1).assignments)
        .unwrap();
    observe("reloaded-repeat", &reopened, Some(&outcome), initial_money);
    assert!(reopened.advance_and_save(&path, step(2)).is_err());
    assert_eq!(
        reopened.advance_and_save(&path, step(1)).unwrap(),
        FarmLiquidationWrite::AlreadyCommitted
    );
    assert_eq!(command_checkpoint::load(&path).unwrap().state, now);

    assert!(reopened.set_closed_and_save(&path, 1, 10, true).unwrap());
    assert!(
        FarmLiquidationFile::open_file(&path)
            .unwrap()
            .is_dissolved()
    );
}

#[test]
fn residual_assets_work_or_forged_terminal_frame_cannot_publish() {
    let temp = Temp::new("blockers");
    for (label, mut estate, assignments) in [
        (
            "assets",
            estate(1, 2, 3, [0.0; 2], [0.0; 2]),
            [None, Some(Firm::Market)],
        ),
        (
            "work",
            estate(0, 0, 0, [200.0, 0.0], [19.5, 0.0]),
            [Some(Firm::Farm), None],
        ),
    ] {
        let path = temp.0.join(label);
        estate.save_file(&path).unwrap();
        let initial_money = restore_money(&estate);
        let before = std::fs::read(&path).unwrap();
        let result = estate.dissolve_and_save(&path, true, &assignments).unwrap();
        observe(label, &estate, Some(&result), initial_money);
        assert_eq!(std::fs::read(&path).unwrap(), before);

        // A CRC-valid frame cannot describe a dissolved farm with remaining
        // persisted assets, claims or debtor work remainder.
        let mut state = command_checkpoint::load(&path).unwrap().state;
        state[..8].copy_from_slice(b"SMRLIQ02");
        let tampered = temp.0.join(format!("{label}-invalid"));
        command_checkpoint::save(&tampered, &state, &CommandReceipts::default()).unwrap();
        assert!(FarmLiquidationFile::open_file(&tampered).is_err());
    }
}
