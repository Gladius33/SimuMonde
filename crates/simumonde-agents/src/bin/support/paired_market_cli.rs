use simumonde_agents::{
    decision::Activity,
    food_queue::{
        FoodMarket, WholesaleSupplier,
        regional_supply::{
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
use std::path::Path;

#[path = "paired_market_base.rs"]
mod base;
#[path = "paired_market_east_work.rs"]
mod east_work;
#[path = "paired_market_fifo.rs"]
mod fifo;
#[path = "paired_market_travel.rs"]
mod travel;

const START: u64 = 28_800;
const MAP: HistoricalLayout = HistoricalLayout::EastMarket;
const CENTRAL: &str = "market";
const EAST: &str = "market-east";
const USAGE: &str = "Usage: simumonde-paired-market demo <file> [--uninterrupted]\n       simumonde-paired-market travel <file> [--uninterrupted]\n       simumonde-paired-market travel-joint <file> [--uninterrupted|--pause-in-transit]\n       simumonde-paired-market travel-base <file>\n       simumonde-paired-market travel-fifo <file>\n       simumonde-paired-market east-work-status <file>\n       simumonde-paired-market close-east-work <file> <period> <observed> <revision>\n       simumonde-paired-market settle-closed-east <file> <period> <observed> <revision>\n       simumonde-paired-market joint-status <file>\n       simumonde-paired-market recovery-check <committed> <staging>\n       simumonde-paired-market resume-joint <source> <new-file> <tick> <revision> <steps> [--unpause]\n       simumonde-paired-market inspect <file>";
const HEADER: &str = "stage\tservice_tick\tperiod\tcentral_open\tfreight_connected\tcentral_cash\tcentral_stock\teast_cash\teast_stock\tfarm_cash\tfarm_stock\twallet_total\twaiting\tcentral_sales\teast_sales\tbooked_debt";

pub fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [help] if help == "--help" || help == "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        [command, file] if command == "demo" => demo(Path::new(file), true),
        [command, file, flag] if command == "demo" && flag == "--uninterrupted" => {
            demo(Path::new(file), false)
        }
        [command, file] if command == "travel" => travel::run(Path::new(file), true, false, false),
        [command, file, flag] if command == "travel" && flag == "--uninterrupted" => {
            travel::run(Path::new(file), false, false, false)
        }
        [command, file] if command == "travel-joint" => {
            travel::run(Path::new(file), true, true, false)
        }
        [command, file, flag] if command == "travel-joint" && flag == "--uninterrupted" => {
            travel::run(Path::new(file), false, true, false)
        }
        [command, file, flag] if command == "travel-joint" && flag == "--pause-in-transit" => {
            travel::run(Path::new(file), false, true, true)
        }
        [command, file] if command == "east-work-status" => east_work::status(Path::new(file)),
        [command, file, period, observed, revision]
            if command == "close-east-work" || command == "settle-closed-east" =>
        {
            east_work::act(
                Path::new(file),
                period,
                observed,
                revision,
                command == "close-east-work",
            )
        }
        [command, file] if command == "travel-fifo" => fifo::run(Path::new(file)),
        [command, file] if command == "travel-base" => base::run(Path::new(file)),
        [command, committed, staging] if command == "recovery-check" => {
            recovery_check(Path::new(committed), Path::new(staging))
        }
        [command, file] if command == "joint-status" => {
            let model = PairedMarketFile::open(Path::new(file))
                .map_err(|error| format!("cannot open joined source: {error:?}"))?;
            joint_status(&model)
        }
        [command, source, target, tick, revision, steps] if command == "resume-joint" => {
            resume(source, target, tick, revision, steps, false)
        }
        [command, source, target, tick, revision, steps, flag]
            if command == "resume-joint" && flag == "--unpause" =>
        {
            resume(source, target, tick, revision, steps, true)
        }
        [command, file] if command == "inspect" => {
            let model = PairedMarketFile::open(Path::new(file))
                .map_err(|error| format!("cannot inspect paired checkpoint: {error:?}"))?;
            print_summary("inspect", &model)
        }
        _ => Err(USAGE.to_owned()),
    }
}

fn recovery_check(committed: &Path, staging: &Path) -> Result<(), String> {
    use simumonde_core::command_checkpoint::{RecoveryFile, inspect_recovery};
    fn envelope(file: RecoveryFile) -> &'static str {
        match file {
            RecoveryFile::Missing => "missing",
            RecoveryFile::NotRegularFile => "not-regular",
            RecoveryFile::Unreadable => "unreadable",
            RecoveryFile::InvalidEnvelope => "invalid-envelope",
            RecoveryFile::ValidEnvelope => "valid-envelope",
        }
    }
    let inspection = inspect_recovery(committed, staging)
        .map_err(|error| format!("cannot inspect the two checkpoint paths: {error:?}"))?;
    let status = match inspection.committed {
        RecoveryFile::ValidEnvelope => {
            if PairedMarketFile::open(committed).is_ok() {
                "valid-paired"
            } else {
                "invalid-paired-state"
            }
        }
        other => envelope(other),
    };
    println!("committed\t{status}");
    println!(
        "staging\t{}\tnot-authoritative",
        envelope(inspection.staging)
    );
    Ok(())
}

fn joint_status(owner: &PairedMarketFile) -> Result<(), String> {
    let point = owner
        .historical_travel_frontier()
        .map_err(|error| format!("no supported joined frontier: {error:?}"))?;
    println!(
        "{}\t{}\t{:016x}\t{}",
        if point.layout == HistoricalLayout::Base {
            "joint-base"
        } else {
            "joint"
        },
        point.tick,
        point.revision,
        if point.paused { "paused" } else { "running" },
    );
    Ok(())
}

fn resume(
    source: &std::ffi::OsStr,
    target: &std::ffi::OsStr,
    tick: &std::ffi::OsStr,
    revision: &std::ffi::OsStr,
    steps: &std::ffi::OsStr,
    unpause: bool,
) -> Result<(), String> {
    let tick = tick
        .to_str()
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or("expected decimal tick")?;
    let revision = revision
        .to_str()
        .filter(|value| value.len() == 16)
        .and_then(|value| u64::from_str_radix(value, 16).ok())
        .ok_or("expected 16-digit revision from joint-status")?;
    let steps = steps
        .to_str()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|value| (1..=256).contains(value))
        .ok_or("steps must be in 1..=256")?;
    let owner = PairedMarketFile::open(Path::new(source))
        .map_err(|error| format!("cannot open joined source: {error:?}"))?;
    let fork = owner
        .fork_historical_travel(tick, revision, steps, unpause, Path::new(target))
        .map_err(|error| format!("joined continuation not published: {error:?}"))?;
    print_summary("continued", &fork)?;
    joint_status(&fork)
}

fn print_summary(label: &str, owner: &PairedMarketFile) -> Result<(), String> {
    if owner
        .historical_travel_frontier()
        .is_ok_and(|frontier| frontier.layout == HistoricalLayout::Base)
    {
        println!("{}", base::HEADER);
        base::row(label, owner)
    } else {
        println!("{HEADER}");
        row(label, owner)
    }
}

fn starter() -> Result<PairedMarketSnapshot, String> {
    let markets = [2, 3].map(|price| FoodMarket {
        cash: 0,
        stock: 4,
        price,
        ledger_seq: 0,
        sales: 0,
    });
    let mut claims = ClaimIndex::new(4).map_err(|error| format!("claims: {error:?}"))?;
    claims
        .set(Firm::Market, 0, 2)
        .map_err(|error| format!("Centre payroll: {error:?}"))?;
    claims
        .set(Firm::EastMarket, 1, 3)
        .map_err(|error| format!("East payroll: {error:?}"))?;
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
    Ok(PairedMarketSnapshot {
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
        farm: WholesaleSupplier { cash: 0, stock: 8 },
        markets,
        payroll: PayrollCheckpoint::capture(&claims, &debtors, &[20; 4])
            .map_err(|error| format!("initial payroll: {error:?}"))?,
        assignments: vec![None; 4],
    })
}

fn demo(path: &Path, restart: bool) -> Result<(), String> {
    let mut world = MAP
        .create_world(4, 1)
        .map_err(|error| format!("layout: {error:?}"))?;
    let central = MAP
        .admission_index(CENTRAL)
        .ok_or("Central building absent")?;
    place_fixture(&mut world, [CENTRAL, CENTRAL, EAST, EAST])?;
    // The existing no-clobber constructor rejects any old destination,
    // even if its contents are not a valid simulation checkpoint.
    let mut owner = PairedMarketFile::create(path, starter()?)
        .map_err(|error| format!("cannot create fresh paired checkpoint: {error:?}"))?;
    owner
        .attach_customers(0, START as f64, &[90; 4])
        .map_err(|error| format!("attach customers: {error:?}"))?;
    println!("{HEADER}");

    step_world(&mut world, 0.0)?;
    post_retail(&mut owner, &world)?;
    row("queued", &owner)?;

    world
        .set_building_limit(central, 0)
        .map_err(|error| format!("close Centre: {error:?}"))?;
    world
        .set_road_closed(1, 10, true)
        .map_err(|error| format!("disconnect freight: {error:?}"))?;
    place_fixture(&mut world, [EAST; 4])?;
    // Preserve the archived rotating tie order at tick 5 without adding
    // extra economic frames or pretending to simulate the journey itself.
    for _ in 0..3 {
        step_world(&mut world, 0.0)?;
    }
    step_world(&mut world, 0.16)?;
    post_retail(&mut owner, &world)?;
    row("closed-handoff", &owner)?;
    if restart {
        drop(owner);
        owner = PairedMarketFile::open(path)
            .map_err(|error| format!("reopen paired checkpoint: {error:?}"))?;
        row("resumed", &owner)?;
    }

    world
        .reset_building_limit(central)
        .map_err(|error| format!("reopen Centre: {error:?}"))?;
    world
        .set_road_closed(1, 10, false)
        .map_err(|error| format!("reopen freight: {error:?}"))?;
    place_fixture(&mut world, [CENTRAL, EAST, CENTRAL, EAST])?;
    step_world(&mut world, 0.16)?;
    post_retail(&mut owner, &world)?;
    row("open-sales", &owner)?;

    // Advance the actual movement clock to the next booked economic
    // frontier. Only the scripted frames above have requested retail.
    let due = START + 300;
    for _ in 0..51 {
        let remain = due as f64 - world.time();
        if remain <= 1e-8 {
            break;
        }
        step_world(&mut world, remain.min(6.0))?;
    }
    if (world.time() - due as f64).abs() > 1e-8 {
        return Err("movement clock did not reach the booked frontier".into());
    }
    let posted = owner
        .advance(due)
        .map_err(|error| format!("post paired wages and freight: {error:?}"))?
        .ok_or("no booked paired economic period")?;
    if posted.period_end != due {
        return Err("wrong booked frontier".into());
    }
    row("payroll-freight", &owner)
}

fn step_world(world: &mut MobilityWorld, simulated_seconds: f64) -> Result<(), String> {
    world
        .step(simulated_seconds / 12.0, 1.0)
        .map_err(|error| format!("step movement: {error:?}"))?;
    Ok(())
}

fn place_fixture(world: &mut MobilityWorld, planned: [&str; 4]) -> Result<(), String> {
    // All coordinates derive from the real named catalogue. The demonstration
    // scripts arrivals through the validated native navigation snapshot;
    // it does not pretend to run the wider decision or trip planner.
    let mut nav = world.household_visit_checkpoint();
    for (i, id) in planned.into_iter().enumerate() {
        let lot = MAP
            .places()
            .iter()
            .find(|place| place.id == id)
            .ok_or("unknown market")?
            .rectangle;
        let point = [lot.x as f32 + 10.0, lot.y as f32 + 10.0];
        let agent = &mut nav.navigation.agents[i];
        agent.position = point;
        agent.goal = point;
        agent.moving = false;
        agent.route_count = 0;
        agent.route_cursor = 0;
        agent.route_nodes.fill(0);
        agent.last_update = nav.captured_time;
        nav.visits[i].activity = Activity::Food as u8;
    }
    world
        .restore_household_visit_checkpoint(&nav)
        .map_err(|error| format!("place resident fixtures: {error:?}"))
}

fn post_retail(owner: &mut PairedMarketFile, world: &MobilityWorld) -> Result<(), String> {
    owner
        .synchronize_historical_market_frame(world)
        .map_err(|error| format!("post authoritative retail: {error:?}"))?
        .ok_or("paused movement frame did not post retail")?;
    Ok(())
}

fn row(label: &str, owner: &PairedMarketFile) -> Result<(), String> {
    let state = owner.snapshot();
    let mut roads = RoadNetwork::default();
    roads
        .restore_closures(&state.closures)
        .map_err(|error| format!("inspect road closures: {error:?}"))?;
    let connected = !roads
        .path(10, 6)
        .map_err(|error| format!("inspect freight: {error:?}"))?
        .is_empty();
    let [central, east] = state.markets;
    let service = owner.customers();
    let offsets = [
        service.map_or(0, |service| service.tick()),
        state.phase.last_period,
        u64::from(state.policy.central_open),
        u64::from(connected),
        central.cash,
        central.stock,
        east.cash,
        east.stock,
        state.farm.cash,
        state.farm.stock,
        state.payroll.wallets.iter().map(|&v| u64::from(v)).sum(),
        service.map_or(0, |service| service.waiting().len() as u64),
        central.sales,
        east.sales,
        // Existing constraints permit wider aggregate debt than a u64.
        // Bound its display separately below rather than truncating.
    ];
    let debt: u128 = state
        .payroll
        .claims
        .iter()
        .map(|claim| u128::from(claim.due))
        .sum();
    let values = offsets.map(|value| value.to_string()).join("\t");
    println!("{label}\t{values}\t{debt}");
    Ok(())
}
