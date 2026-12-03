#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        FoodMarket, WholesaleSupplier,
        regional_supply::{
            PairedCustomerFrame, PairedMarketFile, PairedMarketPhase, PairedMarketPolicy,
            PairedMarketSnapshot,
        },
    },
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
        payroll_checkpoint::PayrollCheckpoint,
    },
};
use simumonde_core::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::PathBuf;

const START: u64 = 28_800;
const OPEN: PairedMarketPolicy = PairedMarketPolicy {
    farm_open: true,
    central_open: true,
    east_open: true,
};

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-403-customers-{}-{name}",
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

fn starter(due: bool) -> PairedMarketSnapshot {
    let markets = [2, 3].map(|price| FoodMarket {
        cash: 0,
        stock: 4,
        price,
        ledger_seq: 0,
        sales: 0,
    });
    let mut claims = ClaimIndex::new(4).unwrap();
    if due {
        claims.set(Firm::Market, 0, 2).unwrap();
        claims.set(Firm::EastMarket, 0, 3).unwrap();
    }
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
            last_period: START,
            observed_through: START,
            blocked_periods: 0,
        },
        policy: OPEN,
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { cash: 0, stock: 8 },
        markets,
        payroll: PayrollCheckpoint::capture(&claims, &debtors, &[20; 4]).unwrap(),
        assignments: vec![Some(Firm::Market), Some(Firm::EastMarket), None, None],
    }
}

fn frame<'a>(
    tick: u64,
    elapsed: f64,
    central: &'a [usize],
    east: &'a [usize],
) -> PairedCustomerFrame<'a> {
    PairedCustomerFrame {
        tick,
        now: START as f64 + elapsed,
        central_arrivals: central,
        east_arrivals: east,
    }
}

fn observe(name: &str, owner: &PairedMarketFile) {
    // Measured via archive World._serveDestinations with actual arrivals,
    // a Central→East route handoff, archive save/load, then two live outlets.
    let (_, values) = include_str!("../../../fixtures/paired-market-customer-v0.4.126.tsv")
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once('\t'))
        .find(|(row, _)| *row == name)
        .unwrap();
    let (quantities, waits) = values.rsplit_once('\t').unwrap();
    let expected: Vec<u64> = quantities
        .split('\t')
        .map(|value| value.parse().unwrap())
        .collect();
    let expected_waits: Vec<usize> = waits
        .split(',')
        .map(|value| value.parse().unwrap())
        .collect();
    let posted = owner.snapshot();
    let service = owner.customers().unwrap();
    let [central, east] = posted.markets;
    let actual: Vec<u64> = [central.cash, central.stock, east.cash, east.stock]
        .into_iter()
        .chain(
            posted
                .payroll
                .wallets
                .iter()
                .map(|&wallet| u64::from(wallet)),
        )
        .chain(service.hunger().iter().map(|&hunger| u64::from(hunger)))
        .collect();
    assert_eq!(actual, expected);
    assert_eq!(
        service.waiting().keys().copied().collect::<Vec<_>>(),
        expected_waits
    );
    assert!(
        service
            .waiting()
            .values()
            .all(|&since| since == START as f64)
    );
    assert_eq!(
        central.cash
            + east.cash
            + posted
                .payroll
                .wallets
                .iter()
                .map(|&wallet| u64::from(wallet))
                .sum::<u64>(),
        80
    );
}

#[test]
fn historical_oldest_handoff_preserves_one_wait_age_and_independent_serving_budgets() {
    let temp = Temp::new("reference");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(false)).unwrap();
    let v1 = command_checkpoint::load(&path).unwrap().state;
    assert_eq!(&v1[..8], b"SMPAIR01");
    drop(owner);
    owner = PairedMarketFile::open(&path).unwrap();
    assert!(owner.customers().is_none());
    owner.attach_customers(0, START as f64, &[90; 4]).unwrap();
    assert_eq!(
        &command_checkpoint::load(&path).unwrap().state[..8],
        b"SMPAIR02"
    );

    let queued = owner
        .serve_customers(frame(1, 0.0, &[0, 1], &[2, 3]))
        .unwrap();
    assert!(queued.central_served.is_empty() && queued.east_served.is_empty());
    observe("queued", &owner);
    owner
        .set_policy(PairedMarketPolicy {
            central_open: false,
            ..OPEN
        })
        .unwrap();
    let switched = owner
        .serve_customers(frame(5, 0.16, &[], &[2, 3, 0, 1]))
        .unwrap();
    assert_eq!(switched.east_served, [1]);
    assert!(switched.central_served.is_empty());
    assert_eq!(switched.abandoned, 0);
    assert!((switched.east_wait_seconds - 0.16).abs() < 1e-8);
    observe("handoff", &owner);

    let bytes = std::fs::read(&path).unwrap();
    drop(owner);
    let mut restored = PairedMarketFile::open(&path).unwrap();
    assert!(
        restored
            .serve_customers(frame(5, 0.16, &[], &[2, 3, 0, 1]))
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    restored.set_policy(OPEN).unwrap();
    let parallel = restored
        .serve_customers(frame(6, 0.32, &[0, 2], &[1, 3]))
        .unwrap();
    assert_eq!(parallel.central_served, [2]);
    assert_eq!(parallel.east_served, [3]);
    observe("parallel", &restored);
}

#[test]
fn actual_purchases_fund_original_market_wage_claims_with_one_wallet_column() {
    let temp = Temp::new("payroll");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(true)).unwrap();
    owner.attach_customers(0, START as f64, &[90; 4]).unwrap();
    let sales = owner.serve_customers(frame(1, 0.16, &[2], &[3])).unwrap();
    assert_eq!(sales.central_served, [2]);
    assert_eq!(sales.east_served, [3]);
    assert_eq!(owner.snapshot().payroll.wallets, [20, 20, 18, 17]);
    for (market, owner) in owner
        .snapshot()
        .markets
        .iter()
        .zip(&owner.snapshot().payroll.accounts)
    {
        assert_eq!(market.cash, owner.account.cash);
        assert_eq!(market.ledger_seq, owner.account.ledger_seq);
    }
    drop(owner);
    let mut owner = PairedMarketFile::open(&path).unwrap();
    let due = owner.advance(START + 300).unwrap().unwrap();
    assert_eq!(due.wages, [2, 3]);
    assert_eq!(due.procurement.map(|r| r.quantity), [0, 0]);
    assert_eq!(owner.snapshot().payroll.wallets, [25, 20, 18, 17]);
    assert_eq!(owner.snapshot().markets.map(|m| m.cash), [0, 0]);
    assert_eq!(owner.snapshot().markets.map(|m| m.ledger_seq), [2, 2]);
    assert!(owner.snapshot().payroll.claims.is_empty());
    assert_eq!(owner.customers().unwrap().hunger(), &[90, 90, 48, 48]);
}

#[test]
fn dual_arrivals_corrupt_retained_queue_and_displaced_publication_do_not_charge() {
    let temp = Temp::new("invalid");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(false)).unwrap();
    assert!(
        owner
            .attach_customers(0, START as f64, &[90, 90, 90, 101])
            .is_err()
    );
    assert!(owner.customers().is_none());
    owner.attach_customers(0, START as f64, &[90; 4]).unwrap();
    owner
        .serve_customers(frame(1, 0.0, &[0, 1], &[2, 3]))
        .unwrap();
    let original = std::fs::read(&path).unwrap();
    let before = owner.snapshot().clone();
    let waiting = owner.customers().unwrap().clone();
    assert!(owner.serve_customers(frame(2, 0.16, &[0], &[0])).is_err());
    assert!(owner.serve_customers(frame(2, 0.16, &[0], &[4])).is_err());
    assert!(owner.serve_customers(frame(2, -1.0, &[0], &[3])).is_err());
    assert_eq!(owner.snapshot(), &before);
    assert_eq!(owner.customers().unwrap(), &waiting);
    assert_eq!(std::fs::read(&path).unwrap(), original);

    let saved = command_checkpoint::load(&path).unwrap().state;
    let broken = temp.0.join("broken");
    let base_len = u32::from_le_bytes(saved[8..12].try_into().unwrap()) as usize;
    let service = 12 + base_len;
    for offset in [service + 16, service + 20, service + 24] {
        let mut malformed = saved.clone();
        malformed[offset] = 255;
        command_checkpoint::save(&broken, &malformed, &CommandReceipts::default()).unwrap();
        assert!(PairedMarketFile::open(&broken).is_err());
    }

    let displaced = temp.0.join("displaced");
    std::fs::rename(&path, &displaced).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(owner.serve_customers(frame(2, 0.16, &[0], &[3])).is_err());
    assert_eq!(owner.snapshot(), &before);
    assert_eq!(owner.customers().unwrap(), &waiting);
    assert_eq!(std::fs::read(&displaced).unwrap(), original);
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(&displaced, &path).unwrap();
    let retried = owner.serve_customers(frame(2, 0.16, &[0], &[3])).unwrap();
    assert_eq!(retried.central_served, [0]);
    assert_eq!(retried.east_served, [3]);
    assert_eq!(retried.abandoned, 2);
}
