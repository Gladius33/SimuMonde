//! Geometry-qualified, retail-only wait handoff. No movement is simulated.
use super::read;
use simumonde_agents::{
    decision::Activity,
    food_queue::regional_supply::{HistoricalFoodWait, HistoricalFoodWaits, PairedMarketFile},
    mobility::geography::HistoricalLayout,
};
use std::collections::BTreeSet;

const BAD: &str = "invalid or ambiguous archived paired food waiting";
const ROW: usize = 40;
const WAIT: usize = 10;
const MAX_RESIDENTS: usize = 256;

pub(super) fn split(mut frame: &[u8]) -> Result<(&[u8], &[u8]), &'static str> {
    frame = frame.strip_prefix(b"SMEV3D05").ok_or(BAD)?;
    let len = u32::from_le_bytes(read(&mut frame)?) as usize;
    frame.split_at_checked(len).ok_or(BAD)
}

pub(super) fn attach(
    owner: &mut PairedMarketFile,
    mut rows: &[u8],
    tick: u64,
    time: f64,
    hunger: &[u8],
) -> Result<(), String> {
    let count = hunger.len();
    let observer = [
        f64::from_le_bytes(read(&mut rows)?),
        f64::from_le_bytes(read(&mut rows)?),
    ];
    let nwaits = usize::from(u16::from_le_bytes(read(&mut rows)?));
    if count > MAX_RESIDENTS
        || nwaits == 0
        || nwaits > count
        || rows.len() != count * ROW + nwaits * WAIT
    {
        return Err(BAD.into());
    }
    let layout = HistoricalLayout::EastMarket;
    let mut world = layout.create_world(count, 1).map_err(|_| BAD)?;
    let mut visits = world.household_visit_checkpoint();
    let nav = &mut visits.navigation;
    nav.tick = tick;
    nav.time = time;
    nav.observer = observer;
    nav.infrastructure.0 = owner.snapshot().closures.clone();
    let policy = owner.snapshot().policy;
    for (place, open) in [
        ("farm", policy.farm_open),
        ("market", policy.central_open),
        ("market-east", policy.east_open),
    ] {
        if !open {
            nav.infrastructure
                .1
                .capacity_overrides
                .push((layout.admission_index(place).ok_or(BAD)?, 0));
        }
    }
    nav.infrastructure.1.capacity_overrides.sort_unstable();
    for (row, visit) in nav.agents.iter_mut().zip(&mut visits.visits) {
        row.position = [
            f32::from_le_bytes(read(&mut rows)?),
            f32::from_le_bytes(read(&mut rows)?),
        ];
        row.goal = [
            f32::from_le_bytes(read(&mut rows)?),
            f32::from_le_bytes(read(&mut rows)?),
        ];
        row.last_update = f64::from_le_bytes(read(&mut rows)?);
        let [moving, activity, route_count, route_cursor] = read(&mut rows)?;
        if moving > 1 || !matches!(activity, 0 | 2..=6) {
            return Err(BAD.into());
        }
        row.moving = moving == 1;
        row.route_count = route_count;
        row.route_cursor = route_cursor;
        row.route_nodes = read(&mut rows)?;
        // Only Food is observed here; no other activity is executed or persisted.
        visit.activity = if activity == Activity::Food as u8 {
            activity
        } else {
            0
        };
    }
    let markets = ["market", "market-east"].map(|id| {
        layout
            .places()
            .iter()
            .find(|place| place.id == id)
            .map(|p| p.rectangle)
    });
    let mut seen = BTreeSet::new();
    let mut queues = [Vec::new(), Vec::new()];
    for _ in 0..nwaits {
        let slot = usize::from(u16::from_le_bytes(read(&mut rows)?));
        let since = f64::from_le_bytes(read(&mut rows)?);
        let row = nav.agents.get(slot).ok_or(BAD)?;
        if !seen.insert(slot)
            || !(0.0..=time).contains(&since)
            || row.moving
            || row.route_count == u8::MAX
            || row.route_cursor != row.route_count
            || visits.visits[slot].activity != Activity::Food as u8
        {
            return Err(BAD.into());
        }
        let matches = markets.map(|market| {
            market.is_some_and(|rect| {
                rect.contains(row.position.map(f64::from)) && rect.contains(row.goal.map(f64::from))
            })
        });
        let index = match matches {
            [true, false] => 0,
            [false, true] => 1,
            _ => return Err(BAD.into()),
        };
        queues[index].push(HistoricalFoodWait {
            resident_id: row.id,
            since,
        });
    }
    visits.captured_tick = tick;
    visits.captured_time = time;
    world
        .restore_household_visit_checkpoint(&visits)
        .map_err(|_| BAD)?;
    owner
        .attach_historical_waiting(
            &world,
            hunger,
            HistoricalFoodWaits {
                tick,
                time,
                central: &queues[0],
                east: &queues[1],
            },
        )
        .map_err(|_| BAD.into())
}
