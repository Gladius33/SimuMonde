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
        regional_supply::{
            HistoricalFoodWait, HistoricalFoodWaits, PairedHistoricalServiceError,
            PairedMarketFile, PairedMarketPhase, PairedMarketPolicy, PairedMarketSnapshot,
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
struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "simumonde-411-arrivals-{}-{name}",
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

fn starter(population: usize, east: bool) -> PairedMarketSnapshot {
    let markets = [(2, 4), (3, 4 * u64::from(east))].map(|(price, stock)| FoodMarket {
        cash: 0,
        stock,
        price,
        ledger_seq: 0,
        sales: 0,
    });
    let claims = ClaimIndex::new(population).unwrap();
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
            east_open: east,
        },
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { cash: 0, stock: 0 },
        markets,
        payroll: PayrollCheckpoint::capture(&claims, &debtors, &vec![20; population]).unwrap(),
        assignments: vec![None; population],
    }
}

fn observe(name: &str, owner: &PairedMarketFile) {
    // Measured via archived World._serveDestinations on the real Base/East
    // catalogue, from the five exact position/goal/activity/route cases below.
    let (_, values) = include_str!("../../../fixtures/paired-market-arrival-v0.4.126.tsv")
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
    let [central, east] = snapshot.markets;
    let wallet_total: u64 = snapshot
        .payroll
        .wallets
        .iter()
        .map(|&wallet| u64::from(wallet))
        .sum();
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
        .chain(std::iter::once(
            wallet_total + central.cash + east.cash - 100,
        ))
        .collect();
    assert_eq!(actual, expected);
}

fn archived_arrivals(layout: HistoricalLayout) -> MobilityWorld {
    let mut world = layout.create_world(5, 1).unwrap();
    let cases = [
        ([840.0, 860.0], [840.0, 860.0], Activity::Food, 0),
        ([1810.0, 790.0], [1810.0, 790.0], Activity::Food, 0),
        ([1801.0, 790.0], [1799.0, 790.0], Activity::Food, 0),
        ([850.0, 860.0], [850.0, 860.0], Activity::Food, 255),
        ([860.0, 860.0], [860.0, 860.0], Activity::Work, 0),
    ];
    let mut observed = world.household_visit_checkpoint();
    observed.captured_time = START as f64 + 0.16;
    observed.navigation.time = observed.captured_time;
    observed.captured_tick = 1;
    observed.navigation.tick = 1;
    for (i, (at, goal, activity, nodes)) in cases.into_iter().enumerate() {
        let row = &mut observed.navigation.agents[i];
        row.position = at;
        row.goal = goal;
        row.moving = false;
        row.route_count = nodes;
        row.route_cursor = 0;
        row.last_update = observed.captured_time;
        observed.visits[i].activity = activity as u8;
    }
    world.restore_household_visit_checkpoint(&observed).unwrap();
    world
}

#[test]
fn actual_historical_geometry_and_route_gates_match_base_and_east_reference() {
    let temp = Temp::new("reference");
    for (name, layout) in [
        ("base", HistoricalLayout::Base),
        ("east", HistoricalLayout::EastMarket),
    ] {
        let world = archived_arrivals(layout);
        let path = temp.0.join(name);
        let mut owner = PairedMarketFile::create(&path, starter(5, name == "east")).unwrap();
        owner.attach_customers(0, START as f64, &[90; 5]).unwrap();
        let geometry_wallets = world.mobility().population().wallet().to_vec();
        let served = owner.serve_historical_arrivals(&world).unwrap().unwrap();
        assert_eq!(served.central_served, [0]);
        assert_eq!(
            served.east_served,
            if name == "east" { vec![1] } else { vec![] }
        );
        observe(name, &owner);
        assert!(owner.customers().unwrap().waiting().is_empty());
        assert_eq!(world.mobility().population().wallet(), &geometry_wallets);
        assert_eq!(world.tick(), 1);
        let before = std::fs::read(&path).unwrap();
        drop(owner);
        let mut owner = PairedMarketFile::open(&path).unwrap();
        assert!(owner.serve_historical_arrivals(&world).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[test]
fn actual_movement_not_declared_slot_causes_first_sale_only_after_reaching_goal() {
    let temp = Temp::new("moving");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(1, false)).unwrap();
    owner.attach_customers(0, START as f64, &[90]).unwrap();
    let mut world = HistoricalLayout::Base.create_world(1, 1).unwrap();
    let mut starting = world.household_visit_checkpoint();
    starting.navigation.observer = [840.0, 910.0];
    starting.navigation.agents[0].position = [840.0, 910.0];
    starting.navigation.agents[0].goal = [920.0, 910.0];
    starting.navigation.agents[0].moving = true;
    starting.navigation.agents[0].route_count = 0;
    starting.navigation.agents[0].route_cursor = 0;
    starting.visits[0].activity = Activity::Food as u8;
    world.restore_household_visit_checkpoint(&starting).unwrap();
    world.step(0.0, 1.0).unwrap();
    let not_arrived = owner.serve_historical_arrivals(&world).unwrap().unwrap();
    assert!(not_arrived.central_served.is_empty());
    assert_eq!(owner.snapshot().payroll.wallets, [20]);

    for _ in 0..120 {
        world.step(0.5, 1.0).unwrap();
        let after = owner.serve_historical_arrivals(&world).unwrap().unwrap();
        if after.central_served == [0] {
            let at = world.mobility().population().x()[0];
            assert!(at > 840.0 && (at - 920.0).abs() <= 18.0);
            assert_eq!(owner.snapshot().payroll.wallets, [18]);
            assert_eq!(owner.customers().unwrap().hunger(), &[48]);
            assert_eq!(owner.snapshot().markets[0].sales, 1);
            return;
        }
    }
    panic!("live navigation never reached the market");
}

#[test]
fn foreign_geography_closed_mismatch_and_changed_roads_cannot_publish() {
    let temp = Temp::new("mismatch");
    let path = temp.0.join("markets");
    let mut owner = PairedMarketFile::create(&path, starter(5, true)).unwrap();
    owner.attach_customers(0, START as f64, &[90; 5]).unwrap();
    let before = std::fs::read(&path).unwrap();

    let custom = MobilityWorld::new(5, 1, RoadNetwork::default(), &[]).unwrap();
    assert!(matches!(
        owner.serve_historical_arrivals(&custom),
        Err(PairedHistoricalServiceError::Layout)
    ));
    let wrong = HistoricalLayout::EastMarket.create_world(4, 1).unwrap();
    assert!(matches!(
        owner.serve_historical_arrivals(&wrong),
        Err(PairedHistoricalServiceError::Population)
    ));
    let missing_east = archived_arrivals(HistoricalLayout::Base);
    assert!(matches!(
        owner.serve_historical_arrivals(&missing_east),
        Err(PairedHistoricalServiceError::Availability)
    ));

    let mut world = archived_arrivals(HistoricalLayout::EastMarket);
    world.set_paused(true);
    assert_eq!(owner.serve_historical_arrivals(&world).unwrap(), None);
    world.set_paused(false);
    let central = HistoricalLayout::EastMarket
        .admission_index("market")
        .unwrap();
    world.set_building_limit(central, 0).unwrap();
    assert!(matches!(
        owner.serve_historical_arrivals(&world),
        Err(PairedHistoricalServiceError::Availability)
    ));
    world.reset_building_limit(central).unwrap();
    world.set_road_closed(1, 10, true).unwrap();
    assert!(matches!(
        owner.serve_historical_arrivals(&world),
        Err(PairedHistoricalServiceError::Roads)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(owner.snapshot().payroll.wallets, [20; 5]);

    assert!(owner.set_route_closed(1, 10, true).unwrap());
    assert!(matches!(
        owner.serve_historical_arrivals(&world),
        Ok(Some(_))
    ));
}

#[test]
fn observed_dual_waiting_rows_restore_older_first_at_each_real_outlet() {
    let path = Temp::new("waiting");
    let file = path.0.join("markets");
    let mut owner = PairedMarketFile::create(&file, starter(4, true)).unwrap();
    let mut world = HistoricalLayout::EastMarket.create_world(4, 1).unwrap();
    let mut scene = world.household_visit_checkpoint();
    let positions = [
        [840.0, 860.0],
        [842.0, 860.0],
        [1810.0, 790.0],
        [1812.0, 790.0],
    ];
    let time = START as f64 + 2.0;
    for (i, at) in positions.into_iter().enumerate() {
        let row = &mut scene.navigation.agents[i];
        row.position = at;
        row.goal = at;
        row.moving = false;
        row.route_count = 0;
        row.route_cursor = 0;
        row.last_update = time;
        scene.visits[i].activity = Activity::Food as u8;
    }
    scene.captured_time = time;
    scene.navigation.time = time;
    scene.captured_tick = 3;
    scene.navigation.tick = 3;
    world.restore_household_visit_checkpoint(&scene).unwrap();
    let row = |resident_id, age| HistoricalFoodWait {
        resident_id,
        since: time - age,
    };
    let central = [row(1, 0.0), row(2, 1.0)];
    let east = [row(3, 0.0), row(4, 1.0)];
    let observation = HistoricalFoodWaits {
        tick: 3,
        time,
        central: &central,
        east: &east,
    };
    let original = std::fs::read(&file).unwrap();
    for bad in [
        HistoricalFoodWaits {
            tick: 2,
            ..observation
        },
        HistoricalFoodWaits {
            time: time + 0.16,
            ..observation
        },
        HistoricalFoodWaits {
            central: &east,
            ..observation
        },
        HistoricalFoodWaits {
            east: &[east[0], central[0]],
            ..observation
        },
        HistoricalFoodWaits {
            central: &[central[0], central[0]],
            ..observation
        },
        HistoricalFoodWaits {
            central: &[row(0, 0.0)],
            ..observation
        },
        HistoricalFoodWaits {
            central: &[row(1, -1.0)],
            ..observation
        },
        HistoricalFoodWaits {
            central: &[row(1, f64::NAN)],
            ..observation
        },
    ] {
        assert!(
            owner
                .attach_historical_waiting(&world, &[90; 4], bad)
                .is_err()
        );
    }
    assert!(
        owner
            .attach_historical_waiting(&world, &[49, 90, 90, 90], observation)
            .is_err()
    );
    assert!(owner.customers().is_none());
    assert_eq!(std::fs::read(&file).unwrap(), original);
    let balances = owner.snapshot().clone();
    owner
        .attach_historical_waiting(&world, &[90; 4], observation)
        .unwrap();
    assert_eq!(*owner.snapshot(), balances);
    let attached = std::fs::read(&file).unwrap();
    drop(owner);

    let mut owner = PairedMarketFile::open(&file).unwrap();
    assert_eq!(
        owner
            .customers()
            .unwrap()
            .waiting()
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        [(0, time), (1, time - 1.0), (2, time), (3, time - 1.0)]
    );
    assert!(
        owner
            .attach_historical_waiting(&world, &[90; 4], observation)
            .is_err()
    );
    assert!(owner.serve_historical_arrivals(&world).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), attached);
    scene.navigation.time = time + 0.16;
    scene.captured_time = time + 0.16;
    scene.navigation.tick = 4;
    scene.captured_tick = 4;
    world.restore_household_visit_checkpoint(&scene).unwrap();
    let report = owner.serve_historical_arrivals(&world).unwrap().unwrap();
    // Independently measured archive World._serveDestinations, including
    // v3 serialize/deserialize at tick 3, exact first-sale ages and cash.
    assert_eq!(
        (report.central_served, report.east_served),
        (vec![1], vec![3])
    );
    assert_eq!(
        (report.central_wait_seconds, report.east_wait_seconds),
        (world.time() - (time - 1.0), world.time() - (time - 1.0))
    );
    drop(owner);
    let owner = PairedMarketFile::open(&file).unwrap();
    assert_eq!(
        owner
            .customers()
            .unwrap()
            .waiting()
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        [(0, time), (2, time)]
    );
    let [central, east] = owner.snapshot().markets;
    assert_eq!(
        [central.cash, central.stock, east.cash, east.stock],
        [2, 3, 3, 3]
    );
    assert_eq!(owner.snapshot().payroll.wallets, [20, 18, 20, 17]);
    assert_eq!(owner.customers().unwrap().hunger(), &[90, 48, 90, 48]);
    assert_eq!(
        80,
        central.cash
            + east.cash
            + owner
                .snapshot()
                .payroll
                .wallets
                .iter()
                .map(|&v| u64::from(v))
                .sum::<u64>()
    );
}
