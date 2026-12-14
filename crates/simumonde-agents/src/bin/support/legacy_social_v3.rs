//! Typed input for an off-duty projection of a legacy v3 cut.
use simumonde_agents::{
    admission::Request,
    mobility::{
        HOUSEHOLD_PLAYBACK_VERSION, IndependentRestMeter, MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS,
        MobilityWorld, REST_ENERGY_VERSION, geography::HistoricalLayout,
    },
    road::{ROAD_EDGES, ROAD_NODES, RoadNetwork},
};
use std::io::{self, Read};

const MAX_INPUT: usize = 12 * 1024;
const MAX_TICK: u64 = (1 << 53) - 1;
const INVALID: &str = "Invalid off-duty v3 social projection";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Trip {
    Stationary,
    Partner,
    RoutedPartner,
    RoutedHomeEnergy,
    ClosedRoadHomeEnergy,
    BaseAdmissionHomeEnergy,
    BaseRoutedAdmissionHomeEnergy,
    BaseClosedAdmissionHomeEnergy,
    Home,
    HomeEnergy,
    MixedEnergy,
}

pub(super) fn read_social_cut() -> Result<MobilityWorld, String> {
    let mut raw = Vec::new();
    io::stdin()
        .lock()
        .take((MAX_INPUT + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|_| INVALID)?;
    if raw.len() > MAX_INPUT || !raw.is_ascii() || !raw.ends_with(b"\n") || raw.contains(&b'\r') {
        return Err(INVALID.into());
    }
    let input = std::str::from_utf8(&raw).map_err(|_| INVALID)?;
    let mut lines = input.lines();
    let first = lines.next().ok_or(INVALID)?;
    let (first_schema, saved_rate) =
        if let Some(raw) = first.strip_prefix("SM-SOCIAL-PLAYBACK-V1\t") {
            let rate = exact_range(raw, 0.25, 8.0)?;
            if rate == 8.0 {
                return Err(INVALID.into());
            }
            (lines.next().ok_or(INVALID)?, Some(rate))
        } else {
            (first, None)
        };
    let (schema, paused) = if first_schema == "SM-SOCIAL-PAUSED-V1" {
        (lines.next().ok_or(INVALID)?, true)
    } else {
        (first_schema, false)
    };
    let trip = match Some(schema) {
        Some("SM-SOCIAL-SEED-V03") => Trip::Stationary,
        Some("SM-SOCIAL-SEED-V03-DIRECT") => Trip::Partner,
        Some("SM-SOCIAL-SEED-V03-ROUTED-PARTNER") => Trip::RoutedPartner,
        Some("SM-SOCIAL-SEED-V03-ROUTED-HOME-ENERGY") => Trip::RoutedHomeEnergy,
        Some("SM-SOCIAL-SEED-V03-CLOSED-ROAD-HOME-ENERGY") => Trip::ClosedRoadHomeEnergy,
        Some("SM-SOCIAL-SEED-V03-BASE-HOME-ADMISSION") => Trip::BaseAdmissionHomeEnergy,
        Some("SM-SOCIAL-SEED-V03-BASE-ROUTED-HOME-ADMISSION") => {
            Trip::BaseRoutedAdmissionHomeEnergy
        }
        Some("SM-SOCIAL-SEED-V03-BASE-CLOSED-HOME-ADMISSION") => {
            Trip::BaseClosedAdmissionHomeEnergy
        }
        Some("SM-SOCIAL-SEED-V03-HOME") => Trip::Home,
        Some("SM-SOCIAL-SEED-V03-HOME-ENERGY") => Trip::HomeEnergy,
        Some("SM-SOCIAL-SEED-V03-MIXED-ENERGY") => Trip::MixedEnergy,
        _ => return Err(INVALID.into()),
    };
    let direct = trip != Trip::Stationary;
    let home = matches!(
        trip,
        Trip::Home
            | Trip::HomeEnergy
            | Trip::MixedEnergy
            | Trip::RoutedHomeEnergy
            | Trip::ClosedRoadHomeEnergy
            | Trip::BaseAdmissionHomeEnergy
            | Trip::BaseRoutedAdmissionHomeEnergy
            | Trip::BaseClosedAdmissionHomeEnergy
    );
    let partner = matches!(
        trip,
        Trip::Partner | Trip::RoutedPartner | Trip::MixedEnergy
    );
    let routed = matches!(
        trip,
        Trip::RoutedPartner
            | Trip::RoutedHomeEnergy
            | Trip::ClosedRoadHomeEnergy
            | Trip::BaseRoutedAdmissionHomeEnergy
            | Trip::BaseClosedAdmissionHomeEnergy
    );
    let mut rest = matches!(
        trip,
        Trip::HomeEnergy
            | Trip::MixedEnergy
            | Trip::RoutedHomeEnergy
            | Trip::ClosedRoadHomeEnergy
            | Trip::BaseAdmissionHomeEnergy
            | Trip::BaseRoutedAdmissionHomeEnergy
            | Trip::BaseClosedAdmissionHomeEnergy
    )
    .then(Vec::new);
    use super::legacy_social_seed::fields;
    let [seed, tick, time, observer_x, observer_y, weather, count] = fields(lines.next())?;
    let seed: u32 = seed.parse().ok().filter(|&v| v != 0).ok_or(INVALID)?;
    let tick: u64 = tick
        .parse()
        .ok()
        .filter(|&v| v <= MAX_TICK)
        .ok_or(INVALID)?;
    let time = exact_range(time, 28_800.0, MAX_TICK as f64)?;
    let observer = [
        exact_range(observer_x, 0.0, 2400.0)?,
        exact_range(observer_y, 0.0, 1600.0)?,
    ];
    let weather = weather.parse().map_err(|_| INVALID)?;
    let count: usize = count
        .parse()
        .ok()
        .filter(|v| (2..=MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS).contains(v))
        .ok_or(INVALID)?;
    let base_closed_admission = trip == Trip::BaseClosedAdmissionHomeEnergy;
    let base_routed_admission =
        trip == Trip::BaseRoutedAdmissionHomeEnergy || base_closed_admission;
    let closed = trip == Trip::ClosedRoadHomeEnergy || base_closed_admission;
    let base_admission = trip == Trip::BaseAdmissionHomeEnergy || base_routed_admission;
    let mut world = if base_admission {
        HistoricalLayout::Base.create_world(count, seed)
    } else {
        MobilityWorld::new(count, seed, RoadNetwork::default(), &[])
    }
    .map_err(|_| INVALID)?;
    let mut saved = world.household_visit_checkpoint();
    saved.captured_tick = tick;
    saved.captured_time = time;
    saved.navigation.tick = tick;
    saved.navigation.paused = paused;
    saved.navigation.time = time;
    saved.navigation.observer = observer;
    saved.decision_rng = seed;
    saved.weather = weather;
    let mut road = RoadNetwork::default();
    if closed {
        let [tag, count] = fields(lines.next())?;
        let n: usize = count
            .parse()
            .ok()
            .filter(|n| (1..=ROAD_EDGES.len()).contains(n))
            .ok_or(INVALID)?;
        if tag != "closed-roads" {
            return Err(INVALID.into());
        }
        let mut previous = None;
        for _ in 0..n {
            let [tag, a, b] = fields(lines.next())?;
            let edge = (
                a.parse::<u8>().map_err(|_| INVALID)?,
                b.parse::<u8>().map_err(|_| INVALID)?,
            );
            if tag != "closed"
                || previous.is_some_and(|last| last >= edge)
                || !ROAD_EDGES.contains(&edge)
            {
                return Err(INVALID.into());
            }
            road.set_closed(edge.0, edge.1, true).map_err(|_| INVALID)?;
            previous = Some(edge);
        }
        saved.navigation.infrastructure.0 = road.closure_checkpoint();
    }
    if base_admission {
        let [kind, cap, length] = fields(lines.next())?;
        let limit: u32 = cap
            .parse()
            .ok()
            .filter(|v| (1..=31).contains(v))
            .ok_or(INVALID)?;
        let len: usize = length.parse().ok().filter(|&n| n <= count).ok_or(INVALID)?;
        if kind != "homes-admission" || (len == 0 && base_closed_admission) {
            return Err(INVALID.into());
        }
        let homes = HistoricalLayout::Base
            .admission_index("homes")
            .ok_or(INVALID)?;
        let mut rows = Vec::with_capacity(len);
        for _ in 0..len {
            let [tag, id, first, last] = fields(lines.next())?;
            let id: u32 = id
                .parse()
                .ok()
                .filter(|id| (*id as usize) < count)
                .ok_or(INVALID)?;
            let first = exact_range(first, 0.0, time)?;
            let last = exact_range(last, first, time)?;
            if tag != "wait" || rows.iter().any(|r: &Request| r.id == id) {
                return Err(INVALID.into());
            }
            rows.push(Request { id, first, last });
        }
        saved.navigation.infrastructure.1.capacity_overrides = vec![(homes, limit)];
        if !rows.is_empty() {
            saved.navigation.infrastructure.1.queues = vec![(homes, rows)];
        }
    }
    for (index, bond) in saved.household_bonds.iter_mut().enumerate() {
        let [kind, slot, trust] = fields(lines.next())?;
        if kind != "bond" || slot.parse::<usize>().ok() != Some(index) {
            return Err(INVALID.into());
        }
        *bond = trust.parse().ok().filter(|&v| v <= 100).ok_or(INVALID)?;
    }
    for (index, (motion, visit)) in saved
        .navigation
        .agents
        .iter_mut()
        .zip(&mut saved.visits)
        .enumerate()
    {
        let row = lines.next().ok_or(INVALID)?;
        let (row, waypoints) = if routed {
            let mut columns = row.rsplitn(4, '\t');
            let nodes = columns.next().ok_or(INVALID)?;
            let cursor = columns.next().ok_or(INVALID)?;
            let count = columns.next().ok_or(INVALID)?;
            (columns.next().ok_or(INVALID)?, Some((count, cursor, nodes)))
        } else {
            (row, None)
        };
        let row = if let Some(meters) = &mut rest {
            let mut fields = row.rsplitn(3, '\t');
            let remainder = exact_float(fields.next().ok_or(INVALID)?, -1.0, 1.0)?;
            let energy: u8 = fields.next().ok_or(INVALID)?.parse().map_err(|_| INVALID)?;
            if energy > 100 || remainder.abs() >= 1.0 {
                return Err(INVALID.into());
            }
            meters.push(IndependentRestMeter { energy, remainder });
            fields.next().ok_or(INVALID)?
        } else {
            row
        };
        let (cols, target) = if direct {
            let [
                kind,
                id,
                x,
                y,
                hx,
                hy,
                last,
                deadline,
                social,
                remainder,
                activity,
                gx,
                gy,
                moving,
            ] = fields(Some(row))?;
            (
                [
                    kind, id, x, y, hx, hy, last, deadline, social, remainder, activity,
                ],
                Some([gx, gy, moving]),
            )
        } else {
            (fields(Some(row))?, None)
        };
        let [
            kind,
            id,
            x,
            y,
            hx,
            hy,
            last,
            deadline,
            social,
            remainder,
            activity,
        ] = cols;
        if kind != "resident" || id.parse::<usize>().ok() != Some(index + 1) {
            return Err(INVALID.into());
        }
        motion.position = [exact_float(x, 0.0, 2400.0)?, exact_float(y, 0.0, 1600.0)?];
        motion.goal = motion.position;
        motion.last_update = exact_range(last, 0.0, time)?;
        motion.moving = false;
        if let Some([gx, gy, moving]) = target {
            motion.goal = [exact_float(gx, 0.0, 2400.0)?, exact_float(gy, 0.0, 1600.0)?];
            motion.moving = match moving {
                "0" if motion.goal == motion.position || base_admission => false,
                "1" if motion.goal != motion.position
                    && ((partner && activity == "6") || (home && activity == "3")) =>
                {
                    true
                }
                _ => return Err(INVALID.into()),
            };
        }
        motion.route_count = 0;
        motion.route_cursor = 0;
        motion.route_nodes.fill(0);
        if let Some((count, cursor, nodes)) = waypoints {
            let count: u8 = count.parse().map_err(|_| INVALID)?;
            let cursor: u8 = cursor.parse().map_err(|_| INVALID)?;
            if (count > 0 && !motion.moving)
                || (motion.moving && count == 0 && !base_routed_admission)
                || usize::from(count) > motion.route_nodes.len()
                || cursor > count
                || (count == 0) != (nodes == "-")
            {
                return Err(INVALID.into());
            }
            if count > 0 {
                let mut parsed = nodes.split(',');
                for value in &mut motion.route_nodes[..usize::from(count)] {
                    *value = parsed
                        .next()
                        .ok_or(INVALID)?
                        .parse::<u8>()
                        .map_err(|_| INVALID)?;
                    if usize::from(*value) >= ROAD_NODES.len() {
                        return Err(INVALID.into());
                    }
                }
                if parsed.next().is_some()
                    || motion.route_nodes[..usize::from(count)]
                        .windows(2)
                        .any(|edge| {
                            !ROAD_EDGES.contains(&(edge[0].min(edge[1]), edge[0].max(edge[1])))
                        })
                {
                    return Err(INVALID.into());
                }
            }
            motion.route_count = count;
            motion.route_cursor = cursor;
            if closed && motion.moving {
                let pending = &motion.route_nodes[usize::from(cursor)..usize::from(count)];
                let mut from = motion.position.map(f64::from);
                for to in pending
                    .iter()
                    .map(|n| ROAD_NODES[usize::from(*n)])
                    .chain(std::iter::once(motion.goal.map(f64::from)))
                {
                    if road.blocked_leg(from, to) {
                        return Err(INVALID.into());
                    }
                    from = to;
                }
            }
        }
        visit.home = [exact_float(hx, 0.0, 2400.0)?, exact_float(hy, 0.0, 1600.0)?];
        visit.next_decision = exact_range(deadline, 0.0, MAX_TICK as f64)?;
        visit.social = social.parse().ok().filter(|&v| v <= 100).ok_or(INVALID)?;
        visit.social_remainder = exact_float(remainder, -1.0, 1.0)?;
        if visit.social_remainder.abs() >= 1.0 {
            return Err(INVALID.into());
        }
        visit.activity = match activity {
            "0" => 0,
            "3" if home && motion.goal == visit.home => 3,
            "6" => 6,
            _ => return Err(INVALID.into()),
        };
    }
    if lines.next().is_some() {
        return Err(INVALID.into());
    }
    if direct {
        let mut saw_home = false;
        let mut saw_partner = false;
        for (index, motion) in saved.navigation.agents.iter().enumerate() {
            if motion.moving {
                let home_slot = if saved.visits[index].activity == 6 {
                    saw_partner = true;
                    index ^ 1
                } else {
                    saw_home = true;
                    index
                };
                if motion.goal != saved.visits.get(home_slot).ok_or(INVALID)?.home {
                    return Err(INVALID.into());
                }
            }
        }
        if !(saw_home || saw_partner || base_admission)
            || (trip == Trip::MixedEnergy && !(saw_home && saw_partner))
        {
            return Err(INVALID.into());
        }
    }
    if base_routed_admission
        && !saved
            .navigation
            .agents
            .iter()
            .any(|row| row.route_count > 0)
    {
        return Err(INVALID.into());
    }
    if base_admission {
        let homes = HistoricalLayout::Base
            .places()
            .iter()
            .find(|p| p.id == "homes")
            .ok_or(INVALID)?
            .rectangle;
        let contains = |[x, y]: [f32; 2]| {
            let (x, y) = (f64::from(x), f64::from(y));
            (homes.x..=homes.x + homes.width).contains(&x)
                && (homes.y..=homes.y + homes.height).contains(&y)
        };
        let queue = saved
            .navigation
            .infrastructure
            .1
            .queues
            .first()
            .map_or(&[][..], |(_, rows)| rows.as_slice());
        for (slot, (motion, visit)) in saved
            .navigation
            .agents
            .iter()
            .zip(&saved.visits)
            .enumerate()
        {
            let waiting = queue.iter().any(|r| r.id as usize == slot);
            if waiting
                && (motion.moving
                    || motion.position == motion.goal
                    || visit.activity != 3
                    || motion.goal != visit.home
                    || contains(motion.position)
                    || !contains(motion.goal))
            {
                return Err(INVALID.into());
            }
            if !waiting && !motion.moving && motion.position != motion.goal {
                return Err(INVALID.into());
            }
        }
    }
    if let Some(meters) = rest {
        saved.version = REST_ENERGY_VERSION;
        saved.rest_energy = Some(meters);
    }
    if let Some(rate) = saved_rate {
        saved.version = HOUSEHOLD_PLAYBACK_VERSION;
        saved.saved_playback_rate = Some(rate);
    }
    world
        .restore_household_visit_checkpoint(&saved)
        .map_err(|_| INVALID)?;
    Ok(world)
}

fn exact_range(v: &str, low: f64, high: f64) -> Result<f64, &'static str> {
    let n: f64 = v.parse().map_err(|_| INVALID)?;
    (low..=high).contains(&n).then_some(n).ok_or(INVALID)
}

fn exact_float(v: &str, low: f64, high: f64) -> Result<f32, &'static str> {
    let n = exact_range(v, low, high)?;
    let f = n as f32;
    (f64::from(f) == n).then_some(f).ok_or(INVALID)
}
