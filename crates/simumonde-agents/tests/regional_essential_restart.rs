#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        EastMarketStaffCycle, FoodMarket, MarketAvailability, MarketBranch, MarketOperatingState,
        MarketPeriodCheckpoint, MarketPeriodState, WholesaleSupplier,
        fiscal::{
            EssentialAidBudget, EssentialPayrollPeriod, FiscalLedger, RegionalEssentialAdvance,
            RegionalEssentialCheckpoint, RegionalEssentialFile,
        },
        regional_supply::{RegionalPayrollPolicy, RegionalSupplyCheckpoint},
    },
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{IndexedClaim, PayrollSettlement},
    },
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::PathBuf;

const OPEN: RegionalPayrollPolicy = RegionalPayrollPolicy {
    market_open: true,
    staffing: MarketOperatingState {
        central: MarketAvailability::Open,
        east: MarketAvailability::Absent,
    },
};

fn account(firm: Firm, cash: u64) -> PayrollSettlement {
    PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash,
            wages_paid: 0,
            ledger_seq: 0,
            cursor: 0,
        },
    }
}

fn initial() -> RegionalEssentialFile {
    let market = FoodMarket {
        cash: 200,
        stock: 0,
        price: 4,
        ledger_seq: 0,
        sales: 0,
    };
    let farm = WholesaleSupplier { cash: 0, stock: 10 };
    let supply = RegionalSupplyCheckpoint {
        branch: MarketBranch::Central,
        closures: RoadNetwork::default().closure_checkpoint(),
        market,
        farm,
        blocked_periods: 0,
    };
    let claims = [
        (Firm::Farm, 0, 4),
        (Firm::Clinic, 0, 5),
        (Firm::Market, 0, 9),
        (Firm::Market, 1, 4),
    ]
    .map(|(firm, slot, due)| IndexedClaim { firm, slot, due })
    .to_vec();
    let market = MarketPeriodCheckpoint {
        state: MarketPeriodState {
            branch: MarketBranch::Central,
            clock: EastMarketStaffCycle::new(86_100),
            market,
            supplier: farm,
            debtor: account(Firm::Market, 200),
            wallets: vec![u16::MAX - 4, 100],
            assignments: vec![None; 2],
            east_work_seconds: vec![0.0; 2],
            east_working: vec![false; 2],
            credits: vec![0.0; 2],
            remainders: vec![0.0; 2],
        },
        claims,
    };
    RegionalEssentialFile::from_checkpoint(RegionalEssentialCheckpoint {
        market,
        supply,
        public: FiscalLedger::from_legacy_without_tax(130, 0, 86_100)
            .unwrap()
            .checkpoint(),
        essential: EssentialPayrollPeriod::from_snapshot(
            0,
            EssentialAidBudget::from_spent(120, 120).unwrap(),
            86_100,
        )
        .unwrap(),
        farm: account(Firm::Farm, 0),
        clinic: account(Firm::Clinic, 0),
        other_market: None,
        last_posting: None,
    })
    .unwrap()
}

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-essential-334-{}-{name}",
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

#[test]
fn actual_reopen_preserves_epoch_frontier_escrow_and_public_postings() {
    let tmp = Temp::new("reopen");
    let path = tmp.0.join("cycle");
    let direct = tmp.0.join("direct");
    let mut before = initial();
    assert_eq!(
        before
            .advance_and_save(&path, 86_399, OPEN, true, &[])
            .unwrap(),
        RegionalEssentialAdvance::ObservedOnly
    );
    let mut reopened = RegionalEssentialFile::open_file(&path).unwrap();
    // Captured latest observation isn't merely the completed frontier.
    assert!(
        reopened
            .advance_and_save(&path, 86_398, OPEN, true, &[])
            .is_err()
    );
    let committed = reopened
        .advance_and_save(&path, 86_400, OPEN, true, &[])
        .unwrap();
    assert_eq!(
        committed,
        initial()
            .advance_and_save(&direct, 86_400, OPEN, true, &[])
            .unwrap()
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        std::fs::read(&direct).unwrap()
    );
    let RegionalEssentialAdvance::Committed(report) = committed else {
        panic!("expected committed period")
    };
    assert_eq!(report.essential.wages, [4, 0]);
    assert_eq!(
        report
            .regional
            .regional
            .period
            .market
            .cash
            .procurement
            .quantity,
        10
    );
    let mut reopened = RegionalEssentialFile::open_file(&path).unwrap();
    let s = reopened.checkpoint();
    assert_eq!(s.essential.snapshot().0, 1);
    assert_eq!(s.essential.snapshot().1.spent(), [4, 5]);
    assert_eq!(s.clinic.account.cash, 5); // funded but wallet had no room
    assert_eq!(s.public.treasury, 123);
    assert_eq!(s.public.ledger_seq, 6);
    assert_eq!(s.farm.account.cash, s.supply.farm.cash);
    assert_eq!(s.market.state.wallets, [u16::MAX, 104]);
    assert_eq!(
        s.market.claims,
        [
            IndexedClaim {
                firm: Firm::Clinic,
                slot: 0,
                due: 5
            },
            IndexedClaim {
                firm: Firm::Market,
                slot: 0,
                due: 9
            },
        ]
    );
    let posting = s.last_posting.as_ref().unwrap();
    assert_eq!(posting.period_end, 86_400);
    assert_eq!(
        posting
            .funding
            .iter()
            .map(|r| (r.amount, r.sequence))
            .collect::<Vec<_>>(),
        [(4, 1), (5, 2)]
    );
    assert_eq!((posting.levy[0].amount, posting.levy[0].sequence), (2, 6));
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(
        reopened
            .advance_and_save(&path, 86_400, OPEN, true, &[])
            .unwrap(),
        RegionalEssentialAdvance::ObservedOnly
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    reopened
        .advance_and_save(&path, 86_700, OPEN, true, &[])
        .unwrap();
    let next = RegionalEssentialFile::open_file(&path)
        .unwrap()
        .checkpoint();
    assert_eq!(next.last_posting, s.last_posting);
    assert_eq!(next.public, s.public);
    assert_eq!(next.clinic, s.clinic);
    assert_eq!(next.market.state.wallets, s.market.state.wallets);
    assert_eq!(next.market.claims, s.market.claims);
}

#[test]
fn late_cross_record_sequence_mismatch_and_failed_write_reject_atomically() {
    let tmp = Temp::new("invalid");
    let path = tmp.0.join("cycle");
    let mut source = initial();
    source
        .advance_and_save(&path, 86_400, OPEN, true, &[])
        .unwrap();
    let original = std::fs::read(&path).unwrap();
    let mut bytes = command_checkpoint::load(&path).unwrap().state;
    let length = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    // Leave every nested field in bounds and regenerate the outer CRC.
    // The global sequence can't be below the local payroll/market ones.
    let seq = 12 + length + 3 * 8;
    bytes[seq..seq + 8].fill(0);
    let bad = tmp.0.join("bad");
    command_checkpoint::save(&bad, &bytes, &CommandReceipts::default()).unwrap();

    let mut receiving = initial();
    let unchanged = receiving.checkpoint();
    assert!(receiving.restore_file(&bad).is_err());
    assert!(
        receiving
            .advance_and_save(&tmp.0.join("missing/new"), 86_400, OPEN, true, &[])
            .is_err()
    );
    assert_eq!(receiving.checkpoint(), unchanged);
    assert_eq!(std::fs::read(&path).unwrap(), original);
    receiving.restore_file(&path).unwrap();
    assert_eq!(receiving.checkpoint(), source.checkpoint());
}
