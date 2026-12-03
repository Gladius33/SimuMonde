#![cfg(all(feature = "economy", feature = "navigation"))]

use simumonde_agents::{
    food_queue::{
        FoodMarket, WholesaleSupplier,
        fiscal::FiscalLedger,
        regional_supply::{
            PairedFarmProduction, PairedMarketFile, PairedMarketPhase, PairedMarketPolicy,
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
const MAX_SAFE: u64 = 9_007_199_254_740_991;
const YIELD: PairedFarmProduction = PairedFarmProduction {
    total_produced: 0,
    yield_multiplier: 2.0,
};

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-419-farm-period-{}-{name}",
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

fn starter(stock: u64) -> PairedMarketSnapshot {
    let markets = [FoodMarket {
        cash: 10,
        stock: 0,
        price: 4,
        ledger_seq: 0,
        sales: 0,
    }; 2];
    let claims = ClaimIndex::new(4).unwrap();
    let debtors = [Firm::Market, Firm::EastMarket].map(|firm| PayrollSettlement {
        firm,
        liquidating: false,
        account: ArrearsAccount {
            cash: 10,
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
        policy: PairedMarketPolicy {
            farm_open: true,
            central_open: true,
            east_open: true,
        },
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { cash: 0, stock },
        markets,
        payroll: PayrollCheckpoint::capture(&claims, &debtors, &[20; 4]).unwrap(),
        assignments: vec![Some(Firm::Farm); 4],
    }
}

fn observe(name: &str, owner: &PairedMarketFile) {
    // Measured via archived World._economy through real closed road and
    // reopened route, save/load, Central closure and Farm closure. Archived
    // weather changed clair→pluie→nuageux; this crop is mod-, not weather-driven.
    let (_, values) = include_str!("../../../fixtures/paired-market-production-v0.4.126.tsv")
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once('\t'))
        .find(|(row, _)| *row == name)
        .unwrap();
    let expected: Vec<u64> = values
        .split('\t')
        .map(|value| value.parse().unwrap())
        .collect();
    let state = owner.snapshot();
    let mut roads = RoadNetwork::default();
    roads.restore_closures(&state.closures).unwrap();
    let [central, east] = state.markets;
    assert_eq!(
        [
            owner.farm_production().unwrap().total_produced,
            state.farm.stock,
            state.farm.cash,
            central.stock,
            central.cash,
            east.stock,
            east.cash,
            state.phase.blocked_periods,
            u64::from(!roads.path(10, 6).unwrap().is_empty()),
        ],
        expected[..],
    );
    assert_eq!(owner.farm_production().unwrap().yield_multiplier, 2.0);
    // JS also charged an external operating cost; no equivalent is part of
    // the scoped paired posting. Only these suppliers' real funds are compared.
    assert_eq!(central.cash + east.cash + state.farm.cash, 20);
}

#[test]
fn periodic_harvest_supplies_centre_then_east_after_disconnection_and_restart() {
    let temp = Temp::new("reference");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(0)).unwrap();
    assert!(owner.farm_production().is_none());
    owner.attach_farm_production(YIELD).unwrap();
    assert_eq!(
        &command_checkpoint::load(&path).unwrap().state[..8],
        b"SMPAIR05"
    );
    observe("start", &owner);
    assert_eq!(owner.advance(START + 299).unwrap(), None);
    observe("start", &owner);
    let centre = owner.advance(START + 300).unwrap().unwrap();
    assert_eq!(centre.procurement.map(|r| r.quantity), [2, 0]);
    observe("central", &owner);

    owner.set_route_closed(1, 10, true).unwrap();
    let blocked = owner.advance(START + 600).unwrap().unwrap();
    assert!(blocked.freight_route.is_empty());
    assert_eq!(blocked.procurement.map(|r| r.quantity), [0, 0]);
    observe("blocked", &owner);
    let bytes = std::fs::read(&path).unwrap();
    drop(owner);

    let mut owner = PairedMarketFile::open(&path).unwrap();
    observe("blocked", &owner);
    assert_eq!(owner.advance(START + 600).unwrap(), None);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    owner.set_route_closed(1, 10, false).unwrap();
    owner
        .set_policy(PairedMarketPolicy {
            central_open: false,
            ..owner.snapshot().policy
        })
        .unwrap();
    let east = owner.advance(START + 900).unwrap().unwrap();
    assert_eq!(east.procurement.map(|r| r.quantity), [0, 4]);
    observe("east", &owner);

    owner
        .set_policy(PairedMarketPolicy {
            farm_open: false,
            ..owner.snapshot().policy
        })
        .unwrap();
    let closed = owner.advance(START + 1200).unwrap().unwrap();
    assert_eq!(closed.procurement.map(|r| r.quantity), [0; 2]);
    observe("closed-farm", &owner);
}

#[test]
fn joint_stage_rejects_bad_multiplier_and_late_posting_overflow_without_publishing_a_harvest() {
    let temp = Temp::new("failure");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(0)).unwrap();
    for invalid in [f64::NAN, f64::INFINITY, 0.499, 2.001] {
        assert!(
            owner
                .attach_farm_production(PairedFarmProduction {
                    yield_multiplier: invalid,
                    ..YIELD
                })
                .is_err()
        );
    }
    assert!(owner.farm_production().is_none());
    owner.attach_customers(0, START as f64, &[75; 4]).unwrap();
    owner
        .attach_public_food_aid(
            FiscalLedger::from_legacy_without_tax(120, MAX_SAFE, START).unwrap(),
            None,
            0,
        )
        .unwrap();
    owner.attach_farm_production(YIELD).unwrap();
    let before = owner.snapshot().clone();
    let customers = owner.customers().unwrap().clone();
    let bytes = std::fs::read(&path).unwrap();
    assert!(owner.advance(START + 300).is_err()); // Centre posting would overflow global sequence.
    assert_eq!(owner.snapshot(), &before);
    assert_eq!(owner.customers().unwrap(), &customers);
    assert_eq!(owner.farm_production(), Some(YIELD));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);

    // Keep the freight blocked and that same due period can publish two crops
    // without advancing the saturated global posting sequence.
    owner.set_route_closed(1, 10, true).unwrap();
    assert!(owner.advance(START + 300).unwrap().is_some());
    assert_eq!(owner.farm_production().unwrap().total_produced, 2);
    assert_eq!(owner.snapshot().farm.stock, 2);
    assert_eq!(
        owner
            .customers()
            .unwrap()
            .public_food_aid()
            .unwrap()
            .fiscal
            .ledger_seq,
        MAX_SAFE
    );

    let mut corrupt = command_checkpoint::load(&path).unwrap().state;
    corrupt[16..24].copy_from_slice(&f64::NAN.to_le_bytes());
    let path_bad = temp.0.join("malformed");
    command_checkpoint::save(&path_bad, &corrupt, &CommandReceipts::default()).unwrap();
    assert!(PairedMarketFile::open(&path_bad).is_err());
}

#[test]
fn stock_and_safe_integer_counter_caps_limit_real_due_production() {
    let temp = Temp::new("caps");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(19_999)).unwrap();
    owner
        .attach_farm_production(PairedFarmProduction {
            total_produced: MAX_SAFE - 1,
            ..YIELD
        })
        .unwrap();
    owner.set_route_closed(1, 10, true).unwrap();
    owner.advance(START + 300).unwrap().unwrap();
    assert_eq!(owner.snapshot().farm.stock, 20_000);
    assert_eq!(owner.farm_production().unwrap().total_produced, MAX_SAFE);
    owner.set_route_closed(1, 10, false).unwrap();
    owner.advance(START + 600).unwrap().unwrap();
    assert_eq!(owner.snapshot().farm.stock, 19_980);
    owner.set_route_closed(1, 10, true).unwrap();
    owner.advance(START + 900).unwrap().unwrap();
    assert_eq!(owner.snapshot().farm.stock, 19_980);
    assert_eq!(owner.farm_production().unwrap().total_produced, MAX_SAFE);
}
