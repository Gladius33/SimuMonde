//! Base-layout fixture, with no East geography, wages, retail or freight.
use super::{CENTRAL, START, post_retail, travel};
use simumonde_agents::{
    decision::Activity,
    food_queue::{
        FoodMarket, WholesaleSupplier,
        regional_supply::{
            PairedFarmProduction, PairedMarketFile, PairedMarketPhase, PairedMarketPolicy,
            PairedMarketSnapshot,
        },
    },
    mobility::{
        MobilityWorld,
        geography::{HistoricalDispatchError, HistoricalLayout},
    },
    road::RoadNetwork,
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
        payroll_checkpoint::PayrollCheckpoint,
    },
};
use std::path::Path;

const BASE: HistoricalLayout = HistoricalLayout::Base;
const ORIGIN: [f32; 2] = [700.0, 0.0];
pub(super) const HEADER: &str = "layout\tstage\tservice_tick\tperiod\tfreight_nodes\tproduced\tfarm_stock\tfarm_cash\tcentral_stock\tcentral_cash\twallet_total\tcentral_sales\tblocked_periods";

pub(super) fn run(path: &Path) -> Result<(), String> {
    let mut world = BASE
        .create_world(1, 1)
        .map_err(|error| format!("Base layout: {error:?}"))?;
    setup_traveler(&mut world)?;
    show_central_route("base-open", &mut world)?;
    let mut owner = PairedMarketFile::create(path, starter()?)
        .map_err(|error| format!("cannot create fresh Base checkpoint: {error:?}"))?;
    owner
        .attach_customers(0, START as f64, &[90])
        .map_err(|error| format!("attach Base customers: {error:?}"))?;
    owner
        .attach_farm_production(PairedFarmProduction {
            total_produced: 0,
            yield_multiplier: 2.0,
        })
        .map_err(|error| format!("attach Base producer: {error:?}"))?;

    println!("{HEADER}");
    row("base-open", &owner)?;
    travel::edit(&mut world, 1, 6, true)?;
    show_central_route("base-detour", &mut world)?;
    world
        .step(0.0, 8.0)
        .map_err(|error| format!("Base detour observation: {error:?}"))?;
    post_retail(&mut owner, &world)?;
    row("base-detour", &owner)?;

    travel::edit(&mut world, 1, 10, true)?;
    if !matches!(
        BASE.dispatch_to_place(&mut world, 1, CENTRAL),
        Err(HistoricalDispatchError::Unreachable)
    ) {
        return Err("isolated Base trip was not refused".into());
    }
    eprintln!("dispatch-refused\tbase-isolated");
    travel::advance_to(&mut world, START + 300)?;
    if position(&world) != ORIGIN {
        return Err("isolated Base resident moved".into());
    }
    post_retail(&mut owner, &world)?;
    let blocked = owner
        .advance(START + 300)
        .map_err(|error| format!("Base isolated freight: {error:?}"))?
        .ok_or("missing Base harvest frontier")?;
    if blocked.procurement.map(|shipment| shipment.quantity) != [0, 0] {
        return Err("isolated Base posting moved freight".into());
    }
    row("base-isolated", &owner)?;
    owner
        .attach_historical_travel(&world, BASE)
        .map_err(|error| format!("bind Base travel: {error:?}"))?;
    drop(owner);

    let mut owner = PairedMarketFile::open(path)
        .map_err(|error| format!("reopen Base checkpoint: {error:?}"))?;
    let mut world = owner
        .resume_historical_travel(BASE)
        .map_err(|error| format!("restore Base travel: {error:?}"))?;
    travel::edit(&mut world, 1, 10, false)?;
    show_central_route("base-reopened", &mut world)?;
    travel::advance_to(&mut world, START + 600)?;
    post_retail(&mut owner, &world)?;
    let freight = owner
        .advance(START + 600)
        .map_err(|error| format!("Base reopened freight: {error:?}"))?
        .ok_or("missing Base reopened frontier")?;
    if freight.procurement.map(|shipment| shipment.quantity) != [4, 0] || freight.wages != [0, 0] {
        return Err("Base reopened posting did not stay confined to Centre".into());
    }
    row("base-reopened", &owner)?;

    // Pause only after observed movement, retaining the actual detour cursor.
    // Economic periods stay current so resume-joint never invents catch-up.
    for _ in 0..128 {
        world
            .step(0.5, 8.0)
            .map_err(|error| format!("Base physical step: {error:?}"))?;
        post_retail(&mut owner, &world)?;
        owner
            .advance(world.time().floor() as u64)
            .map_err(|error| format!("Base due posting: {error:?}"))?;
        let residents = world.mobility().population();
        let cursor = residents.route_cursor()[0];
        let count = residents.route_count()[0];
        if position(&world) != ORIGIN && cursor > 0 && cursor < count && count != u8::MAX {
            let at = owner
                .historical_travel_frontier()
                .map_err(|error| format!("Base pause frontier: {error:?}"))?;
            owner
                .pause_historical_travel(at)
                .map_err(|error| format!("pause Base travel: {error:?}"))?;
            return row("base-paused", &owner);
        }
    }
    Err("no in-flight Base route available to pause".into())
}

pub(super) fn row(label: &str, owner: &PairedMarketFile) -> Result<(), String> {
    let snapshot = owner.snapshot();
    let mut roads = RoadNetwork::default();
    roads
        .restore_closures(&snapshot.closures)
        .map_err(|error| format!("Base closures: {error:?}"))?;
    let path = roads
        .path(10, 6)
        .map_err(|error| format!("Base freight route: {error:?}"))?;
    let nodes = if path.is_empty() {
        "-".into()
    } else {
        path.iter().map(u8::to_string).collect::<Vec<_>>().join(",")
    };
    let market = snapshot.markets[0];
    println!(
        "Base\t{label}\t{}\t{}\t{nodes}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        owner.customers().map_or(0, |service| service.tick()),
        snapshot.phase.last_period,
        owner
            .farm_production()
            .map_or(0, |farm| farm.total_produced),
        snapshot.farm.stock,
        snapshot.farm.cash,
        market.stock,
        market.cash,
        snapshot
            .payroll
            .wallets
            .iter()
            .map(|&wallet| u64::from(wallet))
            .sum::<u64>(),
        market.sales,
        snapshot.phase.blocked_periods,
    );
    Ok(())
}

fn starter() -> Result<PairedMarketSnapshot, String> {
    let markets = [6, 0].map(|cash| FoodMarket {
        cash,
        stock: 0,
        price: 4,
        ledger_seq: 0,
        sales: 0,
    });
    let claims = ClaimIndex::new(1).map_err(|error| format!("Base claims: {error:?}"))?;
    // The pair codec's second slot is an inert zero sentinel, not a Base
    // building, employer, additional ledger or simulation participant.
    let accounts = std::array::from_fn::<_, 2, _>(|slot| PayrollSettlement {
        firm: [Firm::Market, Firm::EastMarket][slot],
        liquidating: false,
        account: ArrearsAccount {
            cash: markets[slot].cash,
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
            east_open: false,
        },
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { cash: 0, stock: 0 },
        markets,
        payroll: PayrollCheckpoint::capture(&claims, &accounts, &[20])
            .map_err(|error| format!("Base account capture: {error:?}"))?,
        assignments: vec![None],
    })
}

fn setup_traveler(world: &mut MobilityWorld) -> Result<(), String> {
    let mut start = world.household_visit_checkpoint();
    let row = &mut start.navigation.agents[0];
    row.position = ORIGIN;
    row.goal = ORIGIN;
    row.moving = false;
    row.route_count = 0;
    row.route_cursor = 0;
    row.route_nodes.fill(0);
    start.visits[0].activity = Activity::Food as u8;
    world
        .restore_household_visit_checkpoint(&start)
        .map_err(|error| format!("Base origin: {error:?}"))
}

fn position(world: &MobilityWorld) -> [f32; 2] {
    let residents = world.mobility().population();
    [residents.x()[0], residents.y()[0]]
}

fn show_central_route(label: &str, world: &mut MobilityWorld) -> Result<(), String> {
    let route = BASE
        .dispatch_to_place(world, 1, CENTRAL)
        .map_err(|error| format!("Base central dispatch: {error:?}"))?;
    travel::show_route(label, route)
}
