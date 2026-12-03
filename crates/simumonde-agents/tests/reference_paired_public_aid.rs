#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        FoodMarket, WholesaleSupplier,
        fiscal::FiscalLedger,
        regional_supply::{
            PairedCustomerFrame, PairedMarketFile, PairedMarketPhase, PairedMarketPolicy,
            PairedMarketSnapshot,
        },
    },
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, IndexedClaim, PayrollSettlement},
        payroll_checkpoint::PayrollCheckpoint,
    },
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::PathBuf;

const HOUSEHOLDS: [u8; 2] = [30, 29];

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("simumonde-408-aid-{}-{name}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn starter(frontier: u64) -> PairedMarketSnapshot {
    let markets = [2, 3].map(|price| FoodMarket {
        cash: 0,
        stock: 4,
        price,
        ledger_seq: 0,
        sales: 0,
    });
    let claims = ClaimIndex::new(4).unwrap();
    let debtors = [Firm::Market, Firm::EastMarket].map(|firm| PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash: 0,
            cursor: 0,
            wages_paid: 0,
            ledger_seq: 0,
        },
    });
    PairedMarketSnapshot {
        phase: PairedMarketPhase {
            last_period: frontier,
            observed_through: frontier,
            blocked_periods: 0,
        },
        policy: PairedMarketPolicy {
            farm_open: false,
            central_open: true,
            east_open: true,
        },
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { cash: 0, stock: 0 },
        markets,
        payroll: PayrollCheckpoint::capture(&claims, &debtors, &[1, 1, 1, 0]).unwrap(),
        assignments: vec![None; 4],
    }
}

fn frame<'a>(
    tick: u64,
    now: f64,
    central: &'a [usize],
    east: &'a [usize],
) -> PairedCustomerFrame<'a> {
    PairedCustomerFrame {
        tick,
        now,
        central_arrivals: central,
        east_arrivals: east,
    }
}

fn observe(name: &str, owner: &PairedMarketFile) {
    // Measured via archived World._serveDestinations with actual synthetic
    // residents standing at the respective outlet, save/load, and verified
    // day renewal using World.renewPublicBudgets. This is not a full tick.
    let (_, values) = include_str!("../../../fixtures/paired-market-public-aid-v0.4.126.tsv")
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once('\t'))
        .find(|(row, _)| *row == name)
        .unwrap();
    let expected: Vec<u64> = values
        .split('\t')
        .map(|value| value.parse().unwrap())
        .collect();
    let snapshot = owner.snapshot();
    let queue = owner.customers().unwrap();
    let public = queue.public_food_aid().unwrap();
    let [central, east] = snapshot.markets;
    let actual: Vec<u64> = [
        public.fiscal.treasury,
        public.spent,
        public.budget_day,
        public.fiscal.ledger_seq,
        central.cash,
        central.stock,
        east.cash,
        east.stock,
    ]
    .into_iter()
    .chain(
        snapshot
            .payroll
            .wallets
            .iter()
            .map(|&wallet| u64::from(wallet)),
    )
    .chain(queue.hunger().iter().map(|&hunger| u64::from(hunger)))
    .chain(queue.household_transferred())
    .chain(
        queue
            .household_trust()
            .unwrap()
            .iter()
            .map(|&trust| u64::from(trust)),
    )
    .collect();
    assert_eq!(actual, expected);
    let initial_treasury = if matches!(name, "paired-aid" | "reserve") {
        122
    } else {
        125
    };
    assert_eq!(
        public.fiscal.treasury
            + central.cash
            + east.cash
            + snapshot
                .payroll
                .wallets
                .iter()
                .map(|&w| u64::from(w))
                .sum::<u64>(),
        initial_treasury + 3
    );
    assert_eq!(public.fiscal.revenue, 0);
}

#[test]
fn one_treasury_household_first_and_daily_cap_match_after_paired_restart() {
    let temp = Temp::new("reference");
    let path = temp.0.join("markets");
    let mut starting = starter(28_800);
    // Not included in the archive service comparison: the subsequent
    // separate paired payroll proves that public sequence agrees with an
    // actual later economic posting without changing tax or treasury cash.
    starting.payroll.claims.push(IndexedClaim {
        firm: Firm::EastMarket,
        slot: 3,
        due: 1,
    });
    let mut owner = PairedMarketFile::create(&path, starting).unwrap();
    owner.attach_customers(0, 28_800.0, &[95; 4]).unwrap();
    owner.attach_household_funding(&HOUSEHOLDS).unwrap();
    assert_eq!(
        &command_checkpoint::load(&path).unwrap().state[..8],
        b"SMPAIR03"
    );
    owner
        .attach_public_food_aid(
            FiscalLedger::from_legacy_without_tax(122, 0, 28_800).unwrap(),
            None,
            118,
        )
        .unwrap();
    assert_eq!(
        &command_checkpoint::load(&path).unwrap().state[..8],
        b"SMPAIR04"
    );
    let posted = owner
        .serve_customers(frame(1, 28_800.16, &[0], &[2]))
        .unwrap();
    assert_eq!(posted.central_served, [0]);
    assert_eq!(posted.east_served, [2]);
    observe("paired-aid", &owner);
    assert_eq!(owner.snapshot().markets.map(|m| m.ledger_seq), [2, 2]);
    let bytes = std::fs::read(&path).unwrap();
    drop(owner);

    let mut owner = PairedMarketFile::open(&path).unwrap();
    assert!(
        owner
            .serve_customers(frame(1, 28_800.16, &[0], &[2]))
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let refused = owner
        .serve_customers(frame(2, 28_800.32, &[1], &[3]))
        .unwrap();
    assert!(refused.central_served.is_empty() && refused.east_served.is_empty());
    observe("reserve", &owner);

    let wage = owner.advance(29_100).unwrap().unwrap();
    assert_eq!(wage.wages, [0, 1]);
    let budget = owner.customers().unwrap().public_food_aid().unwrap();
    assert_eq!((budget.fiscal.ledger_seq, budget.fiscal.treasury), (5, 120));
    assert_eq!((budget.spent, budget.budget_day), (120, 0));
    assert_eq!(owner.snapshot().payroll.wallets, [0, 0, 0, 1]);
    assert_eq!(owner.snapshot().markets[1].cash, 2);
}

#[test]
fn actual_paired_midnight_economy_renews_allowance_without_creating_cash() {
    let temp = Temp::new("rollover");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(86_100)).unwrap();
    owner.attach_customers(0, 86_398.84, &[95; 4]).unwrap();
    owner.attach_household_funding(&HOUSEHOLDS).unwrap();
    owner
        .attach_public_food_aid(
            FiscalLedger::from_legacy_without_tax(125, 0, 86_100).unwrap(),
            Some(0),
            119,
        )
        .unwrap();
    let refused = owner
        .serve_customers(frame(1, 86_399.0, &[], &[2]))
        .unwrap();
    assert!(refused.east_served.is_empty());
    observe("cap", &owner);
    assert_eq!(owner.advance(86_399).unwrap(), None);
    observe("cap", &owner);

    assert!(owner.advance(86_400).unwrap().is_some());
    observe("rollover", &owner);
    let bytes = std::fs::read(&path).unwrap();
    drop(owner);
    let mut owner = PairedMarketFile::open(&path).unwrap();
    assert_eq!(owner.advance(86_400).unwrap(), None);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let posted = owner
        .serve_customers(frame(2, 86_400.16, &[], &[2]))
        .unwrap();
    assert_eq!(posted.east_served, [2]);
    observe("after-rollover", &owner);
}

#[test]
fn global_counter_or_invalid_public_frame_rolls_back_both_outlets_and_treasury() {
    let temp = Temp::new("invalid");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(28_800)).unwrap();
    owner.attach_customers(0, 28_800.0, &[95; 4]).unwrap();
    let max = 9_007_199_254_740_991;
    let ledger = || FiscalLedger::from_legacy_without_tax(122, max - 1, 28_800).unwrap();
    assert!(owner.attach_public_food_aid(ledger(), Some(1), 0).is_err());
    assert!(owner.attach_public_food_aid(ledger(), None, 121).is_err());
    assert!(owner.customers().unwrap().public_food_aid().is_none());
    owner.attach_public_food_aid(ledger(), None, 0).unwrap();
    assert!(owner.attach_public_food_aid(ledger(), None, 0).is_err());
    let bytes = std::fs::read(&path).unwrap();
    let posted = owner.snapshot().clone();
    let customers = owner.customers().unwrap().clone();
    assert!(
        owner
            .serve_customers(frame(1, 28_800.16, &[], &[2]))
            .is_err()
    );
    assert_eq!(owner.snapshot(), &posted);
    assert_eq!(owner.customers().unwrap(), &customers);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);

    let mut malformed = command_checkpoint::load(&path).unwrap().state;
    let path_bad = temp.0.join("bad");
    let treasury = malformed.len() - 3 * 8;
    malformed[treasury..treasury + 8].copy_from_slice(&(max + 1).to_le_bytes());
    command_checkpoint::save(&path_bad, &malformed, &CommandReceipts::default()).unwrap();
    assert!(PairedMarketFile::open(&path_bad).is_err());
}

#[test]
fn public_floor_blocks_aid_even_with_full_allowance() {
    let temp = Temp::new("floor");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(28_800)).unwrap();
    owner.attach_customers(0, 28_800.0, &[95; 4]).unwrap();
    owner
        .attach_public_food_aid(
            FiscalLedger::from_legacy_without_tax(120, 0, 28_800).unwrap(),
            None,
            0,
        )
        .unwrap();
    let before = owner.snapshot().clone();
    let refused = owner
        .serve_customers(frame(1, 28_800.16, &[], &[2]))
        .unwrap();
    assert!(refused.east_served.is_empty());
    assert_eq!(owner.snapshot(), &before);
    let budget = owner.customers().unwrap().public_food_aid().unwrap();
    assert_eq!((budget.fiscal.treasury, budget.spent), (120, 0));
}
