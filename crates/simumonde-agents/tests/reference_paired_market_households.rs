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
const POLICY: PairedMarketPolicy = PairedMarketPolicy {
    farm_open: false, // Payroll can post without any movement of wholesale stock.
    central_open: true,
    east_open: true,
};

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-405-households-{}-{name}",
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

fn starter(wallets: &[u16]) -> PairedMarketSnapshot {
    let markets = [2, 3].map(|price| FoodMarket {
        cash: 0,
        stock: 4,
        price,
        ledger_seq: 0,
        sales: 0,
    });
    let mut claims = ClaimIndex::new(wallets.len()).unwrap();
    claims.set(Firm::EastMarket, 1, 3).unwrap();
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
        policy: POLICY,
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { cash: 0, stock: 0 },
        markets,
        payroll: PayrollCheckpoint::capture(&claims, &debtors, wallets).unwrap(),
        assignments: vec![None; wallets.len()],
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
    // Measured via archive World._serveDestinations with actual two-outlet
    // eligibility; followed by archive save/load, settleEastArrears, physical
    // handoff from closed Centre to East, and the next service event.
    let (_, values) = include_str!("../../../fixtures/paired-market-household-v0.4.126.tsv")
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once('\t'))
        .find(|(row, _)| *row == name)
        .unwrap();
    let (observed, waits) = values.rsplit_once('\t').unwrap();
    let expected: Vec<u64> = observed
        .split('\t')
        .map(|value| value.parse().unwrap())
        .collect();
    let expected_waits: Vec<usize> = if waits == "-" {
        vec![]
    } else {
        waits
            .split(',')
            .map(|value| value.parse().unwrap())
            .collect()
    };
    let snapshot = owner.snapshot();
    let queue = owner.customers().unwrap();
    let [central, east] = snapshot.markets;
    let actual: Vec<u64> = [central.cash, central.stock, east.cash, east.stock]
        .into_iter()
        .chain(
            snapshot
                .payroll
                .wallets
                .iter()
                .map(|&wallet| u64::from(wallet)),
        )
        .chain(queue.hunger().iter().map(|&hunger| u64::from(hunger)))
        .chain(
            queue
                .household_trust()
                .unwrap()
                .iter()
                .map(|&trust| u64::from(trust)),
        )
        .chain(queue.household_transferred())
        .collect();
    assert_eq!(actual, expected);
    assert_eq!(
        queue.waiting().keys().copied().collect::<Vec<_>>(),
        expected_waits
    );
    assert!(queue.waiting().values().all(|&since| since == START as f64));
    let cash = central.cash
        + east.cash
        + snapshot
            .payroll
            .wallets
            .iter()
            .map(|&wallet| u64::from(wallet))
            .sum::<u64>();
    assert_eq!(cash, 8);
}

#[test]
fn same_wallet_contention_then_real_wage_and_queue_handoff_match_archived_service() {
    let temp = Temp::new("reference");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(&[1, 3, 1, 3])).unwrap();
    owner.attach_customers(0, START as f64, &[75; 4]).unwrap();
    assert_eq!(
        &command_checkpoint::load(&path).unwrap().state[..8],
        b"SMPAIR02"
    );
    drop(owner);

    let mut owner = PairedMarketFile::open(&path).unwrap();
    assert!(owner.customers().unwrap().household_trust().is_none());
    owner.attach_household_funding(&[30, 29]).unwrap();
    assert_eq!(
        &command_checkpoint::load(&path).unwrap().state[..8],
        b"SMPAIR03"
    );
    let queued = owner.serve_customers(frame(1, 0.0, &[0, 2], &[1])).unwrap();
    assert!(queued.central_served.is_empty() && queued.east_served.is_empty());
    observe("queued", &owner);

    let first = owner
        .serve_customers(frame(2, 0.16, &[0, 2], &[1]))
        .unwrap();
    assert!(first.central_served.is_empty()); // East direct sale consumed the actual partner wallet.
    assert_eq!(first.east_served, [1]);
    observe("contention", &owner);
    let at = std::fs::read(&path).unwrap();
    drop(owner);

    let mut owner = PairedMarketFile::open(&path).unwrap();
    assert!(
        owner
            .serve_customers(frame(2, 0.16, &[0, 2], &[1]))
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), at);
    let earned = owner.advance(START + 300).unwrap().unwrap();
    assert_eq!(earned.wages, [0, 3]);
    observe("wage", &owner);

    owner
        .set_policy(PairedMarketPolicy {
            central_open: false,
            ..POLICY
        })
        .unwrap();
    let handoff = owner.serve_customers(frame(3, 300.16, &[], &[0])).unwrap();
    assert_eq!(handoff.east_served, [0]);
    assert!((handoff.east_wait_seconds - 300.16).abs() < 1e-8);
    assert_eq!(handoff.abandoned, 0);
    observe("handoff", &owner);
    let stable = std::fs::read(&path).unwrap();
    drop(owner);
    let mut owner = PairedMarketFile::open(&path).unwrap();
    observe("handoff", &owner);
    assert!(owner.serve_customers(frame(3, 300.16, &[], &[0])).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), stable);
    // East's own direct sale, booked wage, and two postings for the final
    // assistance + purchase all belong to its own mirrored ledger.
    assert_eq!(owner.snapshot().markets[1].ledger_seq, 4);
    assert_eq!(owner.snapshot().payroll.accounts[1].account.ledger_seq, 4);
    assert_eq!(owner.snapshot().markets[0].ledger_seq, 0);
}

#[test]
fn invalid_bonds_odd_residents_and_exhausted_transfer_counter_never_borrow_or_use_public_money() {
    let temp = Temp::new("validation");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(&[1, 2, 0])).unwrap();
    assert!(owner.attach_household_funding(&[40]).is_err());
    owner.attach_customers(0, START as f64, &[100; 3]).unwrap();
    let baseline = std::fs::read(&path).unwrap();
    assert!(owner.attach_household_funding(&[]).is_err());
    assert!(owner.attach_household_funding(&[29, 100]).is_err());
    assert!(owner.attach_household_funding(&[101]).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), baseline);
    owner.attach_household_funding(&[40]).unwrap();
    assert!(owner.attach_household_funding(&[100]).is_err());
    let saved = command_checkpoint::load(&path).unwrap().state;
    let branch = temp.0.join("ceiling");
    let mut capped = saved.clone();
    let tail = capped.len() - 9;
    let max = 9_007_199_254_740_991u64;
    capped[tail..tail + 8].copy_from_slice(&max.to_le_bytes());
    command_checkpoint::save(&branch, &capped, &CommandReceipts::default()).unwrap();
    let mut ceiling = PairedMarketFile::open(&branch).unwrap();
    let before = ceiling.snapshot().clone();
    let stalled = ceiling.serve_customers(frame(1, 0.16, &[0], &[2])).unwrap();
    assert!(stalled.central_served.is_empty() && stalled.east_served.is_empty());
    assert_eq!(ceiling.snapshot(), &before);
    assert_eq!(
        ceiling.customers().unwrap().household_transferred(),
        Some(max)
    );

    let actual = owner.serve_customers(frame(1, 0.16, &[0], &[2])).unwrap();
    assert_eq!(actual.central_served, [0]);
    assert!(actual.east_served.is_empty());
    assert_eq!(owner.snapshot().payroll.wallets, [0, 1, 0]);
    assert_eq!(owner.customers().unwrap().household_transferred(), Some(1));
    assert_eq!(owner.customers().unwrap().household_trust().unwrap(), &[42]);
    assert_eq!(owner.customers().unwrap().hunger(), &[58, 100, 100]);
    assert!(!owner.customers().unwrap().waiting().contains_key(&2));

    let bad = temp.0.join("malformed");
    let mut damaged = saved;
    damaged[tail..tail + 8].copy_from_slice(&(max + 1).to_le_bytes());
    command_checkpoint::save(&bad, &damaged, &CommandReceipts::default()).unwrap();
    assert!(PairedMarketFile::open(&bad).is_err());
}
