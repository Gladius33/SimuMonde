use super::{
    east::publish_new,
    importer::{number, read, stdin_bytes},
    regional,
};
use simumonde_agents::{
    MAX_AGENTS, ROUTE_CAP,
    admission::Request,
    food_queue::{FoodAid, FoodQueue},
    mobility::{
        HOUSEHOLD_MARKET_CHECKPOINT_VERSION, HouseholdFoodService, HouseholdMarketCheckpoint,
        HouseholdMarketRow, HouseholdVisitRow, MobilityWorld, RegionalHouseholdLink, Weather,
    },
    occupancy::Rectangle,
    road::{ROAD_EDGES, ROAD_NODES, RoadNetwork},
};
use std::ffi::OsString;
use std::path::Path;

const LEGACY_MAGIC: &[u8; 8] = b"SMEV3T01";
const ADMISSION_MAGIC: &[u8; 8] = b"SMEV3T02";
const FOOD_WAIT_MAGIC: &[u8; 8] = b"SMEV3T03";
const FRACTIONAL_TIME_MAGIC: &[u8; 8] = b"SMEV3T04";
const RATE_MAGIC: &[u8; 8] = b"SMEV3T05";
const CLOSED_MAGIC: &[u8; 8] = b"SMEV3T06";
const MAX_JOINED_TIME: f64 = 9_007_199_254_740_991.0 / 8.0;
const FIXED: usize = RATE_MAGIC.len() + 4 + 8 + 8 + 4 + 2 * 8 + 2 + 2 * 8 + 8 + 3 * 4;
const WAIT_ROW: usize = 4 + 2 * 8;
const FOOD_WAIT_ROW: usize = 4 + 8;
const ROW: usize = 4 + 9 * 4 + 2 * 8 + 9 + ROUTE_CAP;
const MAX: usize = FIXED + regional::MAX + MAX_AGENTS * (ROW + 1 + WAIT_ROW + FOOD_WAIT_ROW);
const CENTRAL: Rectangle = Rectangle {
    x: 830.0,
    y: 850.0,
    width: 190.0,
    height: 120.0,
};
const CENTRAL_CAPACITY: u32 = 5700; // measured from unmodified v0.4.126 place catalogue

pub(super) fn check(args: &[OsString]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() != 1 {
        return Err("diagnostic never takes a destination".into());
    }
    let bytes = stdin_bytes(MAX)?;
    let (town, link) = import(&bytes)?;
    link.validate_file_payload(&town)
        .map_err(|error| format!("native checkpoint payload rejected: {error:?}"))?;
    println!("SMEV3-CHECK-JOINED-01");
    Ok(())
}

pub(super) fn run(args: &[OsString]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() != 2 {
        return Err("use --seed-regional-town via the legacy JSON frontend".into());
    }
    let bytes = stdin_bytes(MAX)?;
    let (town, link) = import(&bytes)?;
    publish_new(Path::new(&args[1]), |path| {
        link.save_file(&town, path).map_err(|e| format!("{e:?}"))
    })?;
    println!(
        concat!(
            "{{\"scope\":\"native-regional-town\",\"action\":\"seed-fresh-local\",",
            "\"central_building\":0,\"central_capacity\":{},\"population\":{},",
            "\"tick\":{},\"time\":{},\"treasury\":{}}}"
        ),
        town.mobility()
            .occupancy()
            .building_load(0)
            .expect("bound Central building")
            .capacity,
        town.mobility().population().count(),
        town.tick(),
        town.time(),
        link.economy().public.treasury
    );
    Ok(())
}

fn import(frame: &[u8]) -> Result<(MobilityWorld, RegionalHouseholdLink), String> {
    let bad = "invalid or unsupported native joined legacy slice";
    let (mut bytes, version) = if let Some(new) = frame.strip_prefix(CLOSED_MAGIC) {
        (new, 6)
    } else if let Some(old) = frame.strip_prefix(RATE_MAGIC) {
        (old, 5)
    } else if let Some(old) = frame.strip_prefix(FRACTIONAL_TIME_MAGIC) {
        (old, 4)
    } else if let Some(old) = frame.strip_prefix(FOOD_WAIT_MAGIC) {
        (old, 3)
    } else if let Some(old) = frame.strip_prefix(ADMISSION_MAGIC) {
        (old, 2)
    } else {
        (frame.strip_prefix(LEGACY_MAGIC).ok_or(bad)?, 1)
    };
    let length = usize::try_from(u32::from_le_bytes(read(&mut bytes)?)).map_err(|_| bad)?;
    if length > regional::MAX {
        return Err(bad.into());
    }
    let (regional_bytes, mut rows) = bytes.split_at_checked(length).ok_or(bad)?;
    let economy = regional::import(regional_bytes)?;
    let state = economy.checkpoint();
    let count = state.market.state.wallets.len();
    let time = if version >= 4 {
        let time = f64::from_le_bytes(read(&mut rows)?);
        if version == 4 && time.fract() == 0.0 {
            return Err(bad.into());
        }
        time
    } else {
        number(&mut rows)? as f64
    };
    if !(0.0..=MAX_JOINED_TIME).contains(&time) {
        return Err(bad.into());
    }
    let tick = number(&mut rows)?;
    let rng = u32::from_le_bytes(read(&mut rows)?);
    let observer = [
        f64::from_le_bytes(read(&mut rows)?),
        f64::from_le_bytes(read(&mut rows)?),
    ];
    let [weather, paused] = read::<2>(&mut rows)?;
    let weather = [Weather::Clear, Weather::Cloudy, Weather::Rain]
        .get(usize::from(weather))
        .copied()
        .ok_or(bad)?;
    let [food_spent, household_transfers] = [number(&mut rows)?, number(&mut rows)?];
    let playback_rate = if version >= 5 {
        let rate = f64::from_le_bytes(read(&mut rows)?);
        if !(0.25..=8.0).contains(&rate) || (version == 5 && rate == 1.0) {
            return Err("invalid legacy playback rate".into());
        }
        rate
    } else {
        1.0
    };
    let (capacity, waiting) = if version >= 2 {
        let capacity = u32::from_le_bytes(read(&mut rows)?);
        let waiting = usize::try_from(u32::from_le_bytes(read(&mut rows)?)).map_err(|_| bad)?;
        (capacity, waiting)
    } else {
        (0, 0)
    };
    let food_waiting = if version >= 3 {
        usize::try_from(u32::from_le_bytes(read(&mut rows)?)).map_err(|_| bad)?
    } else {
        0
    };
    let closed = version >= 6;
    if closed && (capacity != 0 || waiting != 0 || food_waiting != 0) {
        return Err("invalid closed Central capacity or queue in legacy import".into());
    }
    let bonds = count.div_ceil(2);
    if waiting > count
        || food_waiting > count
        || rows.len() != bonds + count * ROW + waiting * WAIT_ROW + food_waiting * FOOD_WAIT_ROW
        || paused > 1
        || rng == 0
    {
        return Err(bad.into());
    }
    let (household_bonds, mut rows) = rows.split_at(bonds);
    let mut roads = RoadNetwork::default();
    roads
        .restore_closures(&state.supply.closures)
        .map_err(|_| bad)?;
    let mut town = MobilityWorld::new(
        count,
        rng,
        RoadNetwork::default(),
        &[(CENTRAL, CENTRAL_CAPACITY)],
    )
    .map_err(|e| format!("cannot construct known Central layout: {e:?}"))?;
    let mut visits = town.household_visit_checkpoint();
    visits.captured_tick = tick;
    visits.captured_time = time;
    visits.weather = weather;
    visits.decision_rng = rng;
    visits.household_bonds.copy_from_slice(household_bonds);
    visits.navigation.time = time;
    visits.navigation.tick = tick;
    visits.navigation.paused = paused != 0;
    visits.navigation.observer = observer;
    visits.navigation.infrastructure.0 = state.supply.closures;
    let mut residents = Vec::with_capacity(count);
    for slot in 0..count {
        let id = u32::from_le_bytes(read(&mut rows)?);
        let mut f32s = || -> Result<f32, &'static str> { Ok(f32::from_le_bytes(read(&mut rows)?)) };
        let position = [f32s()?, f32s()?];
        let goal = [f32s()?, f32s()?];
        let home = [f32s()?, f32s()?];
        let (hunger_remainder, energy_remainder, social_remainder) = (f32s()?, f32s()?, f32s()?);
        let last_update = f64::from_le_bytes(read(&mut rows)?);
        let next_decision = f64::from_le_bytes(read(&mut rows)?);
        let [
            job,
            health,
            energy,
            hunger,
            social,
            activity,
            moving,
            route_count,
            route_cursor,
        ] = read::<9>(&mut rows)?;
        let route_nodes = read::<ROUTE_CAP>(&mut rows)?;
        if moving > 1 {
            return Err("unsupported legacy movement flag".into());
        }
        let count = usize::from(route_count);
        let cursor = usize::from(route_cursor);
        // The native navigation restore checks individual indices, but a
        // valid index is not proof of a historical road leg. Verify the
        // original chain and only check closures on edges not yet passed.
        // Leave stale storage after route_count intact and never replan.
        if route_count != 255 {
            let path = route_nodes.get(..count).ok_or(bad)?;
            if cursor > count
                || path
                    .iter()
                    .any(|&node| usize::from(node) >= ROAD_NODES.len())
            {
                return Err("invalid legacy journey cursor or waypoint".into());
            }
            let mut seen = [false; ROAD_NODES.len()];
            for &node in path {
                if std::mem::replace(&mut seen[usize::from(node)], true) {
                    return Err("repeated legacy journey waypoint".into());
                }
            }
            for (index, edge) in path.windows(2).enumerate() {
                let [a, b] = [edge[0].min(edge[1]), edge[0].max(edge[1])];
                if !ROAD_EDGES.contains(&(a, b))
                    || (index + 1 >= cursor
                        && visits
                            .navigation
                            .infrastructure
                            .0
                            .closed_edges
                            .contains(&(a, b)))
                {
                    return Err("unsupported legacy journey road leg".into());
                }
            }
            let from = position.map(f64::from);
            let destination = goal.map(f64::from);
            if cursor < count {
                // With any road closure, both engines use the exact
                // junction coordinates (no stable lane offset).
                let next = ROAD_NODES[usize::from(path[cursor])];
                if roads.blocked_leg(from, next) {
                    return Err("legacy journey approach crosses a closed road".into());
                }
                let final_waypoint = ROAD_NODES[usize::from(path[count - 1])];
                if roads.blocked_leg(final_waypoint, destination) {
                    return Err("legacy journey exit crosses a closed road".into());
                }
            } else {
                let dx = destination[0] - from[0];
                let dy = destination[1] - from[1];
                // The archived closure operation leaves a direct leg at
                // most two metres long alone. Do not reinterpret a completed
                // waypoint's old egress as if it were still to be travelled.
                if dx * dx + dy * dy > 4.0 && roads.blocked_leg(from, destination) {
                    return Err("legacy journey final leg crosses a closed road".into());
                }
            }
        }
        let nav = &mut visits.navigation.agents[slot];
        nav.id = id;
        nav.position = position;
        nav.goal = goal;
        nav.last_update = last_update;
        nav.moving = moving != 0;
        nav.route_count = route_count;
        nav.route_cursor = route_cursor;
        nav.route_nodes = route_nodes;
        visits.visits[slot] = HouseholdVisitRow {
            id,
            home,
            social,
            social_remainder,
            next_decision,
            activity,
        };
        residents.push(HouseholdMarketRow {
            id,
            wallet: state.market.state.wallets[slot],
            hunger,
            energy,
            health,
            job,
            hunger_remainder,
            energy_remainder,
        });
    }
    if closed || (capacity != 0 && capacity != CENTRAL_CAPACITY) {
        visits
            .navigation
            .infrastructure
            .1
            .capacity_overrides
            .push((0, capacity));
    }
    let mut requests = Vec::with_capacity(waiting);
    for _ in 0..waiting {
        requests.push(Request {
            id: u32::from_le_bytes(read(&mut rows)?),
            first: f64::from_le_bytes(read(&mut rows)?),
            last: f64::from_le_bytes(read(&mut rows)?),
        });
    }
    // Source order is authoritative, even when IDs or first-arrival
    // timestamps are not numerically sorted. Native restore checks bounds
    // and uniqueness and rebuilds occupied capacity from real positions.
    if !requests.is_empty() {
        visits
            .navigation
            .infrastructure
            .1
            .queues
            .push((0, requests));
    }
    let mut food_requests = Vec::with_capacity(food_waiting);
    for _ in 0..food_waiting {
        let slot = usize::try_from(u32::from_le_bytes(read(&mut rows)?)).map_err(|_| bad)?;
        let time = f64::from_le_bytes(read(&mut rows)?);
        food_requests.push((slot, time));
    }
    let market = state.market.state.market;
    let aid = FoodAid {
        treasury: state.public.treasury,
        spent: food_spent,
        household_transfers,
    };
    let saved = HouseholdMarketCheckpoint {
        version: HOUSEHOLD_MARKET_CHECKPOINT_VERSION,
        building: 0,
        visits,
        residents,
        waiting: Vec::new(),
        market,
        aid,
    };
    // These are temporary GDP-free views for the existing verified resident
    // restore. The finished link owns the only spendable market/treasury.
    let mut market_view = market;
    let mut aid_view = aid;
    let mut queue_view = FoodQueue::default();
    town.restore_legacy_central_released_roster(
        HouseholdFoodService {
            building: 0,
            queue: &mut queue_view,
            market: &mut market_view,
            aid: &mut aid_view,
        },
        &saved,
    )
    .map_err(|e| format!("legacy resident projection rejected: {e:?}"))?;
    let ids = town.mobility().population().agent_ids();
    let mut link =
        RegionalHouseholdLink::bind(&town, economy, ids, 0, food_spent, household_transfers)
            .map_err(|e| format!("regional and resident projections disagree: {e:?}"))?;
    link.set_playback_rate(playback_rate)
        .map_err(|e| format!("legacy playback rate rejected: {e:?}"))?;
    link.restore_historical_central_food_wait(&town, &food_requests)
        .map_err(|e| format!("legacy Central food wait rejected: {e:?}"))?;
    Ok((town, link))
}
