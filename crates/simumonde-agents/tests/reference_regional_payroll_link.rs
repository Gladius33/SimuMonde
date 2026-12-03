#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::food_queue::{
    EastMarketStaffCycle, FoodMarket, MarketAvailability, MarketBranch, MarketOperatingState,
    MarketPeriodCheckpoint, MarketPeriodRuntime, MarketPeriodState, WholesaleSupplier,
    regional_supply::{
        RegionalPayrollPolicy, RegionalSupply, RegionalSupplyCheckpoint, RegionalSupplyError,
        SupplierTransfer,
    },
};
use simumonde_agents::road::RoadNetwork;
use simumonde_agents::wage::{
    ArrearsAccount, Firm,
    claim_index::{IndexedClaim, PayrollSettlement},
};

const POLICY: RegionalPayrollPolicy = RegionalPayrollPolicy {
    market_open: true,
    staffing: MarketOperatingState {
        east: MarketAvailability::Absent,
        central: MarketAvailability::Open,
    },
};

fn initial(blocked_periods: u64) -> (RegionalSupply, MarketPeriodRuntime) {
    let market = FoodMarket {
        stock: 10,
        price: 2,
        cash: 40,
        ledger_seq: 0,
        sales: 0,
    };
    let farm = WholesaleSupplier { stock: 50, cash: 0 };
    let supply = RegionalSupply::from_checkpoint(RegionalSupplyCheckpoint {
        branch: MarketBranch::Central,
        closures: RoadNetwork::default().closure_checkpoint(),
        farm,
        market,
        blocked_periods,
    })
    .unwrap();
    let runtime = MarketPeriodRuntime::from_checkpoint(MarketPeriodCheckpoint {
        state: MarketPeriodState {
            branch: MarketBranch::Central,
            clock: EastMarketStaffCycle::new(0),
            market,
            supplier: farm,
            debtor: PayrollSettlement {
                firm: Firm::Market,
                liquidating: false,
                account: ArrearsAccount {
                    cash: 40,
                    ledger_seq: 0,
                    wages_paid: 0,
                    cursor: 0,
                },
            },
            wallets: vec![102, 88, 35, 47],
            assignments: vec![
                Some(Firm::Farm),
                Some(Firm::Market),
                Some(Firm::Farm),
                Some(Firm::Farm),
            ],
            east_work_seconds: vec![0.0; 4],
            east_working: vec![false; 4],
            credits: vec![0.0; 4],
            remainders: vec![0.0; 4],
        },
        claims: vec![IndexedClaim {
            firm: Firm::Market,
            slot: 0,
            due: 4,
        }],
    })
    .unwrap();
    (supply, runtime)
}

#[test]
fn isolated_wages_then_reopened_reserve_protected_shipment_match_reference() {
    // Measured via v0.4.126 using settleLegacyArrears() followed by
    // restockMarket() with the freight road closed and reopened. Other
    // historical economy stages are not compared.
    let rows = include_str!("../../../fixtures/regional-payroll-link-v0.4.126.tsv")
        .lines()
        .skip(1);
    let (mut supply, mut runtime) = initial(0);
    supply.set_closed(1, 10, true).unwrap();
    for (i, row) in rows.enumerate() {
        let cells: Vec<_> = row.split('\t').collect();
        let data: Vec<u64> = cells[2..]
            .iter()
            .map(|column| column.parse().unwrap())
            .collect();
        let nodes: Vec<u8> = if cells[1] == "-" {
            vec![]
        } else {
            cells[1].split(',').map(|x| x.parse().unwrap()).collect()
        };
        let observed = supply
            .advance_linked_payroll(&mut runtime, ((i + 1) * 300) as u64, POLICY, &[])
            .unwrap()
            .unwrap();
        let regional = supply.checkpoint();
        let period = runtime.checkpoint();
        assert_eq!(
            (regional.market, regional.farm),
            (period.state.market, period.state.supplier)
        );
        assert_eq!(regional.market.cash, period.state.debtor.account.cash);
        assert!(period.claims.is_empty());
        assert_eq!(observed.route, nodes);
        let money = regional.market.cash
            + regional.farm.cash
            + period
                .state
                .wallets
                .iter()
                .map(|&x| u64::from(x))
                .sum::<u64>();
        let protected_payroll = 6 * period
            .state
            .assignments
            .iter()
            .filter(|&&firm| firm == Some(Firm::Market))
            .count() as u64;
        assert_eq!(
            [
                observed.period.market.cash.wages,
                observed.period.market.cash.procurement.quantity,
                regional.market.stock,
                u64::from(regional.market.price),
                regional.farm.stock,
                regional.market.cash,
                regional.farm.cash,
                regional.blocked_periods,
                regional.market.ledger_seq,
                money - 312,
                protected_payroll,
                u64::from(period.state.wallets[0]),
            ]
            .as_slice(),
            data
        );
        if i == 0 {
            assert!(observed.transfer.is_none());
            supply.set_closed(1, 10, false).unwrap();
        } else {
            assert_eq!(
                observed.transfer,
                Some(SupplierTransfer {
                    market: MarketBranch::Central,
                    amount: 30,
                    sequence: 2
                })
            );
        }
    }
}

#[test]
fn late_shortage_overflow_or_cash_drift_never_commits_wages_or_clock() {
    let (mut supply, mut runtime) = initial(9_007_199_254_740_991);
    supply.set_closed(1, 10, true).unwrap();
    let a = supply.checkpoint();
    let b = runtime.checkpoint();
    assert_eq!(
        supply.advance_linked_payroll(&mut runtime, 300, POLICY, &[]),
        Err(RegionalSupplyError::CounterOverflow)
    );
    assert_eq!(supply.checkpoint(), a);
    assert_eq!(runtime.checkpoint(), b);

    let mut divergent = a.clone();
    divergent.farm.stock += 1;
    supply.restore(divergent).unwrap();
    assert!(matches!(
        supply.advance_linked_payroll(&mut runtime, 300, POLICY, &[]),
        Err(RegionalSupplyError::Account(_))
    ));
    assert_eq!(runtime.checkpoint(), b);

    supply.restore(a).unwrap();
    supply.set_closed(1, 10, false).unwrap();
    let result = supply
        .advance_linked_payroll(&mut runtime, 300, POLICY, &[])
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            result.period.market.cash.wages,
            result.transfer.unwrap().amount
        ),
        (4, 30)
    );
    assert!(
        supply
            .advance_linked_payroll(&mut runtime, 300, POLICY, &[])
            .unwrap()
            .is_none()
    );
}

struct PayrollTempDir(std::path::PathBuf);

impl PayrollTempDir {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-regional-payroll-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("temporary regional payroll directory: {e}"),
            }
        }
    }
}

impl Drop for PayrollTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn single_file_reopens_the_link_and_resumes_unshipped_order_without_paying_twice() {
    use simumonde_agents::food_queue::regional_supply::RegionalPayrollFile;
    let tmp = PayrollTempDir::new();
    let path = tmp.0.join("linked.sm");
    let (supply, runtime) = initial(0);
    let mut disk =
        RegionalPayrollFile::from_checkpoints(supply.checkpoint(), runtime.checkpoint()).unwrap();
    disk.set_closed_and_save(&path, 1, 10, true).unwrap();
    let blocked = disk
        .advance_and_save(&path, 300, POLICY, &[])
        .unwrap()
        .unwrap();
    assert_eq!(blocked.period.market.cash.wages, 4);
    assert!(blocked.transfer.is_none());
    assert_eq!(blocked.blocked_periods, 1);
    let before = disk.checkpoints();
    drop(disk);

    let mut reopened = RegionalPayrollFile::open_file(&path).unwrap();
    assert_eq!(reopened.checkpoints(), before);
    assert!(reopened.supply_route().unwrap().is_empty());
    assert!(reopened.set_closed_and_save(&path, 10, 1, false).unwrap());
    assert!(
        reopened
            .advance_and_save(&path, 450, POLICY, &[])
            .unwrap()
            .is_none()
    );
    reopened = RegionalPayrollFile::open_file(&path).unwrap();
    assert_eq!(reopened.supply_route().unwrap(), [10, 1, 6]);
    assert!(reopened.advance_and_save(&path, 449, POLICY, &[]).is_err());
    let shipment = reopened
        .advance_and_save(&path, 600, POLICY, &[])
        .unwrap()
        .unwrap();
    assert_eq!(shipment.period.market.cash.wages, 0);
    assert_eq!(shipment.transfer.unwrap().amount, 30);
    assert_eq!(shipment.blocked_periods, 1);
    let mut final_owner = RegionalPayrollFile::open_file(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(
        final_owner
            .advance_and_save(&path, 600, POLICY, &[])
            .unwrap()
            .is_none()
    );
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    let (supply, market) = final_owner.checkpoints();
    assert_eq!(
        (supply.market, supply.farm),
        (market.state.market, market.state.supplier)
    );
    assert_eq!(
        (
            supply.market.cash,
            supply.farm.cash,
            supply.market.ledger_seq
        ),
        (6, 30, 2)
    );
    assert_eq!(market.state.wallets[0], 106);
    assert!(market.claims.is_empty());
}

#[test]
fn failed_write_joint_period_or_inventory_mismatch_cannot_publish() {
    use simumonde_agents::food_queue::regional_supply::{
        RegionalPayrollFile, RegionalSupplyFileError,
    };
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let tmp = PayrollTempDir::new();
    let path = tmp.0.join("linked.sm");
    let blocked = tmp.0.join("not-a-file");
    std::fs::create_dir(&blocked).unwrap();
    let (supply, runtime) = initial(0);
    let mut disk =
        RegionalPayrollFile::from_checkpoints(supply.checkpoint(), runtime.checkpoint()).unwrap();
    disk.save_file(&path).unwrap();
    let initial = disk.checkpoints();
    let bytes = std::fs::read(&path).unwrap();
    assert!(matches!(
        disk.advance_and_save(&blocked, 300, POLICY, &[]),
        Err(RegionalSupplyFileError::Storage(_))
    ));
    assert_eq!(disk.checkpoints(), initial);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);

    let mut wrong_market = initial.0.clone();
    wrong_market.market.stock += 1;
    assert!(RegionalPayrollFile::from_checkpoints(wrong_market, initial.1.clone()).is_err());
    let frame = command_checkpoint::load(&path).unwrap().state;
    for offset in [20, 44] {
        let mut candidate = frame.clone();
        candidate[offset] ^= 1; // Regional marker, then regional market balance.
        command_checkpoint::save(&path, &candidate, &CommandReceipts::default()).unwrap();
        assert!(matches!(
            RegionalPayrollFile::open_file(&path),
            Err(RegionalSupplyFileError::InvalidFrame)
        ));
        assert_eq!(disk.checkpoints(), initial);
    }
}

fn fiscal_initial() -> (RegionalSupply, MarketPeriodRuntime) {
    let (supply, market) = initial(0);
    let mut regional = supply.checkpoint();
    let mut runtime = market.checkpoint();
    regional.market.cash = 240;
    regional.farm.cash = 330;
    runtime.state.market = regional.market;
    runtime.state.supplier = regional.farm;
    runtime.state.debtor.account.cash = 240;
    runtime.state.clock = EastMarketStaffCycle::new(86_100);
    (
        RegionalSupply::from_checkpoint(regional).unwrap(),
        MarketPeriodRuntime::from_checkpoint(runtime).unwrap(),
    )
}

#[test]
fn historical_explicit_wage_shipment_and_fiscal_boundary_share_one_cash_state() {
    use simumonde_agents::food_queue::{
        fiscal::{DailyLevy, FiscalCheckpoint, FiscalLedger, LevyEntry, TaxableFirm},
        regional_supply::RegionalFiscalAdvance,
    };
    // Measured via v0.4.126 World(4): settleLegacyArrears, restockMarket,
    // collectPublicTaxes in order. Other World stages are not compared.
    let (mut supply, mut market) = fiscal_initial();
    let mut public = FiscalLedger::from_checkpoint(
        FiscalCheckpoint {
            assessed_day: 0,
            treasury: 6000,
            revenue: 0,
            ledger_seq: 0,
        },
        86_400,
    )
    .unwrap();
    let mut others = [TaxableFirm {
        firm: Firm::Clinic,
        cash: 0,
        operating: true,
    }];
    assert_eq!(
        supply
            .advance_linked_fiscal(&mut market, &mut public, &mut others, 86_399, POLICY, &[])
            .unwrap(),
        RegionalFiscalAdvance::ObservedOnly,
    );
    let RegionalFiscalAdvance::Committed(report) = supply
        .advance_linked_fiscal(&mut market, &mut public, &mut others, 86_400, POLICY, &[])
        .unwrap()
    else {
        panic!("fiscal boundary expected");
    };
    assert_eq!(report.period_end, 86_400);
    assert_eq!(report.regional.period.market.cash.wages, 4);
    assert_eq!(report.regional.transfer.unwrap().amount, 50);
    assert_eq!(
        report.tax,
        DailyLevy::Collected {
            total: 15,
            entries: vec![
                LevyEntry {
                    firm: Firm::Farm,
                    amount: 12,
                    sequence: 3
                },
                LevyEntry {
                    firm: Firm::Market,
                    amount: 3,
                    sequence: 4
                },
            ]
        }
    );
    let balances = supply.checkpoint();
    let market_state = market.checkpoint();
    assert_eq!(
        (
            balances.farm.cash,
            balances.market.cash,
            balances.market.stock,
            balances.farm.stock
        ),
        (368, 183, 60, 0)
    );
    assert_eq!(
        (balances.market, balances.farm),
        (market_state.state.market, market_state.state.supplier)
    );
    assert_eq!(market_state.state.debtor.account.cash, 183);
    assert_eq!(market_state.state.wallets[0], 106);
    assert!(market_state.claims.is_empty());
    assert_eq!(balances.market.ledger_seq, 2); // local, excluding public levy
    assert_eq!(
        public.checkpoint(),
        FiscalCheckpoint {
            assessed_day: 1,
            treasury: 6015,
            revenue: 15,
            ledger_seq: 4
        }
    );
    assert_eq!(
        public.checkpoint().treasury
            + balances.farm.cash
            + balances.market.cash
            + market_state
                .state
                .wallets
                .iter()
                .map(|&x| u64::from(x))
                .sum::<u64>(),
        6842
    );
    assert_eq!(
        supply
            .advance_linked_fiscal(&mut market, &mut public, &mut others, 86_400, POLICY, &[])
            .unwrap(),
        RegionalFiscalAdvance::ObservedOnly,
    );
    let RegionalFiscalAdvance::Committed(next) = supply
        .advance_linked_fiscal(&mut market, &mut public, &mut others, 86_700, POLICY, &[])
        .unwrap()
    else {
        panic!("next market period expected");
    };
    assert_eq!(next.tax, DailyLevy::NotDue);
    assert_eq!(public.checkpoint().revenue, 15);
}

#[test]
fn late_global_levy_overflow_preserves_the_market_transfer_and_original_debt_for_retry() {
    use simumonde_agents::food_queue::{
        fiscal::{FiscalCheckpoint, FiscalLedger, TaxableFirm},
        regional_supply::RegionalFiscalAdvance,
    };
    let (mut supply, mut market) = fiscal_initial();
    let deferring = FiscalCheckpoint {
        assessed_day: 0,
        treasury: 6000,
        revenue: 0,
        ledger_seq: 9_007_199_254_740_989,
    };
    let mut public = FiscalLedger::from_checkpoint(deferring, 86_400).unwrap();
    let mut others = [TaxableFirm {
        firm: Firm::Clinic,
        cash: 0,
        operating: true,
    }];
    let before = (supply.checkpoint(), market.checkpoint(), others, deferring);
    assert_eq!(
        supply
            .advance_linked_fiscal(&mut market, &mut public, &mut others, 86_400, POLICY, &[])
            .unwrap(),
        RegionalFiscalAdvance::Deferred { period_end: 86_400 }
    );
    assert_eq!(
        (
            supply.checkpoint(),
            market.checkpoint(),
            others,
            public.checkpoint()
        ),
        before
    );
    assert!(
        supply
            .advance_linked_fiscal(&mut market, &mut public, &mut [], 86_400, POLICY, &[])
            .is_err()
    );
    public = FiscalLedger::from_checkpoint(
        FiscalCheckpoint {
            ledger_seq: 0,
            ..deferring
        },
        86_400,
    )
    .unwrap();
    let RegionalFiscalAdvance::Committed(result) = supply
        .advance_linked_fiscal(&mut market, &mut public, &mut others, 86_400, POLICY, &[])
        .unwrap()
    else {
        panic!("retry should commit");
    };
    assert_eq!(
        (
            result.regional.period.market.cash.wages,
            result.regional.transfer.unwrap().amount
        ),
        (4, 50)
    );
    assert_eq!(market.checkpoint().state.wallets[0], 106);
}

fn fiscal_file_initial() -> simumonde_agents::food_queue::regional_supply::RegionalFiscalFile {
    use simumonde_agents::food_queue::{
        fiscal::{FiscalCheckpoint, FiscalWorldCheckpoint, TaxableFirm},
        regional_supply::RegionalFiscalFile,
    };
    let (supply, market) = fiscal_initial();
    let fiscal = FiscalWorldCheckpoint {
        world_seconds: 86_100,
        public: FiscalCheckpoint {
            assessed_day: 0,
            treasury: 6000,
            revenue: 0,
            ledger_seq: 0,
        },
        firms: vec![
            TaxableFirm {
                firm: Firm::Farm,
                cash: 330,
                operating: true,
            },
            TaxableFirm {
                firm: Firm::Market,
                cash: 240,
                operating: true,
            },
            TaxableFirm {
                firm: Firm::Clinic,
                cash: 0,
                operating: true,
            },
        ],
        last_entries: Vec::new(),
    };
    RegionalFiscalFile::from_checkpoints(supply.checkpoint(), market.checkpoint(), fiscal).unwrap()
}

#[test]
fn disk_reopen_preserves_actual_fiscal_boundary_and_does_not_repeat_wage_or_levy() {
    use simumonde_agents::food_queue::{
        fiscal::DailyLevy,
        regional_supply::{RegionalFiscalAdvance, RegionalFiscalFile},
    };
    let tmp = PayrollTempDir::new();
    let path = tmp.0.join("regional-fiscal.sm");
    let mut before = fiscal_file_initial();
    assert_eq!(
        before.advance_and_save(&path, 86_399, POLICY, &[]).unwrap(),
        RegionalFiscalAdvance::ObservedOnly,
    );
    let mut owner = RegionalFiscalFile::open_file(&path).unwrap();
    assert_eq!(owner.checkpoints(), before.checkpoints());
    let RegionalFiscalAdvance::Committed(report) =
        owner.advance_and_save(&path, 86_400, POLICY, &[]).unwrap()
    else {
        panic!("daily boundary must commit");
    };
    assert_eq!(report.regional.period.market.cash.wages, 4);
    assert_eq!(report.regional.transfer.unwrap().amount, 50);
    assert!(matches!(report.tax, DailyLevy::Collected { total: 15, .. }));

    owner = RegionalFiscalFile::open_file(&path).unwrap();
    let (supply, market, fiscal) = owner.checkpoints();
    assert_eq!(
        (
            supply.market.cash,
            supply.farm.cash,
            market.state.wallets[0]
        ),
        (183, 368, 106)
    );
    assert_eq!(supply.market.cash, market.state.debtor.account.cash);
    assert_eq!(
        (
            fiscal.public.treasury,
            fiscal.public.revenue,
            fiscal.public.ledger_seq
        ),
        (6015, 15, 4)
    );
    assert_eq!(
        fiscal
            .last_entries
            .iter()
            .map(|x| (x.amount, x.sequence))
            .collect::<Vec<_>>(),
        [(12, 3), (3, 4)]
    );
    let committed = std::fs::read(&path).unwrap();
    assert_eq!(
        owner.advance_and_save(&path, 86_400, POLICY, &[]).unwrap(),
        RegionalFiscalAdvance::ObservedOnly
    );
    assert_eq!(std::fs::read(&path).unwrap(), committed);
    owner.set_closed_and_save(&path, 1, 10, true).unwrap();

    owner = RegionalFiscalFile::open_file(&path).unwrap();
    let RegionalFiscalAdvance::Committed(next) =
        owner.advance_and_save(&path, 86_700, POLICY, &[]).unwrap()
    else {
        panic!("next market boundary must commit");
    };
    assert!(next.regional.route.is_empty());
    assert_eq!(next.regional.period.market.cash.wages, 0);
    assert_eq!(next.tax, DailyLevy::NotDue);
    let after = RegionalFiscalFile::open_file(&path).unwrap().checkpoints();
    assert_eq!(after.2.public.revenue, 15);
    assert_eq!(after.1.state.wallets[0], 106);
    assert_eq!(after.0.market.cash, 183);
    assert!(after.2.last_entries.is_empty());
}

#[test]
fn late_disk_failure_and_individually_valid_fiscal_mirror_corruption_are_atomic() {
    use simumonde_agents::food_queue::regional_supply::{
        RegionalFiscalFile, RegionalFiscalFileError,
    };
    use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
    let tmp = PayrollTempDir::new();
    let path = tmp.0.join("regional-fiscal.sm");
    let blocked = tmp.0.join("not-a-file");
    std::fs::create_dir(&blocked).unwrap();
    let mut owner = fiscal_file_initial();
    owner.save_file(&path).unwrap();
    let before = owner.checkpoints();
    let bytes = std::fs::read(&path).unwrap();
    assert!(matches!(
        owner.advance_and_save(&blocked, 86_400, POLICY, &[]),
        Err(RegionalFiscalFileError::Storage(_))
    ));
    assert_eq!(owner.checkpoints(), before);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert!(owner.advance_and_save(&path, 86_400, POLICY, &[]).is_ok());

    let committed = owner.checkpoints();
    let frame = command_checkpoint::load(&path).unwrap().state;
    assert_eq!(&frame[..8], b"SMRSFY01");
    let linked = u32::from_le_bytes(frame[8..12].try_into().unwrap()) as usize;
    let fiscal_start = 12 + linked;
    for offset in [fiscal_start + 10, fiscal_start + 51] {
        let mut bad = frame.clone();
        bad[offset] ^= 1; // Fiscal observed time, then the fiscal farm cash mirror.
        command_checkpoint::save(&path, &bad, &CommandReceipts::default()).unwrap();
        assert!(matches!(
            RegionalFiscalFile::open_file(&path),
            Err(RegionalFiscalFileError::InvalidFrame)
        ));
        assert_eq!(owner.checkpoints(), committed);
    }
}
