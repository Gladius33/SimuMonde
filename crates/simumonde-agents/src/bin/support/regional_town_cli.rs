use simumonde_agents::{
    MAX_AGENTS,
    decision::Activity,
    decision_transaction::{DecisionPlaces, Place},
    food_queue::{
        EastMarketStaffCycle, FoodAid, FoodMarket, FoodQueue, MarketAvailability, MarketBranch,
        MarketOperatingState, MarketPeriodCheckpoint, MarketPeriodState, WholesaleSupplier,
        fiscal::{
            EssentialAidBudget, EssentialPayrollPeriod, FiscalLedger, RegionalEssentialAdvance,
            RegionalEssentialCheckpoint, RegionalEssentialFile,
        },
        regional_supply::RegionalSupplyCheckpoint,
    },
    mobility::{
        DecisionFrame, HouseholdFoodService, MobilityWorld, RegionalHouseholdLink,
        RegionalTownRevision,
    },
    occupancy::Rectangle,
    road::{RoadClosureEdit, RoadNetwork},
    wage::{
        ArrearsAccount, Firm,
        claim_index::{IndexedClaim, PayrollSettlement},
    },
};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const HELP: &str = "Usage: simumonde-regional-town init|status <checkpoint>\n       simumonde-regional-town backup <published-checkpoint> <unused-output>\n       simumonde-regional-town compare <published-left> <published-right>\n       simumonde-regional-town set-paused <checkpoint> <pause|resume>\n       simumonde-regional-town advance <checkpoint> <steps:1..64>\n       simumonde-regional-town split <source> <new-destination> <steps:1..64>\n       simumonde-regional-town road <checkpoint> <node-a> <node-b> <close|open>\nPrefix a restore command with --legacy-central <population> for the v0.4.126 Central importer output.";
const CENTRAL: Place = Place {
    x: 830.0,
    y: 850.0,
    width: 190.0,
    height: 120.0,
};
const FRAME: DecisionFrame = DecisionFrame {
    places: DecisionPlaces {
        workplace: None,
        clinic: None,
        food: None,
        park: CENTRAL,
        has_admission_request: false,
        alternative_market_exists: false,
        selected_market_changed: false,
    },
    current_market: CENTRAL,
    market_open: false,
    market_has_stock: false,
    market_accessible: false,
    food_waiting: false,
};

fn fail(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

#[derive(Clone, Copy)]
enum Layout {
    Demo,
    LegacyCentral { population: usize },
}

impl Layout {
    fn receiving_world(self) -> Result<MobilityWorld, String> {
        // Matches the importer’s explicit v0.4.126-central contract.
        let (population, capacity) = match self {
            Self::Demo => (2, 5),
            Self::LegacyCentral { population } => (population, 5700),
        };
        let places = [(
            Rectangle {
                x: CENTRAL.x,
                y: CENTRAL.y,
                width: CENTRAL.width,
                height: CENTRAL.height,
            },
            capacity,
        )];
        // The receiving skeleton supplies dimensions and the known layout.
        // The persisted owner validates ordered IDs/bindings and restores
        // roster, wallet columns and RNG before the first command.
        MobilityWorld::new(population, 1, RoadNetwork::default(), &places).map_err(fail)
    }
}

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

fn initial() -> Result<(MobilityWorld, RegionalHouseholdLink), String> {
    let mut world = Layout::Demo.receiving_world()?;
    // The seeded population has legacy default jobs. This fixture has no
    // current employers, only one indexed arrear from an earlier period.
    let mut workplaces = [None; 2];
    for slot in 0..2 {
        world
            .release_household_job(slot, &mut workplaces)
            .map_err(fail)?;
    }
    let market = FoodMarket {
        stock: 0,
        cash: 200,
        price: 4,
        sales: 0,
        ledger_seq: 0,
    };
    let mut bootstrap_market = market;
    let mut queue = FoodQueue::default();
    let mut aid = FoodAid {
        treasury: 124,
        spent: 0,
        household_transfers: 0,
    };
    let mut resident = world
        .household_market_checkpoint(&HouseholdFoodService {
            building: 0,
            queue: &mut queue,
            market: &mut bootstrap_market,
            aid: &mut aid,
        })
        .map_err(fail)?;
    resident.visits.captured_time = 86_399.0;
    resident.visits.navigation.time = resident.visits.captured_time;
    resident.visits.navigation.observer = [829.5, 900.0];
    for slot in 0..2 {
        let start = [[829.5, 900.0], [900.0, 960.0]][slot];
        let navigation = &mut resident.visits.navigation.agents[slot];
        navigation.position = start;
        navigation.goal = [[846.0, 900.0], start][slot];
        navigation.last_update = resident.visits.captured_time;
        navigation.route_count = 0;
        navigation.route_cursor = 0;
        navigation.moving = false;
        let visit = &mut resident.visits.visits[slot];
        visit.home = start;
        visit.activity = [Activity::Food as u8, Activity::Rest as u8][slot];
        visit.next_decision = 90_000.0;
        let row = &mut resident.residents[slot];
        row.job = 0;
        row.wallet = [0, 100][slot];
        row.hunger = [52, 0][slot];
    }
    world
        .restore_household_market_checkpoint(
            HouseholdFoodService {
                building: 0,
                queue: &mut queue,
                market: &mut bootstrap_market,
                aid: &mut aid,
            },
            &resident,
        )
        .map_err(fail)?;

    let farm = WholesaleSupplier { stock: 10, cash: 0 };
    let mut clock = EastMarketStaffCycle::new(86_100);
    let mut assignments = vec![None; 2];
    let primed = clock
        .advance(
            86_399,
            MarketOperatingState {
                central: MarketAvailability::Open,
                east: MarketAvailability::Absent,
            },
            &mut assignments,
            &[0.0; 2],
            &[false; 2],
        )
        .map_err(fail)?;
    if primed.periods != 0 {
        return Err("initial observation crossed a regional period".into());
    }
    let economy = RegionalEssentialFile::from_checkpoint(RegionalEssentialCheckpoint {
        supply: RegionalSupplyCheckpoint {
            branch: MarketBranch::Central,
            closures: world.road_closure_checkpoint(),
            market,
            farm,
            blocked_periods: 0,
        },
        market: MarketPeriodCheckpoint {
            state: MarketPeriodState {
                branch: MarketBranch::Central,
                clock,
                market,
                supplier: farm,
                debtor: account(Firm::Market, 200),
                wallets: vec![0, 100],
                assignments,
                east_work_seconds: vec![0.0; 2],
                east_working: vec![false; 2],
                credits: vec![0.0; 2],
                remainders: vec![0.0; 2],
            },
            claims: vec![IndexedClaim {
                firm: Firm::Farm,
                slot: 0,
                due: 4,
            }],
        },
        essential: EssentialPayrollPeriod::from_snapshot(
            0,
            EssentialAidBudget::from_spent(120, 120).map_err(fail)?,
            86_100,
        )
        .map_err(fail)?,
        public: FiscalLedger::from_legacy_without_tax(124, 0, 86_100)
            .map_err(fail)?
            .checkpoint(),
        farm: account(Firm::Farm, 0),
        clinic: account(Firm::Clinic, 0),
        other_market: None,
        last_posting: None,
    })
    .map_err(fail)?;
    let ids = world.mobility().population().agent_ids();
    let link = RegionalHouseholdLink::bind(&world, economy, ids, 0, 0, 0).map_err(fail)?;
    Ok((world, link))
}

fn open(path: &Path, layout: Layout) -> Result<(MobilityWorld, RegionalHouseholdLink), String> {
    let mut world = layout.receiving_world()?;
    let link = RegionalHouseholdLink::open_file(&mut world, path, 0).map_err(fail)?;
    Ok((world, link))
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("state"));
        let _ = fs::remove_dir(&self.0);
    }
}

fn create(
    world: &MobilityWorld,
    link: &RegionalHouseholdLink,
    target: &Path,
) -> Result<(), String> {
    let parent = target.parent().unwrap_or_else(|| Path::new(""));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(false);
    for counter in 0..64 {
        let path = parent.join(format!(
            ".simumonde-regional-town-{}-{counter}",
            std::process::id()
        ));
        match builder.create(&path) {
            Ok(()) => {
                let staged = Scratch(path);
                let file = staged.0.join("state");
                link.save_file(world, &file).map_err(fail)?;
                return fs::hard_link(file, target).map_err(fail);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(fail(error)),
        }
    }
    Err("could not reserve a staging directory".into())
}

#[derive(Default)]
struct Effects {
    committed: u32,
    served: Vec<u32>,
    served_total: usize,
    wait_seconds: f64,
    replanned: Option<usize>,
}

fn advance(
    world: &mut MobilityWorld,
    link: &mut RegionalHouseholdLink,
    steps: u8,
) -> Result<Effects, String> {
    if world.paused() {
        return Err(
            "regional town is paused; explicitly set-paused resume before advancing".into(),
        );
    }
    let mut effects = Effects::default();
    let frames = vec![FRAME; world.mobility().population().count()];
    let rate = link.playback_rate();
    for _ in 0..steps {
        let event = link
            .step(world, 0.5 / 12.0, rate, &frames, true)
            .map_err(fail)?;
        effects.committed += u32::from(matches!(
            event.regional,
            RegionalEssentialAdvance::Committed(_)
        ));
        effects.wait_seconds += event.service.wait_seconds;
        let ids = world.mobility().population().agent_ids();
        effects.served_total += event.service.served.len();
        for slot in event
            .service
            .served
            .into_iter()
            .take(64 - effects.served.len())
        {
            effects
                .served
                .push(*ids.get(slot).ok_or("invalid served resident")?);
        }
    }
    Ok(effects)
}

fn emit(
    world: &MobilityWorld,
    link: &RegionalHouseholdLink,
    effects: Effects,
    layout: Layout,
) -> Result<(), String> {
    let economy = link.economy();
    let p = world.mobility().population();
    let central = economy.supply.market;
    let [farm_wages, clinic_wages] = [
        economy.farm.account.wages_paid,
        economy.clinic.account.wages_paid,
    ];
    let (food_spent, household_transfers) = link.food_budget();
    let roads = world
        .road_closure_checkpoint()
        .closed_edges
        .into_iter()
        .map(|(a, b)| format!("[{a},{b}]"))
        .collect::<Vec<_>>()
        .join(",");
    let replanned = effects
        .replanned
        .map_or_else(|| "null".to_owned(), |value| value.to_string());
    let sample = p.count().min(16);
    let positions = p
        .x()
        .iter()
        .zip(p.y())
        .take(sample)
        .map(|(x, y)| format!("[{x},{y}]"))
        .collect::<Vec<_>>()
        .join(",");
    let metadata = match layout {
        Layout::Demo => String::new(),
        Layout::LegacyCentral { population } => format!(
            r#","layout":"v0.4.126-central","population":{population},"sample_ids":{:?},"served_total":{}"#,
            &p.agent_ids()[..sample],
            effects.served_total,
        ),
    };
    let mut output = io::stdout().lock();
    writeln!(output, concat!(
        r#"{{"scope":"native-central-regional-town","tick":{},"sim_time_s":{},"regional_period":{},"#,
        r#""positions":[{positions}],"hunger":{:?},"wallets":{:?},"#,
        r#""central":{{"stock":{},"cash":{},"sales":{}}},"farm_stock":{},"treasury":{},"wages_paid":[{farm_wages},{clinic_wages}],"#,
        r#""food_spent":{food_spent},"household_transfers":{household_transfers},"closed_roads":[{roads}],"#,
        r#""paused":{paused},"playback_rate":{playback_rate},"effects":{{"regional_commits":{},"served_ids":{:?},"wait_seconds":{},"replanned":{replanned}}}{metadata}}}"#,
    ), world.tick(), world.time(), economy.market.state.clock.last_period(),
       &p.hunger()[..sample], &p.wallet()[..sample],
       central.stock, central.cash, central.sales, economy.supply.farm.stock, economy.public.treasury,
       effects.committed, effects.served, effects.wait_seconds,
       farm_wages=farm_wages, clinic_wages=clinic_wages, food_spent=food_spent,
       household_transfers=household_transfers, roads=roads, replanned=replanned,
       positions=positions, metadata=metadata, paused=world.paused(), playback_rate=link.playback_rate(),
    ).and_then(|()| output.flush()).map_err(fail)
}

fn revision_json(r: RegionalTownRevision) -> String {
    format!(
        concat!(
            r#"{{"tick":{},"time":{},"paused":{},"regional_period":{},"admission_requests":{},"#,
            r#""food_requests":{},"wallet_total":{},"public_ledger_sequence":{},"playback_rate":{}}}"#,
        ),
        r.tick,
        r.time,
        r.paused,
        r.regional_period,
        r.admission_requests,
        r.food_requests,
        r.wallet_total,
        r.public_ledger_sequence,
        r.playback_rate,
    )
}

fn unsigned(value: &OsStr) -> Option<u8> {
    let value = value.to_str()?;
    if value.is_empty() || value.len() > 3 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn step_count(value: &OsStr) -> Result<u8, &'static str> {
    unsigned(value)
        .filter(|steps| (1..=64).contains(steps))
        .ok_or("step count must be 1..=64")
}

pub fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (layout, args) = if let [flag, count, rest @ ..] = args.as_slice()
        && flag == "--legacy-central"
    {
        let population = count
            .to_str()
            .filter(|text| {
                !text.is_empty() && text.len() <= 6 && text.bytes().all(|b| b.is_ascii_digit())
            })
            .and_then(|text| text.parse::<usize>().ok())
            .filter(|&value| (1..=MAX_AGENTS).contains(&value))
            .ok_or(
                "legacy Central population must be the importer-reported number in 1..=100000",
            )?;
        (Layout::LegacyCentral { population }, rest)
    } else {
        (Layout::Demo, args.as_slice())
    };
    match args {
        [flag] if flag == "-h" || flag == "--help" => {
            println!("{HELP}");
            Ok(())
        }
        [command, file] if command == "init" && matches!(layout, Layout::Demo) => {
            let (world, link) = initial()?;
            create(&world, &link, Path::new(file))?;
            emit(&world, &link, Effects::default(), layout)
        }
        [command, file] if command == "status" => {
            let (world, link) = open(Path::new(file), layout)?;
            emit(&world, &link, Effects::default(), layout)
        }
        [command, file, action] if command == "set-paused" => {
            let pause = match action.to_str() {
                Some("pause") => true,
                Some("resume") => false,
                _ => return Err("set-paused action must be pause or resume".into()),
            };
            let path = Path::new(file);
            let (mut world, link) = open(path, layout)?;
            if world.paused() != pause {
                world.set_paused(pause);
                link.save_file(&world, path).map_err(fail)?;
            }
            emit(&world, &link, Effects::default(), layout)
        }
        [command, left, right] if command == "compare" => {
            let comparison = RegionalHouseholdLink::compare_files_for_branch(
                layout.receiving_world()?,
                Path::new(left),
                Path::new(right),
                0,
                MarketBranch::Central,
            )
            .map_err(fail)?;
            println!(
                concat!(
                    r#"{{"scope":"native-central-regional-town","exact_bytes":{},"left":{},"right":{},"#,
                    r#""navigation_changed":{},"roads_changed":{},"admission_changed":{},"food_queue_changed":{},"#,
                    r#""wallets_changed":{},"work_credits_changed":{},"regional_accounts_changed":{},"wage_claims_changed":{}}}"#,
                ),
                comparison.exact_bytes,
                revision_json(comparison.left),
                revision_json(comparison.right),
                comparison.navigation_changed,
                comparison.roads_changed,
                comparison.admission_changed,
                comparison.food_queue_changed,
                comparison.wallets_changed,
                comparison.work_credits_changed,
                comparison.regional_accounts_changed,
                comparison.wage_claims_changed,
            );
            Ok(())
        }
        [command, source, target] if command == "backup" => {
            RegionalHouseholdLink::backup_file_for_branch(
                layout.receiving_world()?,
                Path::new(source),
                Path::new(target),
                0,
                MarketBranch::Central,
            )
            .map_err(fail)?;
            println!(r#"{{"outcome":"backed-up","scope":"native-central-regional-town"}}"#);
            Ok(())
        }
        [command, file, steps] if command == "advance" => {
            let count = step_count(steps)?;
            let path = Path::new(file);
            let (mut world, mut link) = open(path, layout)?;
            let effects = advance(&mut world, &mut link, count)?;
            link.save_file(&world, path).map_err(fail)?;
            emit(&world, &link, effects, layout)
        }
        [command, source, target, steps] if command == "split" => {
            let count = step_count(steps)?;
            let (mut world, mut link) = open(Path::new(source), layout)?;
            let effects = advance(&mut world, &mut link, count)?;
            create(&world, &link, Path::new(target))?;
            emit(&world, &link, effects, layout)
        }
        [command, file, a, b, mode] if command == "road" => {
            let a = unsigned(a).ok_or("invalid road endpoint")?;
            let b = unsigned(b).ok_or("invalid road endpoint")?;
            let closed = match mode.to_str() {
                Some("close") => true,
                Some("open") => false,
                _ => return Err("road action must be close or open".into()),
            };
            let path = Path::new(file);
            let (mut world, mut link) = open(path, layout)?;
            let result = link
                .edit_bound_road_closures(
                    &mut world,
                    &[RoadClosureEdit {
                        endpoints: (a, b),
                        closed,
                    }],
                )
                .map_err(fail)?;
            if result.changed {
                link.save_file(&world, path).map_err(fail)?;
            }
            emit(
                &world,
                &link,
                Effects {
                    replanned: Some(result.replanned),
                    ..Effects::default()
                },
                layout,
            )
        }
        _ => Err(HELP.into()),
    }
}
