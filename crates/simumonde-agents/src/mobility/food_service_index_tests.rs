use super::*;
use crate::{
    decision::Activity,
    decision_transaction::{DecisionPlaces, Place},
    food_queue::{FoodAid, FoodMarket, FoodQueue, FoodReport},
};
use std::path::PathBuf;

const MARKET: Place = Place {
    x: 830.0,
    y: 850.0,
    width: 190.0,
    height: 120.0,
};
const BUILDINGS: [(Rectangle, u32); 1] = [(
    Rectangle {
        x: MARKET.x,
        y: MARKET.y,
        width: MARKET.width,
        height: MARKET.height,
    },
    100,
)];
const FRAME: DecisionFrame = DecisionFrame {
    places: DecisionPlaces {
        workplace: None,
        clinic: None,
        food: Some(MARKET),
        park: MARKET,
        has_admission_request: false,
        alternative_market_exists: false,
        selected_market_changed: false,
    },
    current_market: MARKET,
    market_open: true,
    market_has_stock: true,
    market_accessible: true,
    food_waiting: false,
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        for _ in 0..64 {
            let seq = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simumonde-central-index-{}-{time}-{seq}",
                std::process::id()
            ));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => panic!("create central qualification directory: {e}"),
            }
        }
        panic!("no available central qualification directory");
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Service {
    queue: FoodQueue,
    market: FoodMarket,
    aid: FoodAid,
}
impl Service {
    fn new(stock: u64) -> Self {
        Self {
            queue: FoodQueue::default(),
            market: FoodMarket {
                stock,
                price: 2,
                cash: 0,
                sales: 0,
                ledger_seq: 0,
            },
            aid: FoodAid {
                treasury: 0,
                spent: 0,
                household_transfers: 0,
            },
        }
    }

    fn view(&mut self) -> HouseholdFoodService<'_> {
        HouseholdFoodService {
            building: 0,
            queue: &mut self.queue,
            market: &mut self.market,
            aid: &mut self.aid,
        }
    }
}

fn setup(mode: &str, count: usize, start_tick: u64) -> MobilityWorld {
    let mut p = LegacyPopulation::new(count, 1).unwrap();
    p.x.fill(850.0);
    p.y.fill(870.0);
    p.goal_x.copy_from_slice(&p.x);
    p.goal_y.copy_from_slice(&p.y);
    p.activity.fill(Activity::Food as u8);
    p.next_decision.fill(1e9);
    p.hunger.fill(90);
    p.energy.fill(60);
    p.health.fill(100);
    p.jobs.fill(0);
    p.employer.fill(0);
    p.wallet.fill(100);
    if mode == "filtered" {
        for slot in 0..count {
            if slot % 3 == 0 {
                p.x[slot] = 829.875;
                p.goal_x[slot] = 829.875;
            }
            if slot % 5 == 0 {
                p.hunger[slot] = 20;
            }
            if slot % 7 == 0 {
                p.route_count[slot] = 255;
            }
        }
    } else if mode == "entry" {
        p.x.copy_from_slice(&[829.0, 850.0, 860.0, 831.0]);
        p.goal_x.copy_from_slice(&[835.0, 850.0, 860.0, 831.0]);
        p.route_count[2] = 255;
        p.hunger[3] = 20;
    }
    let mut world = MobilityWorld::from_initial_mobility(
        Mobility::new(p, RoadNetwork::default(), &BUILDINGS).unwrap(),
    );
    world.tick = start_tick;
    world.set_observer([850.0, 870.0]).unwrap();
    world
}

fn ids(field: &str) -> Vec<u32> {
    if field == "-" {
        Vec::new()
    } else {
        field
            .split(',')
            .map(|value| value.parse().unwrap())
            .collect()
    }
}

fn amount(field: &str) -> u64 {
    field.parse().unwrap()
}

fn step(
    world: &mut MobilityWorld,
    service: &mut Service,
    frames: &[DecisionFrame],
    dt: f64,
) -> (MobilityTick, FoodReport) {
    world
        .step_with_household_food_queue(dt / 12.0, 1.0, frames, service.view())
        .unwrap()
}

#[test]
fn archived_indexed_food_selection_rotation_and_capacity_survive_actual_file_resume() {
    let reference =
        include_str!("../../../../fixtures/household-central-food-service-index-v0.4.126.tsv");
    let scratch = Scratch::new();
    let mut throughput = Vec::new();
    for (mode, count, start_tick, stock) in [
        ("rotation", 12, 4, 120),
        ("filtered", 30, 22, 5),
        ("entry", 4, 0, 2),
        ("coarse", 60, 0, 120),
        ("fine", 60, 0, 120),
    ] {
        let mut world = setup(mode, count, start_tick);
        let mut service = Service::new(stock);
        let frames = vec![FRAME; count];
        let split = scratch.0.join(format!("{mode}-split.bin"));
        let direct = scratch.0.join(format!("{mode}-direct.bin"));
        let rewritten = scratch.0.join(format!("{mode}-reopened.bin"));
        let mut resumed = None;
        for (index, row) in reference
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .filter_map(|(name, row)| (mode == name).then_some(row))
            .enumerate()
        {
            let f: Vec<_> = row.split('\t').collect();
            assert_eq!(amount(f[0]), index as u64 + 1);
            let dt = f[1].parse().unwrap();
            let (tick, report) = step(&mut world, &mut service, &frames, dt);
            assert_eq!(tick.tick, amount(f[2]), "{mode} {index}");
            assert_eq!(tick.time, f[3].parse::<f64>().unwrap(), "{mode} {index}");
            let p = world.mobility.population();
            let stable = |&slot: &usize| p.agent_ids()[slot];
            assert_eq!(
                report.served.iter().map(stable).collect::<Vec<_>>(),
                ids(f[4]),
                "{mode} {index}"
            );
            assert_eq!(
                service
                    .queue
                    .waiting()
                    .keys()
                    .map(stable)
                    .collect::<Vec<_>>(),
                ids(f[5]),
                "{mode} {index}"
            );
            assert_eq!(service.market.stock, amount(f[6]));
            assert_eq!(service.market.sales, amount(f[7]));
            assert_eq!(service.market.cash, amount(f[8]));
            let wallets: u64 = p.wallet().iter().map(|&value| u64::from(value)).sum();
            assert_eq!(wallets, amount(f[9]));
            assert_eq!(wallets + service.market.cash, count as u64 * 100);
            assert!((report.wait_seconds - f[10].parse::<f64>().unwrap()).abs() < 1e-8);
            if mode == "entry" && index == 0 {
                assert!(f64::from(p.x()[0]) > MARKET.x && report.served.contains(&0));
                assert_eq!(p.hunger()[2], 90, "blocked route cannot dispense");
                assert_eq!(
                    p.hunger()[3],
                    20,
                    "below-threshold resident cannot dispense"
                );
            }

            if index == 0 {
                world
                    .save_household_market_file(&split, &service.view())
                    .unwrap();
                let mut other = setup(mode, count, start_tick);
                let mut saved_service = Service::new(0);
                other
                    .recover_household_market_file(&split, saved_service.view())
                    .unwrap();
                assert_eq!(saved_service.queue.waiting(), service.queue.waiting());
                // A zero-size externally supplied decision frame cannot mutate
                // the published queue, movements, time or balances on reopen.
                let saved = std::fs::read(&split).unwrap();
                assert_eq!(
                    other.step_with_household_food_queue(0.5, 1.0, &[], saved_service.view()),
                    Err(ScheduleError::DecisionInput),
                );
                other
                    .save_household_market_file(&rewritten, &saved_service.view())
                    .unwrap();
                assert_eq!(std::fs::read(&rewritten).unwrap(), saved);
                assert_eq!(std::fs::read(&split).unwrap(), saved);
                resumed = Some((other, saved_service));
            } else {
                let (other, restored) = resumed.as_mut().unwrap();
                assert_eq!(step(other, restored, &frames, dt), (tick, report));
                assert_eq!(restored.queue.waiting(), service.queue.waiting());
                assert_eq!(restored.market, service.market);
            }
        }
        let (other, mut saved_service) = resumed.unwrap();
        world
            .save_household_market_file(&direct, &service.view())
            .unwrap();
        other
            .save_household_market_file(&rewritten, &saved_service.view())
            .unwrap();
        assert_eq!(
            std::fs::read(&direct).unwrap(),
            std::fs::read(&rewritten).unwrap(),
            "{mode}"
        );
        if matches!(mode, "coarse" | "fine") {
            throughput.push((
                service.market.sales,
                service.market.stock,
                service.market.cash,
            ));
        }
    }
    assert_eq!(throughput, [(40, 80, 80), (40, 80, 80)]);
}
