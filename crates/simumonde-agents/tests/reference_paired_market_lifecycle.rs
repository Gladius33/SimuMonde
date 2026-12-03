#![cfg(all(
    feature = "economy",
    feature = "navigation",
    feature = "behavior",
    feature = "social"
))]

use simumonde_agents::{
    decision::Activity,
    food_queue::{
        FoodMarket, WholesaleSupplier,
        fiscal::FiscalLedger,
        regional_supply::{
            PairedHistoricalServiceError, PairedMarketFile, PairedMarketPhase, PairedMarketPolicy,
            PairedMarketSnapshot,
        },
    },
    mobility::{MobilityWorld, geography::HistoricalLayout},
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
        payroll_checkpoint::PayrollCheckpoint,
    },
};
use std::path::PathBuf;

const START: u64 = 28_800;
const MAP: HistoricalLayout = HistoricalLayout::EastMarket;
const INITIAL: [&str; 4] = ["market", "market", "market-east", "market-east"];

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-414-market-life-{}-{name}",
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

fn starter() -> PairedMarketSnapshot {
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
            last_period: START,
            observed_through: START,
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
        payroll: PayrollCheckpoint::capture(&claims, &debtors, &[20; 4]).unwrap(),
        assignments: vec![None; 4],
    }
}

fn actual_geometry(world: &mut MobilityWorld, tick: u64, elapsed: f64, outlets: [&str; 4]) {
    let mut observation = world.household_visit_checkpoint();
    observation.captured_tick = tick;
    observation.navigation.tick = tick;
    observation.captured_time = START as f64 + elapsed;
    observation.navigation.time = observation.captured_time;
    for (i, outlet) in outlets.into_iter().enumerate() {
        let rectangle = MAP
            .places()
            .iter()
            .find(|p| p.id == outlet)
            .unwrap()
            .rectangle;
        let coordinate = [rectangle.x as f32 + 10.0, rectangle.y as f32 + 10.0];
        let row = &mut observation.navigation.agents[i];
        row.position = coordinate;
        row.goal = coordinate;
        row.moving = false;
        row.route_count = 0;
        row.route_cursor = 0;
        row.route_nodes.fill(0);
        row.last_update = observation.captured_time;
        observation.visits[i].activity = Activity::Food as u8;
    }
    world
        .restore_household_visit_checkpoint(&observation)
        .unwrap();
}

fn observe(name: &str, owner: &PairedMarketFile) {
    // Measured via archived named-place closure, actual positions, old
    // service waits, a freight edge closure, and archive save/load/reopen.
    let (_, values) = include_str!("../../../fixtures/paired-market-lifecycle-v0.4.126.tsv")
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
    let expected_waits: Vec<usize> = waits
        .split(',')
        .map(|value| value.parse().unwrap())
        .collect();
    let snapshot = owner.snapshot();
    let queue = owner.customers().unwrap();
    let [central, east] = snapshot.markets;
    let mut roads = RoadNetwork::default();
    roads.restore_closures(&snapshot.closures).unwrap();
    let actual: Vec<u64> = [
        u64::from(snapshot.policy.central_open),
        u64::from(!roads.path(10, 6).unwrap().is_empty()),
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
    .collect();
    assert_eq!(actual, expected);
    assert_eq!(
        queue.waiting().keys().copied().collect::<Vec<_>>(),
        expected_waits
    );
    assert!(queue.waiting().values().all(|&since| since == START as f64));
    let cash: u64 = snapshot
        .payroll
        .wallets
        .iter()
        .map(|&wallet| u64::from(wallet))
        .sum();
    assert_eq!(cash + central.cash + east.cash, 80);
}

#[test]
fn live_market_closure_and_reopen_publish_together_with_old_customer_waits_after_restart() {
    let temp = Temp::new("reference");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter()).unwrap();
    owner.attach_customers(0, START as f64, &[90; 4]).unwrap();
    let mut world = MAP.create_world(4, 1).unwrap();
    actual_geometry(&mut world, 1, 0.0, INITIAL);
    let queued = owner
        .synchronize_historical_market_frame(&world)
        .unwrap()
        .unwrap();
    assert!(queued.east_served.is_empty());
    observe("queued", &owner);

    let central = MAP.admission_index("market").unwrap();
    world.set_building_limit(central, 0).unwrap();
    world.set_road_closed(1, 10, true).unwrap();
    actual_geometry(&mut world, 5, 0.16, ["market-east"; 4]);
    assert!(owner.serve_historical_arrivals(&world).is_err()); // strict adapter is unchanged
    let before = std::fs::read(&path).unwrap();
    world.set_paused(true);
    assert_eq!(
        owner.synchronize_historical_market_frame(&world).unwrap(),
        None
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
    world.set_paused(false);
    let closed = owner
        .synchronize_historical_market_frame(&world)
        .unwrap()
        .unwrap();
    assert!(closed.central_served.is_empty());
    assert_eq!(closed.east_served, [1]);
    assert_eq!(closed.abandoned, 0);
    observe("closed", &owner);
    assert_eq!(owner.snapshot().closures.closed_edges, [(1, 10)]);
    let closed_bytes = std::fs::read(&path).unwrap();
    drop(owner);

    let mut owner = PairedMarketFile::open(&path).unwrap();
    assert!(owner.synchronize_historical_market_frame(&world).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), closed_bytes);
    world.reset_building_limit(central).unwrap();
    world.set_road_closed(1, 10, false).unwrap();
    actual_geometry(
        &mut world,
        6,
        0.32,
        ["market", "market-east", "market", "market-east"],
    );
    let reopened = owner
        .synchronize_historical_market_frame(&world)
        .unwrap()
        .unwrap();
    assert_eq!(reopened.central_served, [2]);
    assert_eq!(reopened.east_served, [3]);
    observe("reopened", &owner);
    drop(owner);
    observe("reopened", &PairedMarketFile::open(&path).unwrap());
}

#[test]
fn fiscal_overflow_rolls_back_physical_adoption_with_queue_and_cash() {
    let temp = Temp::new("overflow");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter()).unwrap();
    owner.attach_customers(0, START as f64, &[90; 4]).unwrap();
    owner
        .attach_public_food_aid(
            FiscalLedger::from_legacy_without_tax(120, 9_007_199_254_740_990, START).unwrap(),
            None,
            0,
        )
        .unwrap();
    let mut world = MAP.create_world(4, 1).unwrap();
    actual_geometry(&mut world, 1, 0.0, INITIAL);
    owner.synchronize_historical_market_frame(&world).unwrap();
    let before = owner.snapshot().clone();
    let waiting = owner.customers().unwrap().clone();
    let bytes = std::fs::read(&path).unwrap();

    world
        .set_building_limit(MAP.admission_index("market").unwrap(), 0)
        .unwrap();
    world.set_road_closed(1, 10, true).unwrap();
    // Two attempted East debits at this frame exceed the global sequence.
    actual_geometry(&mut world, 2, 0.32, ["market-east"; 4]);
    assert!(matches!(
        owner.synchronize_historical_market_frame(&world),
        Err(PairedHistoricalServiceError::Service(_))
    ));
    assert_eq!(owner.snapshot(), &before);
    assert_eq!(owner.customers().unwrap(), &waiting);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn staffed_closure_and_reopening_liquidating_outlet_require_a_different_owner() {
    let temp = Temp::new("unsupported");
    let mut world = MAP.create_world(4, 1).unwrap();
    let central = MAP.admission_index("market").unwrap();
    let mut staffed = starter();
    staffed.assignments[0] = Some(Firm::Market);
    let path = temp.0.join("staff");
    let mut owner = PairedMarketFile::create(&path, staffed).unwrap();
    owner.attach_customers(0, START as f64, &[90; 4]).unwrap();
    let baseline = std::fs::read(&path).unwrap();
    world.set_building_limit(central, 0).unwrap();
    actual_geometry(&mut world, 1, 0.16, INITIAL);
    assert!(matches!(
        owner.synchronize_historical_market_frame(&world),
        Err(PairedHistoricalServiceError::StaffedClosure)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), baseline);

    let mut estate = starter();
    estate.policy.central_open = false;
    estate.payroll.accounts[0].liquidating = true;
    let path = temp.0.join("estate");
    let mut owner = PairedMarketFile::create(&path, estate).unwrap();
    owner.attach_customers(0, START as f64, &[90; 4]).unwrap();
    let baseline = std::fs::read(&path).unwrap();
    world.reset_building_limit(central).unwrap();
    assert!(matches!(
        owner.synchronize_historical_market_frame(&world),
        Err(PairedHistoricalServiceError::Availability)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), baseline);
}
