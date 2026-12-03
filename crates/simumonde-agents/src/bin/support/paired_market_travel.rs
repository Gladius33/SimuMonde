//! Native physical-drive walkthrough. Only the initial synthetic origins are seeded.
use super::{CENTRAL, EAST, HEADER, MAP, START, post_retail, row};
use simumonde_agents::{
    decision::Activity,
    food_queue::{
        FoodMarket, WholesaleSupplier,
        regional_supply::{
            PairedFarmProduction, PairedMarketFile, PairedMarketPhase, PairedMarketPolicy,
            PairedMarketSnapshot,
        },
    },
    mobility::{MobilityWorld, geography::HistoricalDispatchError},
    road::{RoadNetwork, RoadRoute},
    wage::{
        ArrearsAccount, Firm,
        claim_index::{ClaimIndex, PayrollSettlement},
        payroll_checkpoint::PayrollCheckpoint,
    },
};
use std::path::Path;

const SPEED: f64 = 8.0;
const MAX_MOVEMENT_STEPS: u32 = 24_000;
const SERVICE_INTERVAL: u32 = 64;
const ORIGINS: [[f32; 2]; 2] = [[690.0, 0.0], [700.0, 0.0]];

pub(super) fn run(
    path: &Path,
    restart: bool,
    joined: bool,
    pause_in_transit: bool,
) -> Result<(), String> {
    let mut world = MAP
        .create_world(2, 1)
        .map_err(|error| format!("travel layout: {error:?}"))?;
    set_starting_origins(&mut world)?;
    show_route("central-open", dispatch(&mut world, 1, CENTRAL)?)?;
    show_route("east-open", dispatch(&mut world, 2, EAST)?)?;
    edit(&mut world, 1, 2, true)?;
    show_route("east-detour", dispatch(&mut world, 2, EAST)?)?;
    edit(&mut world, 1, 10, true)?;
    if !matches!(
        MAP.dispatch_to_place(&mut world, 2, EAST),
        Err(HistoricalDispatchError::Unreachable)
    ) {
        return Err("isolated East dispatch did not refuse".into());
    }
    eprintln!("dispatch-refused\teast-isolated");

    let mut owner = PairedMarketFile::create(path, starter()?)
        .map_err(|error| format!("cannot create fresh travel checkpoint: {error:?}"))?;
    owner
        .attach_customers(0, START as f64, &[90; 2])
        .map_err(|error| format!("attach travelers: {error:?}"))?;
    owner
        .attach_farm_production(PairedFarmProduction {
            total_produced: 0,
            yield_multiplier: 2.0,
        })
        .map_err(|error| format!("attach harvest: {error:?}"))?;
    println!("{HEADER}");
    row("departure", &owner)?;

    advance_to(&mut world, START + 300)?;
    if positions(&world) != ORIGINS {
        return Err("isolated travelers did not remain at their origins".into());
    }
    post_retail(&mut owner, &world)?;
    let blocked = owner
        .advance(START + 300)
        .map_err(|error| format!("isolated paired freight: {error:?}"))?
        .ok_or("missing blocked harvest frontier")?;
    if !blocked.freight_route.is_empty()
        || blocked.procurement.iter().any(|entry| entry.quantity != 0)
    {
        return Err("isolated posting delivered stock".into());
    }
    row("isolated-harvest", &owner)?;
    if joined {
        owner
            .attach_historical_travel(&world, MAP)
            .map_err(|error| format!("bind aligned native travel: {error:?}"))?;
    }
    if restart {
        // Only the economic owner is reopened. Navigation remains live and
        // is not reconstructed, repositioned or reset from the saved money.
        drop(owner);
        owner = PairedMarketFile::open(path)
            .map_err(|error| format!("reopen travel checkpoint: {error:?}"))?;
        if joined {
            world = owner
                .resume_historical_travel(MAP)
                .map_err(|error| format!("restore fresh paired travel: {error:?}"))?;
            row("resumed-joint", &owner)?;
        } else {
            row("resumed-economy", &owner)?;
        }
    }

    edit(&mut world, 1, 10, false)?;
    show_route("central-reopened", dispatch(&mut world, 1, CENTRAL)?)?;
    show_route("east-reopened-detour", dispatch(&mut world, 2, EAST)?)?;
    advance_to(&mut world, START + 600)?;
    post_retail(&mut owner, &world)?;
    let freight = owner
        .advance(START + 600)
        .map_err(|error| format!("reopened paired freight: {error:?}"))?
        .ok_or("missing reopened harvest frontier")?;
    if freight.freight_route.is_empty() || freight.procurement.map(|entry| entry.quantity) != [2, 2]
    {
        return Err("reopened freight did not supply both real outlets".into());
    }
    row("reopened-freight", &owner)?;
    if pause_in_transit {
        return pause_in_flight(&mut owner, &mut world);
    }

    // No hypothetical arrival booleans. Service observes the actual movement
    // frontier at deterministic sample boundaries. This walkthrough commits
    // the two supplier periods above, not every intervening World event.
    let mut restarted_in_motion = false;
    for step in 1..=MAX_MOVEMENT_STEPS {
        world
            .step(0.5, SPEED)
            .map_err(|error| format!("travel step: {error:?}"))?;
        if step % SERVICE_INTERVAL != 0 {
            continue;
        }
        let posting = owner
            .synchronize_historical_market_frame(&world)
            .map_err(|error| format!("post traveled arrival: {error:?}"))?
            .ok_or("movement unexpectedly paused")?;
        if !posting.central_served.is_empty() {
            show_arrival("central", &world, &posting.central_served);
            row("central-arrival", &owner)?;
        }
        if !posting.east_served.is_empty() {
            show_arrival("east", &world, &posting.east_served);
            row("east-arrival", &owner)?;
        }
        if joined
            && restart
            && !restarted_in_motion
            && positions(&world) != ORIGINS
            && world
                .mobility()
                .population()
                .route_cursor()
                .iter()
                .zip(world.mobility().population().route_count())
                .any(|(&cursor, &count)| cursor > 0 && cursor < count && count != u8::MAX)
        {
            let navigation = world.navigation_checkpoint();
            drop(owner);
            owner = PairedMarketFile::open(path)
                .map_err(|error| format!("reopen in-transit owner: {error:?}"))?;
            world = owner
                .resume_historical_travel(MAP)
                .map_err(|error| format!("restore fresh in-transit world: {error:?}"))?;
            let resumed = world.navigation_checkpoint();
            if resumed.tick != navigation.tick
                || resumed.time.to_bits() != navigation.time.to_bits()
                || resumed.agents != navigation.agents
                || resumed.infrastructure.0 != navigation.infrastructure.0
            {
                return Err("combined restart changed the actual in-flight route".into());
            }
            row("resumed-in-transit", &owner)?;
            restarted_in_motion = true;
        }
        let state = owner.snapshot();
        if state.markets.map(|market| market.sales) == [1, 1] {
            if joined && restart && !restarted_in_motion {
                return Err("no genuinely in-flight restart point was observed".into());
            }
            let money = state.farm.cash
                + state.markets.iter().map(|m| m.cash).sum::<u64>()
                + state
                    .payroll
                    .wallets
                    .iter()
                    .map(|&w| u64::from(w))
                    .sum::<u64>();
            if money != 52 || state.payroll.wallets != [16, 16] {
                return Err("traveled sales do not conserve simulated cash".into());
            }
            return row("arrivals-complete", &owner);
        }
    }
    Err(format!(
        "both journeys did not finish in {MAX_MOVEMENT_STEPS} native steps"
    ))
}

fn starter() -> Result<PairedMarketSnapshot, String> {
    let markets = [2, 10].map(|cash| FoodMarket {
        cash,
        stock: 0,
        price: 4,
        ledger_seq: 0,
        sales: 0,
    });
    let claims = ClaimIndex::new(2).map_err(|error| format!("travel claims: {error:?}"))?;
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
            east_open: true,
        },
        closures: RoadNetwork::default().closure_checkpoint(),
        farm: WholesaleSupplier { cash: 0, stock: 0 },
        markets,
        payroll: PayrollCheckpoint::capture(&claims, &accounts, &[20; 2])
            .map_err(|error| format!("travel payroll: {error:?}"))?,
        assignments: vec![None; 2],
    })
}

fn set_starting_origins(world: &mut MobilityWorld) -> Result<(), String> {
    let mut start = world.household_visit_checkpoint();
    for (slot, position) in ORIGINS.into_iter().enumerate() {
        let row = &mut start.navigation.agents[slot];
        row.position = position;
        row.goal = position;
        row.moving = false;
        row.route_count = 0;
        row.route_cursor = 0;
        row.route_nodes.fill(0);
        start.visits[slot].activity = Activity::Food as u8;
    }
    world
        .restore_household_visit_checkpoint(&start)
        .map_err(|error| format!("synthetic origins: {error:?}"))
}

fn positions(world: &MobilityWorld) -> [[f32; 2]; 2] {
    let population = world.mobility().population();
    std::array::from_fn(|i| [population.x()[i], population.y()[i]])
}

pub(super) fn edit(world: &mut MobilityWorld, a: u8, b: u8, closed: bool) -> Result<(), String> {
    world
        .set_road_closed(a, b, closed)
        .map_err(|error| format!("physical road edit: {error:?}"))?;
    Ok(())
}

fn dispatch(world: &mut MobilityWorld, resident: u32, market: &str) -> Result<RoadRoute, String> {
    MAP.dispatch_to_place(world, resident, market)
        .map_err(|error| format!("physical dispatch: {error:?}"))
}

pub(super) fn show_route(label: &str, route: RoadRoute) -> Result<(), String> {
    let nodes = route
        .nodes
        .get(..usize::from(route.count))
        .ok_or("non-route returned by dispatch")?;
    eprintln!(
        "route\t{label}\t{}",
        nodes
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",")
    );
    Ok(())
}

pub(super) fn advance_to(world: &mut MobilityWorld, time: u64) -> Result<(), String> {
    for _ in 0..8 {
        let remaining = time as f64 - world.time();
        if remaining <= 1e-8 {
            break;
        }
        world
            .step((remaining / (SPEED * 12.0)).min(0.5), SPEED)
            .map_err(|error| format!("advance travel frontier: {error:?}"))?;
    }
    if (time as f64 - world.time()).abs() > 1e-8 {
        return Err("movement clock did not reach the freight frontier".into());
    }
    Ok(())
}

fn show_arrival(label: &str, world: &MobilityWorld, served: &[usize]) {
    let population = world.mobility().population();
    for &slot in served {
        eprintln!(
            "arrival\t{label}\t{}\t{}\t{}\t{}",
            population.x()[slot],
            population.y()[slot],
            population.route_cursor()[slot],
            population.route_count()[slot],
        );
    }
}

fn pause_in_flight(owner: &mut PairedMarketFile, world: &mut MobilityWorld) -> Result<(), String> {
    for _ in 0..128 {
        world
            .step(0.5, SPEED)
            .map_err(|error| format!("pause fixture step: {error:?}"))?;
        post_retail(owner, world)?;
        owner
            .advance(world.time().floor() as u64)
            .map_err(|error| format!("pause fixture freight: {error:?}"))?;
        if positions(world) != ORIGINS
            && world
                .mobility()
                .population()
                .route_cursor()
                .iter()
                .zip(world.mobility().population().route_count())
                .any(|(&cursor, &count)| cursor > 0 && cursor < count && count != u8::MAX)
        {
            if owner
                .snapshot()
                .markets
                .iter()
                .any(|market| market.sales != 0)
            {
                return Err("pause fixture has already sold food".into());
            }
            let point = owner
                .historical_travel_frontier()
                .map_err(|error| format!("pause fixture frontier: {error:?}"))?;
            owner
                .pause_historical_travel(point)
                .map_err(|error| format!("publish paused travel: {error:?}"))?;
            return row("paused-in-transit", owner);
        }
    }
    Err("no genuinely in-flight pause point was observed".into())
}
