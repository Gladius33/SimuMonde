//! Joined queue walkthrough: four archive-observed arrivals plus one live trip.
use super::{CENTRAL, HEADER, MAP, START, joint_status, row, starter};
use simumonde_agents::{
    decision::Activity,
    food_queue::regional_supply::{HistoricalFoodWait, HistoricalFoodWaits, PairedMarketFile},
    wage::{Firm, claim_index::ClaimIndex, payroll_checkpoint::PayrollCheckpoint},
};
use std::path::Path;

pub(super) fn run(path: &Path) -> Result<(), String> {
    let mut world = MAP
        .create_world(5, 1)
        .map_err(|e| format!("FIFO layout: {e:?}"))?;
    let time = START as f64 + 2.0;
    let tick = 3;
    let mut frame = world.household_visit_checkpoint();
    frame.captured_tick = tick;
    frame.captured_time = time;
    frame.navigation.tick = tick;
    frame.navigation.time = time;
    // The first four residents already physically reached their own
    // outlets in the archive observation. Only the fifth starts a new trip.
    for (i, at) in [
        [840.0, 860.0],
        [842.0, 860.0],
        [1810.0, 790.0],
        [1812.0, 790.0],
        [700.0, 680.0],
    ]
    .into_iter()
    .enumerate()
    {
        let agent = &mut frame.navigation.agents[i];
        agent.position = at;
        agent.goal = at;
        agent.last_update = time;
        agent.moving = false;
        agent.route_count = 0;
        agent.route_cursor = 0;
        agent.route_nodes.fill(0);
        frame.visits[i].activity = Activity::Food as u8;
    }
    world
        .restore_household_visit_checkpoint(&frame)
        .map_err(|e| format!("FIFO frontier: {e:?}"))?;
    let route = MAP
        .dispatch_to_place(&mut world, 5, CENTRAL)
        .map_err(|e| format!("FIFO dispatch: {e:?}"))?;
    if route.count == 0 {
        return Err("FIFO dispatch did not produce active road nodes".into());
    }
    super::travel::show_route("fifo-traveler", route)?;

    let mut state = starter()?;
    // One item per branch, even when the next native time window has
    // multiple service slots. Unrelated wages remain booked to each outlet.
    for market in &mut state.markets {
        market.stock = 1;
    }
    state.policy.farm_open = false;
    state.farm.stock = 0;
    let mut claims = ClaimIndex::new(5).map_err(|e| format!("FIFO claims: {e:?}"))?;
    claims
        .set(Firm::Market, 0, 2)
        .map_err(|e| format!("Centre claim: {e:?}"))?;
    claims
        .set(Firm::EastMarket, 2, 3)
        .map_err(|e| format!("East claim: {e:?}"))?;
    state.payroll = PayrollCheckpoint::capture(&claims, &state.payroll.accounts, &[20; 5])
        .map_err(|e| format!("FIFO payroll: {e:?}"))?;
    state.assignments = vec![None; 5];

    let old = |resident_id, age| HistoricalFoodWait {
        resident_id,
        since: time - age,
    };
    let owner = PairedMarketFile::create_historical_travel_waiting(
        path,
        state,
        &world,
        MAP,
        &[90; 5],
        HistoricalFoodWaits {
            tick,
            time,
            central: &[old(1, 0.0), old(2, 1.0)],
            east: &[old(3, 0.0), old(4, 1.0)],
        },
    )
    .map_err(|e| format!("cannot create fresh joined FIFO: {e:?}"))?;
    println!("{HEADER}");
    row("fifo-joined", &owner)?;
    joint_status(&owner)
}
