//! Native receiver for a bounded approved historical navigation projection.
use simumonde_agents::{
    ROUTE_CAP,
    admission::Request,
    mobility::{
        NAVIGATION_CHECKPOINT_VERSION, NavigationCheckpoint, NavigationRow, Weather,
        geography::HistoricalLayout,
    },
    navigation_session::{
        CapacityPairReceipt, CapacityResetReceipt, HistoricalAdvanceReceipt,
        HistoricalControlQuery, HistoricalControlReceipt, HistoricalDestinationReceipt,
        HistoricalPauseReceipt, MAX_POPULATION, MAX_TRAVEL_PREVIEW_INPUTS, NavigationFrontierQuery,
        NavigationFrontierReport, NavigationSession, NavigationSetup, NavigationSpeed,
        NavigationTravelPreview, ObservedStepQuery, ObservedStepReceipt, WaitWithdrawal,
        WaitWithdrawalReceipt,
    },
    occupancy::{AdmissionCheckpoint, EntryBlockReason},
    road::{ROAD_CLOSURE_VERSION, ROAD_EDGES, RoadClosureCheckpoint},
    travel_observation::{MAX_TRAVEL_FRAMES, TravelFrame, TravelObserver},
};
use simumonde_core::command_checkpoint::TypedRecoveryFile;
use simumonde_core::command_transaction::CommandOutcome;
use simumonde_core::lod::Lod;
use simumonde_core::render_frame::ObservationFrame;
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;

const LIMIT: usize = 2 * 1024 * 1024;
const MAX_WAIT_ROWS: usize = 6 * MAX_POPULATION as usize;
const USAGE: &str = "Known historical navigation: preflight [projection on stdin] | seed FILE [projection on stdin] | verify-seed FILE [projection on stdin] | status FILE | control-receipt-list base|east FILE [typed road or observer rows on stdin] | observer-at base|east FILE KEY X Y EXPECTED_TICK | road-route base|east FILE FROM TO | road-edit base|east FILE KEY FROM TO open|closed EXPECTED_TICK | set-destination base|east FILE KEY ID X Y EXPECTED_TICK | destination-receipt-list base|east FILE [KEY<TAB>ID<TAB>X<TAB>Y<TAB>TICK per line on stdin] | resident-schedule base|east FILE RESIDENT_ID | backup FILE DESTINATION | advance FILE KEY ELAPSED_MS | observed-step base|east FILE KEY EXPECTED_TICK RATE RESIDENT PLACE | frontier-pair-step base|east FILE KEY EXPECTED_TICK RATE [exactly two RESIDENT<TAB>PLACE lines on stdin] | observe-frontier base|east FILE EXPECTED_TICK [RESIDENT<TAB>PLACE per line on stdin] | observed-step-receipts base|east FILE [KEY<TAB>TICK<TAB>RATE<TAB>RESIDENT<TAB>PLACE per line on stdin] | recovery-verify base|east FILE EXPLICIT_STAGE | receipt-check base|east FILE KEY ELAPSED_MS | receipt-check-list base|east FILE [KEY<TAB>ELAPSED_MS per line on stdin] | observe-travel base|east [FILE<TAB>ID[,ID...] or FILE<TAB>- per line on stdin] | weather base|east FILE KEY clair|nuageux|pluie | speed base|east FILE KEY RATE | set-paused base|east FILE KEY pause|resume | pause-receipt base|east FILE KEY pause|resume | admission-capacity base|east FILE KEY PLACE LIMIT | admission-capacity-reset base|east FILE KEY PLACE EXPECTED_TICK | admission-capacity-reset-check base|east FILE KEY PLACE EXPECTED_TICK | admission-capacity-pair base|east FILE KEY EXPECTED_TICK PLACE LIMIT PLACE LIMIT | admission-capacity-pair-check base|east FILE KEY EXPECTED_TICK PLACE LIMIT PLACE LIMIT | admission-wait-withdraw base|east FILE KEY PLACE RESIDENT FIRST_TIME TICK | admission-wait-withdraw-check base|east FILE KEY PLACE RESIDENT FIRST_TIME TICK | admission-wait-status base|east FILE PLACE RESIDENT | admission-report base|east FILE THRESHOLD_SECONDS | admission-report-batch base|east FILE [thresholds on stdin] | admission-preview base|east FILE RESIDENT_ID X Y | preview-projected-travel RESIDENT_ID ELAPSED_MS[,ELAPSED_MS...] [projection on stdin] | verify-projected-travel RESIDENT_ID ELAPSED_MS[,ELAPSED_MS...] CANDIDATE [projection on stdin] | preview-travel base|east FILE RESIDENT_ID ELAPSED_MS[,ELAPSED_MS...] | verify-travel-preview base|east SOURCE RESIDENT_ID ELAPSED_MS[,ELAPSED_MS...] CANDIDATE | render-frame base|east FILE all|LIMIT | render-frame-verify base|east FILE all|LIMIT [binary on stdin] | render-trace base|east all|LIMIT [one FILE per line on stdin]";

fn main() -> ExitCode {
    // Retain a tenth argument solely to detect and reject excess input.
    let args: Vec<_> = std::env::args_os().skip(1).take(10).collect();
    match exec(&args, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let _ = writeln!(io::stderr().lock(), "{message}");
            ExitCode::FAILURE
        }
    }
}

fn exec(args: &[OsString], input: impl Read, mut out: impl Write) -> Result<(), String> {
    let (layout, session) = match args {
        [flag] if flag == "-h" || flag == "--help" => {
            return writeln!(out, "{USAGE}").map_err(fail);
        }
        [operation] if operation == "preflight" => {
            let projected = parse(input)?;
            let plan = NavigationSession::preflight_cut(
                &projected.setup,
                projected.cut,
                projected.speed,
                projected.weather,
            )
            .map_err(fail)?;
            return writeln!(out,
                r#"{{"scope":"historical-navigation-native-preflight-v1","geometry":"{}","population":{},"ticks":{},"closed_roads":{},"waiting_requests":{},"published":false}}"#,
                layout_label(projected.layout), plan.population, plan.ticks, plan.closed_roads, plan.waiting_requests,
            ).map_err(fail);
        }
        [operation, file] if operation == "verify-seed" => {
            let projected = parse(input)?;
            let ticks = projected.cut.tick;
            let population = projected.cut.agents.len();
            let bytes = NavigationSession::verify_projected_seed(
                Path::new(file),
                &projected.setup,
                projected.cut,
                projected.speed,
                projected.weather,
            )
            .map_err(fail)?;
            return writeln!(out,
                r#"{{"scope":"historical-navigation-native-seed-verification-v1","geometry":"{}","population":{population},"ticks":{ticks},"checkpoint_bytes":{bytes},"exact":true,"written":false}}"#,
                layout_label(projected.layout)
            ).map_err(fail);
        }
        [operation, file] if operation == "seed" => {
            let projected = parse(input)?;
            let session = NavigationSession::create_from_cut(
                Path::new(file),
                projected.setup,
                projected.cut,
                projected.speed,
                projected.weather,
            )
            .map_err(fail)?;
            (projected.layout, session)
        }
        [operation, file] if operation == "status" => open_known(Path::new(file))?,
        [operation, geometry, selection] if operation == "render-trace" => {
            let layout = known_layout(geometry.to_str())?;
            let selection = render_selection(selection.to_str())?;
            return render_trace(input, &mut out, layout, selection);
        }
        [operation, geometry, file, selection] if operation == "render-frame-verify" => {
            let layout = known_layout(geometry.to_str())?;
            let selection = render_selection(selection.to_str())?;
            let owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            return verify_observation(input, &mut out, &owner, selection);
        }
        [operation, geometry, file, selection] if operation == "render-frame" => {
            let layout = known_layout(geometry.to_str())?;
            let selection = render_selection(selection.to_str())?;
            let owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            return observation_frame(&owner, selection)?
                .write_to(&mut out)
                .map_err(fail);
        }

        [operation, geometry, file, id, x, y] if operation == "admission-preview" => {
            let layout = known_layout(geometry.to_str())?;
            let id = value(id.to_str().ok_or("invalid resident ID")?)?;
            let x = value(x.to_str().ok_or("invalid segment coordinate")?)?;
            let y = value(y.to_str().ok_or("invalid segment coordinate")?)?;
            if !(0.0..=2400.0).contains(&x) || !(0.0..=1600.0).contains(&y) {
                return Err("segment destination outside the historical map".into());
            }
            let owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            return describe_admission_preview(&mut out, &owner, layout, id, [x, y]);
        }
        [operation, geometry, file, key, tick, rate, resident, place]
            if operation == "observed-step" =>
        {
            let layout = known_layout(geometry.to_str())?;
            let tick = value(tick.to_str().ok_or("invalid expected tick")?)?;
            let rate = value(rate.to_str().ok_or("invalid speed")?)?;
            let speed = NavigationSpeed::from_historical_factor(rate)
                .ok_or("unsupported navigation speed")?;
            let resident = value(resident.to_str().ok_or("invalid resident ID")?)?;
            let place_id = u16::try_from(place_id(place.to_str(), layout)?).map_err(fail)?;
            let key = key.to_str().ok_or("invalid receipt")?;
            let mut owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, observed) = match owner
                .advance_observed_step(key, tick, speed, resident, place_id)
                .map_err(fail)?
            {
                CommandOutcome::Applied(row) => ("applied", row),
                CommandOutcome::Replayed(row) => ("replayed", row),
            };
            return writeln!(out, concat!(
                r#"{{"scope":"neutral-historical-observed-step-v1","outcome":"{}","geometry":"{}","#,
                r#""tick":{},"time":{},"resident":{},"x":{},"y":{},"place":{},"#,
                r#""capacity":{},"occupants":{},"overCapacity":{},"waiting":{}}}"#
            ), outcome, layout_label(layout), observed.tick, observed.time,
                observed.resident, observed.position[0], observed.position[1], observed.place,
                observed.load.capacity, observed.load.occupants, observed.load.over_capacity, observed.waiting
            ).map_err(fail);
        }
        [operation, geometry, file, tick] if operation == "observe-frontier" => {
            let layout = known_layout(geometry.to_str())?;
            let tick = value(tick.to_str().ok_or("invalid expected tick")?)?;
            let queries = read_frontier_queries(input, layout)?;
            let owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let report = owner
                .observe_published_frontier(tick, &queries)
                .map_err(fail)?;
            return describe_frontier(&mut out, layout, None, &report);
        }
        [operation, geometry, file, key, tick, rate] if operation == "frontier-pair-step" => {
            let layout = known_layout(geometry.to_str())?;
            let key = key.to_str().ok_or("invalid receipt")?;
            let tick = value(tick.to_str().ok_or("invalid expected tick")?)?;
            let rate = value(rate.to_str().ok_or("invalid speed")?)?;
            let speed = NavigationSpeed::from_historical_factor(rate)
                .ok_or("unsupported navigation speed")?;
            let pairs: [NavigationFrontierQuery; 2] = read_frontier_queries(input, layout)?
                .try_into()
                .map_err(|_| "expected exactly two frontier rows")?;
            let mut owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, report) = match owner
                .advance_frontier_pair(key, tick, speed, pairs)
                .map_err(fail)?
            {
                CommandOutcome::Applied(report) => ("applied", report),
                CommandOutcome::Replayed(report) => ("replayed", report),
            };
            return describe_frontier(&mut out, layout, Some(outcome), &report);
        }
        [operation, geometry, file] if operation == "observed-step-receipts" => {
            let layout = known_layout(geometry.to_str())?;
            let buffer = read_receipt_queries(input)?;
            let queries = buffer[..buffer.len() - 1]
                .split('\n')
                .map(|row| parse_observed_step_query(row, layout))
                .collect::<Result<Vec<_>, _>>()?;
            let owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let report = owner.check_observed_step_receipts(&queries).map_err(fail)?;
            write!(out, r#"{{"scope":"neutral-historical-observed-step-receipts-v1","geometry":"{}","currentTick":{},"results":["#,
                layout_label(layout), report.current_tick).map_err(fail)?;
            for (index, row) in report.receipts.iter().enumerate() {
                if index != 0 {
                    write!(out, ",").map_err(fail)?;
                }
                match row {
                    ObservedStepReceipt::Matched(row) => write!(out, concat!(
                        r#"{{"status":"matched","observation":{{"tick":{},"time":{},"resident":{},"x":{},"y":{},"place":{},"#,
                        r#""capacity":{},"occupants":{},"overCapacity":{},"waiting":{}}}}}"#
                    ), row.tick, row.time, row.resident, row.position[0], row.position[1], row.place,
                       row.load.capacity, row.load.occupants, row.load.over_capacity, row.waiting).map_err(fail)?,
                    ObservedStepReceipt::Conflict =>
                        write!(out, r#"{{"status":"conflict"}}"#).map_err(fail)?,
                    ObservedStepReceipt::UnknownOrEvicted =>
                        write!(out, r#"{{"status":"unknown-or-evicted"}}"#).map_err(fail)?,
                }
            }
            return writeln!(out, "]}}").map_err(fail);
        }
        [operation, geometry, file, key, rate] if operation == "speed" => {
            let layout = known_layout(geometry.to_str())?;
            let rate = value(rate.to_str().ok_or("invalid speed")?)?;
            let speed = NavigationSpeed::from_factor(rate).ok_or("unsupported navigation speed")?;
            let key = key.to_str().ok_or("invalid receipt")?;
            let mut owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, speed) = match owner.set_speed(key, speed).map_err(fail)? {
                CommandOutcome::Applied(speed) => ("applied", speed),
                CommandOutcome::Replayed(speed) => ("replayed", speed),
            };
            return writeln!(out,
                r#"{{"scope":"historical-navigation-speed-v1","outcome":"{outcome}","geometry":"{}","speed":{}}}"#,
                layout_label(layout), speed.multiplier()
            ).map_err(fail);
        }
        [operation, geometry, file, key, requested] if operation == "pause-receipt" => {
            let layout = known_layout(geometry.to_str())?;
            let result = NavigationSession::check_historical_pause_receipt(
                Path::new(file),
                layout,
                key.to_str().ok_or("invalid receipt")?,
                pause_action(requested)?,
            )
            .map_err(fail)?;
            return match result {
                HistoricalPauseReceipt::Matched { recorded_paused } => writeln!(out,
                    r#"{{"scope":"historical-navigation-pause-receipt-v1","outcome":"matched","recorded_paused":{recorded_paused}}}"#),
                HistoricalPauseReceipt::Conflict => writeln!(out,
                    r#"{{"scope":"historical-navigation-pause-receipt-v1","outcome":"conflict"}}"#),
                HistoricalPauseReceipt::UnknownOrEvicted => writeln!(out,
                    r#"{{"scope":"historical-navigation-pause-receipt-v1","outcome":"unknown-or-evicted"}}"#),
            }.map_err(fail);
        }
        [operation, geometry, file, key, requested] if operation == "weather" => {
            let layout = known_layout(geometry.to_str())?;
            let weather: Weather = requested
                .to_str()
                .ok_or("invalid descriptive weather")?
                .parse()
                .map_err(|_| "invalid descriptive weather")?;
            let key = key.to_str().ok_or("invalid receipt")?;
            let mut session =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, recorded) = match session.set_weather(key, weather).map_err(fail)? {
                CommandOutcome::Applied(value) => ("applied", value),
                CommandOutcome::Replayed(value) => ("replayed", value),
            };
            let current = session.status().map_err(fail)?.weather;
            return writeln!(out,
                r#"{{"scope":"historical-navigation-weather-command-v1","outcome":"{outcome}","recorded_weather":"{}","current_weather":"{}"}}"#,
                recorded.historical_label(), current.historical_label()
            ).map_err(fail);
        }
        [operation, geometry, file, key, requested] if operation == "set-paused" => {
            let layout = known_layout(geometry.to_str())?;
            let desired = pause_action(requested)?;
            let key = key.to_str().ok_or("invalid receipt")?;
            let mut session =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, recorded) = match session.set_paused(key, desired).map_err(fail)? {
                CommandOutcome::Applied(value) => ("applied", value),
                CommandOutcome::Replayed(value) => ("replayed", value),
            };
            let current = session.status().map_err(fail)?.paused;
            return writeln!(out,
                r#"{{"scope":"historical-navigation-pause-command-v1","outcome":"{outcome}","recorded_paused":{recorded},"current_paused":{current}}}"#
            ).map_err(fail);
        }
        [operation, geometry, file, key, place, limit] if operation == "admission-capacity" => {
            let layout = known_layout(geometry.to_str())?;
            let name = place.to_str().ok_or("invalid admission place")?;
            let place = u16::try_from(place_id(Some(name), layout)?).map_err(fail)?;
            let limit = value(limit.to_str().ok_or("invalid capacity")?)?;
            let key = key.to_str().ok_or("invalid receipt")?;
            let mut owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, reply) = match owner.edit_capacity(key, place, limit).map_err(fail)? {
                CommandOutcome::Applied(reply) => ("applied", reply),
                CommandOutcome::Replayed(reply) => ("replayed", reply),
            };
            return writeln!(out,
                r#"{{"scope":"historical-navigation-capacity-v1","outcome":"{outcome}","geometry":"{}","place":"{name}","limit":{},"world_tick":{}}}"#,
                layout_label(layout), reply.limit, reply.world_tick
            ).map_err(fail);
        }
        [
            operation,
            geometry,
            file,
            key,
            tick,
            first,
            first_limit,
            second,
            second_limit,
        ] if operation == "admission-capacity-pair"
            || operation == "admission-capacity-pair-check" =>
        {
            let layout = known_layout(geometry.to_str())?;
            let key = key.to_str().ok_or("invalid receipt")?;
            let expected_tick = value(tick.to_str().ok_or("invalid expected tick")?)?;
            let entry = |name: &OsString, limit: &OsString| -> Result<(u16, u32), String> {
                let id = u16::try_from(place_id(name.to_str(), layout)?).map_err(fail)?;
                let cap = value(limit.to_str().ok_or("invalid capacity")?)?;
                Ok((id, cap))
            };
            let pair = [entry(first, first_limit)?, entry(second, second_limit)?];
            let name = |id: u16| {
                layout
                    .places()
                    .iter()
                    .filter(|p| p.default_capacity.is_some())
                    .nth(usize::from(id))
                    .map(|p| p.id)
                    .ok_or("invalid capacity receipt")
            };
            if operation == "admission-capacity-pair-check" {
                let receipt = NavigationSession::check_historical_capacity_pair_receipt(
                    Path::new(file),
                    layout,
                    key,
                    expected_tick,
                    pair,
                )
                .map_err(fail)?;
                return match receipt {
                    CapacityPairReceipt::Matched { recorded, current_tick, current_places } => {
                        let [(a, old_a), (b, old_b)] = recorded.places;
                        let [(_, now_a), (_, now_b)] = current_places;
                        let aname = name(a)?;
                        let bname = name(b)?;
                        writeln!(
                            out,
                            r#"{{"scope":"historical-navigation-capacity-pair-check-v1","outcome":"matched","recorded_tick":{},"current_tick":{current_tick},"recorded_places":[["{aname}",{old_a}],["{bname}",{old_b}]],"current_places":[["{aname}",{now_a}],["{bname}",{now_b}]]}}"#,
                            recorded.world_tick,
                        ).map_err(fail)
                    }
                    CapacityPairReceipt::Conflict => writeln!(
                        out, r#"{{"scope":"historical-navigation-capacity-pair-check-v1","outcome":"conflict"}}"#,
                    ).map_err(fail),
                    CapacityPairReceipt::UnknownOrEvicted => writeln!(
                        out, r#"{{"scope":"historical-navigation-capacity-pair-check-v1","outcome":"unknown-or-evicted"}}"#,
                    ).map_err(fail),
                };
            }
            let mut owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, reply) = match owner
                .edit_capacity_pair_at_tick(key, expected_tick, pair)
                .map_err(fail)?
            {
                CommandOutcome::Applied(reply) => ("applied", reply),
                CommandOutcome::Replayed(reply) => ("replayed", reply),
            };
            let [(a, al), (b, bl)] = reply.places;
            writeln!(
                out,
                r#"{{"scope":"historical-navigation-capacity-pair-v1","outcome":"{outcome}","geometry":"{}","world_tick":{},"places":[["{}",{al}],["{}",{bl}]]}}"#,
                layout_label(layout), reply.world_tick, name(a)?, name(b)?,
            ).map_err(fail)?;
            return Ok(());
        }
        [operation, geometry, file, key, place, tick]
            if operation == "admission-capacity-reset"
                || operation == "admission-capacity-reset-check" =>
        {
            let layout = known_layout(geometry.to_str())?;
            let name = place.to_str().ok_or("invalid admission place")?;
            let place = u16::try_from(place_id(Some(name), layout)?).map_err(fail)?;
            let expected_tick = value(tick.to_str().ok_or("invalid world tick")?)?;
            let key = key.to_str().ok_or("invalid receipt")?;
            if operation == "admission-capacity-reset-check" {
                let receipt = NavigationSession::check_historical_capacity_reset_receipt(
                    Path::new(file),
                    layout,
                    key,
                    place,
                    expected_tick,
                )
                .map_err(fail)?;
                return match receipt {
                    CapacityResetReceipt::Matched { recorded, current_tick, current_limit } => writeln!(
                        out,
                        r#"{{"scope":"historical-navigation-capacity-reset-check-v1","outcome":"matched","place":"{name}","recorded_tick":{},"default_limit":{},"current_tick":{current_tick},"current_limit":{current_limit}}}"#,
                        recorded.world_tick, recorded.default_limit,
                    ).map_err(fail),
                    CapacityResetReceipt::Conflict => writeln!(
                        out, r#"{{"scope":"historical-navigation-capacity-reset-check-v1","outcome":"conflict"}}"#,
                    ).map_err(fail),
                    CapacityResetReceipt::UnknownOrEvicted => writeln!(
                        out, r#"{{"scope":"historical-navigation-capacity-reset-check-v1","outcome":"unknown-or-evicted"}}"#,
                    ).map_err(fail),
                };
            }
            let mut owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, reply) = match owner
                .reset_capacity_at_tick(key, place, expected_tick)
                .map_err(fail)?
            {
                CommandOutcome::Applied(reply) => ("applied", reply),
                CommandOutcome::Replayed(reply) => ("replayed", reply),
            };
            return writeln!(out,
                r#"{{"scope":"historical-navigation-capacity-reset-v1","outcome":"{outcome}","geometry":"{}","place":"{name}","default_limit":{},"world_tick":{}}}"#,
                layout_label(layout), reply.default_limit, reply.world_tick
            ).map_err(fail);
        }
        [operation, geometry, file, key, place, resident, first, tick]
            if operation == "admission-wait-withdraw"
                || operation == "admission-wait-withdraw-check" =>
        {
            let layout = known_layout(geometry.to_str())?;
            let place_name = place.to_str().ok_or("invalid admission place")?;
            let command = WaitWithdrawal {
                place: u16::try_from(place_id(Some(place_name), layout)?).map_err(fail)?,
                resident: value(resident.to_str().ok_or("invalid resident")?)?,
                first: value(first.to_str().ok_or("invalid first request time")?)?,
                tick: value(tick.to_str().ok_or("invalid world tick")?)?,
            };
            let key = key.to_str().ok_or("invalid receipt")?;
            if operation == "admission-wait-withdraw-check" {
                let receipt = NavigationSession::check_historical_wait_withdrawal(
                    Path::new(file),
                    layout,
                    key,
                    command,
                )
                .map_err(fail)?;
                return match receipt {
                    WaitWithdrawalReceipt::Matched { recorded, current_tick } => writeln!(
                        out,
                        r#"{{"scope":"historical-navigation-wait-withdraw-check-v1","outcome":"matched","place":"{place_name}","resident":{},"first":{},"recorded_tick":{},"current_tick":{current_tick}}}"#,
                        recorded.resident, recorded.first, recorded.tick,
                    ).map_err(fail),
                    WaitWithdrawalReceipt::Conflict => writeln!(
                        out,
                        r#"{{"scope":"historical-navigation-wait-withdraw-check-v1","outcome":"conflict"}}"#,
                    ).map_err(fail),
                    WaitWithdrawalReceipt::UnknownOrEvicted => writeln!(
                        out,
                        r#"{{"scope":"historical-navigation-wait-withdraw-check-v1","outcome":"unknown-or-evicted"}}"#,
                    ).map_err(fail),
                };
            }
            let mut owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, reply) =
                match owner.withdraw_admission_wait(key, command).map_err(fail)? {
                    CommandOutcome::Applied(reply) => ("applied", reply),
                    CommandOutcome::Replayed(reply) => ("replayed", reply),
                };
            return writeln!(
                out,
                r#"{{"scope":"historical-navigation-wait-withdraw-v1","outcome":"{outcome}","place":"{place_name}","resident":{},"first":{},"world_tick":{}}}"#,
                reply.resident, reply.first, reply.tick,
            ).map_err(fail);
        }
        [operation, geometry, file, place, resident] if operation == "admission-wait-status" => {
            let layout = known_layout(geometry.to_str())?;
            let name = place.to_str().ok_or("invalid admission place")?;
            let place = u16::try_from(place_id(Some(name), layout)?).map_err(fail)?;
            let resident = value(resident.to_str().ok_or("invalid resident")?)?;
            let observed = NavigationSession::historical_wait_observation(
                Path::new(file),
                layout,
                place,
                resident,
            )
            .map_err(fail)?;
            let tick = observed.tick;
            let time = observed.time;
            let request = match observed.request {
                Some((first, last)) => format!(r#"{{"first":{first},"last":{last}}}"#),
                None => "null".to_owned(),
            };
            return writeln!(
                out,
                r#"{{"scope":"historical-navigation-wait-status-v1","place":"{name}","resident":{resident},"world_tick":{tick},"time":{time},"request":{request}}}"#,
            ).map_err(fail);
        }
        [operation, geometry, file] if operation == "admission-report-batch" => {
            let layout = known_layout(geometry.to_str())?;
            let owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            return describe_admission_batch(input, &mut out, &owner, layout);
        }
        [operation, geometry, file, threshold] if operation == "admission-report" => {
            let layout = known_layout(geometry.to_str())?;
            let threshold = value(threshold.to_str().ok_or("invalid wait threshold")?)?;
            let owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            return describe_admission(&mut out, &owner, layout, threshold);
        }
        [operation, geometry, source, resident, elapsed, candidate]
            if operation == "verify-travel-preview" =>
        {
            let layout = known_layout(geometry.to_str())?;
            let preview = travel_preview(layout, source, resident, elapsed)?;
            let candidate =
                NavigationSession::open_historical(Path::new(candidate), layout).map_err(fail)?;
            return verify_preview(&mut out, &candidate, &preview);
        }
        [operation, resident, elapsed, candidate] if operation == "verify-projected-travel" => {
            let projected = parse(input)?;
            let layout = projected.layout;
            let preview = projected_travel_preview(projected, resident, elapsed)?;
            let candidate =
                NavigationSession::open_historical(Path::new(candidate), layout).map_err(fail)?;
            return verify_preview(&mut out, &candidate, &preview);
        }
        [operation, resident, elapsed] if operation == "preview-projected-travel" => {
            let projected = parse(input)?;
            let preview = projected_travel_preview(projected, resident, elapsed)?;
            return describe_travel_preview(&mut out, &preview);
        }
        [operation, geometry, file, resident, elapsed] if operation == "preview-travel" => {
            let layout = known_layout(geometry.to_str())?;
            let preview = travel_preview(layout, file, resident, elapsed)?;
            return describe_travel_preview(&mut out, &preview);
        }
        [
            operation,
            geometry,
            file,
            key,
            resident,
            x,
            y,
            expected_tick,
        ] if operation == "set-destination" => {
            let layout = known_layout(geometry.to_str())?;
            let key = key.to_str().ok_or("invalid receipt")?;
            let id = value(resident.to_str().ok_or("invalid resident ID")?)?;
            let tick = value(expected_tick.to_str().ok_or("invalid expected tick")?)?;
            let position = [
                value(x.to_str().ok_or("invalid destination x")?)?,
                value(y.to_str().ok_or("invalid destination y")?)?,
            ];
            let mut owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, reply) = match owner
                .set_destination(key, id, position, tick)
                .map_err(fail)?
            {
                CommandOutcome::Applied(value) => ("applied", value),
                CommandOutcome::Replayed(value) => ("replayed", value),
            };
            return writeln!(out,
                r#"{{"scope":"neutral-navigation-destination-command-v1","outcome":"{outcome}","geometry":"{}","resident_id":{},"goal":[{},{}],"world_tick":{}}}"#,
                layout_label(layout), reply.resident_id, reply.goal[0], reply.goal[1], reply.world_tick
            ).map_err(fail);
        }
        [operation, geometry, file] if operation == "control-receipt-list" => {
            let layout = known_layout(geometry.to_str())?;
            let payload = read_receipt_queries(input)?;
            let commands = payload
                .lines()
                .take(129)
                .map(parse_control_receipt_row)
                .collect::<Result<Vec<_>, _>>()?;
            let receipts = NavigationSession::check_historical_control_receipts(
                Path::new(file),
                layout,
                &commands,
            )
            .map_err(fail)?;
            return write_control_receipts(&mut out, &receipts);
        }
        [operation, geometry, file] if operation == "destination-receipt-list" => {
            let layout = known_layout(geometry.to_str())?;
            let payload = read_receipt_queries(input)?;
            let commands = payload
                .lines()
                .take(129)
                .map(|row| {
                    let mut fields = row.split('\t');
                    let key = fields.next().ok_or("missing receipt key")?;
                    let id = next(&mut fields)?;
                    let x = next(&mut fields)?;
                    let y = next(&mut fields)?;
                    let tick = next(&mut fields)?;
                    if fields.next().is_some() {
                        return Err("unexpected destination receipt field".into());
                    }
                    Ok((key, id, [x, y], tick))
                })
                .collect::<Result<Vec<_>, String>>()?;
            let receipts = NavigationSession::check_historical_destination_receipts(
                Path::new(file),
                layout,
                &commands,
            )
            .map_err(fail)?;
            return write_destination_receipts(&mut out, &receipts);
        }
        [operation, geometry, file, key, x, y, expected_tick] if operation == "observer-at" => {
            let layout = known_layout(geometry.to_str())?;
            let key = key.to_str().ok_or("invalid receipt")?;
            let tick = value(expected_tick.to_str().ok_or("invalid expected tick")?)?;
            let point = [
                value(x.to_str().ok_or("invalid observer x")?)?,
                value(y.to_str().ok_or("invalid observer y")?)?,
            ];
            let mut owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, reply) =
                match owner.set_observer_at_tick(key, point, tick).map_err(fail)? {
                    CommandOutcome::Applied(value) => ("applied", value),
                    CommandOutcome::Replayed(value) => ("replayed", value),
                };
            return writeln!(out,
                r#"{{"scope":"neutral-navigation-observer-command-v1","outcome":"{outcome}","geometry":"{}","point":[{},{}],"world_tick":{}}}"#,
                layout_label(layout), reply.point[0], reply.point[1], reply.world_tick
            ).map_err(fail);
        }
        [operation, geometry, file, from, to] if operation == "road-route" => {
            let layout = known_layout(geometry.to_str())?;
            let a = value(from.to_str().ok_or("invalid road endpoint")?)?;
            let b = value(to.to_str().ok_or("invalid road endpoint")?)?;
            let owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let info = owner.observe_road(a, b).map_err(fail)?;
            let route = info
                .route
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let closed = info
                .closed_edges
                .iter()
                .map(|(x, y)| format!("[{x},{y}]"))
                .collect::<Vec<_>>()
                .join(",");
            return writeln!(out,
                r#"{{"scope":"neutral-navigation-road-route-v1","geometry":"{}","tick":{},"from":{a},"to":{b},"reachable":{},"route":[{route}],"closed_edges":[{closed}],"published":false}}"#,
                layout_label(layout), info.world_tick, !info.route.is_empty()
            ).map_err(fail);
        }
        [
            operation,
            geometry,
            file,
            key,
            from,
            to,
            mode,
            expected_tick,
        ] if operation == "road-edit" => {
            let layout = known_layout(geometry.to_str())?;
            let key = key.to_str().ok_or("invalid receipt")?;
            let a = value(from.to_str().ok_or("invalid road endpoint")?)?;
            let b = value(to.to_str().ok_or("invalid road endpoint")?)?;
            let tick = value(expected_tick.to_str().ok_or("invalid expected tick")?)?;
            let closed = match mode.to_str() {
                Some("open") => false,
                Some("closed") => true,
                _ => return Err("expected open or closed".into()),
            };
            let mut owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let (outcome, reply) = match owner
                .edit_road_at_tick(key, a, b, closed, tick)
                .map_err(fail)?
            {
                CommandOutcome::Applied(value) => ("applied", value),
                CommandOutcome::Replayed(value) => ("replayed", value),
            };
            return writeln!(out,
                r#"{{"scope":"neutral-navigation-road-edit-v1","outcome":"{outcome}","geometry":"{}","endpoints":[{},{}],"closed":{},"changed":{},"replanned":{},"world_tick":{}}}"#,
                layout_label(layout), reply.endpoints.0, reply.endpoints.1, reply.closed,
                reply.changed, reply.replanned, reply.world_tick
            ).map_err(fail);
        }
        [operation, geometry, file, resident] if operation == "resident-schedule" => {
            let layout = known_layout(geometry.to_str())?;
            let id = value(resident.to_str().ok_or("invalid resident ID")?)?;
            let owner =
                NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
            let info = owner.resident_schedule(id).map_err(fail)?;
            let lod = match info.lod {
                Lod::Near => "near",
                Lod::Medium => "medium",
                Lod::Distant => "distant",
            };
            let next = info
                .next_due_tick
                .map_or_else(|| "null".to_owned(), |t| t.to_string());
            return writeln!(out,
                "{{\"scope\":\"neutral-navigation-resident-schedule-v1\",\"geometry\":\"{}\",\"resident_id\":{},\"ticks\":{},\"last_update_seconds\":{},\"lod\":\"{}\",\"period_ticks\":{},\"paused\":{},\"next_due_tick\":{},\"published\":false}}",
                layout_label(layout), info.resident_id, info.ticks, info.last_update_seconds, lod,
                info.lod.period(), info.paused, next
            ).map_err(fail);
        }
        [operation, geometry] if operation == "observe-travel" => {
            let layout = known_layout(geometry.to_str())?;
            return observe_travel(input, &mut out, layout);
        }

        [operation, geometry, file, staging] if operation == "recovery-verify" => {
            let layout = known_layout(geometry.to_str())?;
            let report = NavigationSession::inspect_historical_recovery(
                Path::new(file),
                Path::new(staging),
                layout,
            )
            .map_err(fail)?;
            return writeln!(out,
                "{{\"scope\":\"historical-navigation-v2-recovery\",\"geometry\":\"{}\",\"committed\":\"{}\",\"staging\":\"{}\",\"authority\":\"committed-path-only\"}}",
                layout_label(layout),
                recovery_status(report.committed),
                recovery_status(report.staging)
            ).map_err(fail);
        }
        [operation, file, destination] if operation == "backup" => {
            let (layout, session) = open_known(Path::new(file))?;
            let original = session.published_checkpoint_bytes().map_err(fail)?;
            let prepared = session
                .prepare_checkpoint_fork(original.into())
                .map_err(fail)?;
            (
                layout,
                prepared.create(Path::new(destination)).map_err(fail)?,
            )
        }
        [operation, geometry, file] if operation == "receipt-check-list" => {
            let layout = known_layout(geometry.to_str())?;
            let buffer = read_receipt_queries(input)?;
            let commands = buffer
                .lines()
                .map(|line| {
                    let (key, elapsed) =
                        line.split_once('\t').ok_or("expected KEY<TAB>ELAPSED_MS")?;
                    Ok((key, value(elapsed)?))
                })
                .collect::<Result<Vec<_>, String>>()?;
            let results = NavigationSession::check_historical_advance_receipts(
                Path::new(file),
                layout,
                &commands,
            )
            .map_err(fail)?;
            return write_receipt_queries(out, &results);
        }
        [operation, geometry, file, key, elapsed] if operation == "receipt-check" => {
            let layout = known_layout(geometry.to_str())?;
            let result = NavigationSession::check_historical_advance_receipt(
                Path::new(file),
                layout,
                key.to_str().ok_or("invalid receipt")?,
                value(elapsed.to_str().ok_or("invalid elapsed")?)?,
            )
            .map_err(fail)?;
            return match result {
                HistoricalAdvanceReceipt::Matched { world_tick, ticks } => writeln!(out,
                    r#"{{"scope":"historical-navigation-advance-receipt-v2","outcome":"matched","world_tick":{world_tick},"ticks":{ticks}}}"#),
                HistoricalAdvanceReceipt::Conflict => writeln!(out,
                    r#"{{"scope":"historical-navigation-advance-receipt-v2","outcome":"conflict"}}"#),
                HistoricalAdvanceReceipt::UnknownOrEvicted => writeln!(out,
                    r#"{{"scope":"historical-navigation-advance-receipt-v2","outcome":"unknown-or-evicted"}}"#),
            }.map_err(fail);
        }
        [operation, file, key, elapsed] if operation == "advance" => {
            let (layout, mut session) = open_known(Path::new(file))?;
            let receipt = session
                .advance(
                    key.to_str().ok_or("invalid receipt")?,
                    value(elapsed.to_str().ok_or("invalid elapsed")?)?,
                )
                .map_err(fail)?;
            let (status, reply) = match receipt {
                CommandOutcome::Applied(reply) => ("applied", reply),
                CommandOutcome::Replayed(reply) => ("replayed", reply),
            };
            writeln!(
                out,
                "receipt\t{status}\t{}\t{}",
                reply.world_tick, reply.ticks
            )
            .map_err(fail)?;
            (layout, session)
        }
        _ => return Err(USAGE.to_owned()),
    };
    describe(&mut out, &session, layout)
}

fn render_selection(input: Option<&str>) -> Result<Option<usize>, String> {
    match input {
        Some("all") => Ok(None),
        Some(limit) => value(limit).map(Some),
        None => Err("expected all or a visible row limit".into()),
    }
}

fn observation_frame(
    owner: &NavigationSession,
    selection: Option<usize>,
) -> Result<ObservationFrame, String> {
    if let Some(limit) = selection {
        owner.visible_frame(limit).map_err(fail)
    } else {
        owner.status().map(|status| status.frame).map_err(fail)
    }
}

fn render_trace(
    input: impl Read,
    out: &mut impl Write,
    layout: HistoricalLayout,
    selection: Option<usize>,
) -> Result<(), String> {
    const MAX_LIST_BYTES: usize = 64 * 1024;
    const MAX_FRAMES: usize = 128;
    const MAX_OUTPUT: usize = 2 * 1024 * 1024;
    let mut list = String::new();
    input
        .take(MAX_LIST_BYTES as u64 + 1)
        .read_to_string(&mut list)
        .map_err(fail)?;
    if list.len() > MAX_LIST_BYTES || !list.ends_with('\n') {
        return Err("expected a bounded newline-terminated list of published paths".into());
    }
    let mut identity = None;
    let mut frontier = None;
    let mut bytes = Vec::new();
    for (index, file) in list.lines().enumerate() {
        if index >= MAX_FRAMES || file.is_empty() || file.chars().any(char::is_control) {
            return Err("invalid renderer trace row".into());
        }
        let owner = NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
        let frame = observation_frame(&owner, selection)?;
        let current = owner.historical_identity();
        if identity.is_some_and(|expected| expected != current)
            || frontier.is_some_and(|(tick, time)| frame.tick <= tick || frame.time_seconds <= time)
        {
            return Err(
                "renderer trace must use one roster and strictly increasing frontiers".into(),
            );
        }
        frame.write_to(&mut bytes).map_err(fail)?;
        if bytes.len() > MAX_OUTPUT {
            return Err("renderer trace exceeds its output limit".into());
        }
        identity = Some(current);
        frontier = Some((frame.tick, frame.time_seconds));
    }
    if frontier.is_none() {
        return Err("renderer trace requires at least one published frame".into());
    }
    out.write_all(&bytes).map_err(fail)
}

fn verify_observation(
    input: impl Read,
    out: &mut impl Write,
    owner: &NavigationSession,
    selection: Option<usize>,
) -> Result<(), String> {
    let frame = observation_frame(owner, selection)?;
    let mut expected = Vec::new();
    frame.write_to(&mut expected).map_err(fail)?;
    let mut presented = Vec::new();
    input
        .take(expected.len() as u64 + 1)
        .read_to_end(&mut presented)
        .map_err(fail)?;
    if presented != expected {
        return Err(
            "observation does not exactly match the published frontier and selection".into(),
        );
    }
    writeln!(
        out, r#"{{"scope":"neutral-historical-render-frame-verification-v1","exact":true,"tick":{},"rows":{},"bytes":{}}}"#,
        frame.tick, frame.agents.len(), expected.len(),
    ).map_err(fail)
}

fn describe_admission_preview(
    out: &mut impl Write,
    owner: &NavigationSession,
    layout: HistoricalLayout,
    id: u32,
    destination: [f64; 2],
) -> Result<(), String> {
    let report = owner.preview_admission(id, destination).map_err(fail)?;
    let names = layout
        .places()
        .iter()
        .filter(|place| place.default_capacity.is_some())
        .map(|place| place.id)
        .collect::<Vec<_>>();
    writeln!(
        out,
        "scope\tneutral-historical-admission-preview-v1\t{}",
        layout_label(layout)
    )
    .map_err(fail)?;
    writeln!(
        out,
        "frontier\t{}\t{}",
        report.ticks,
        if report.blocks.is_empty() {
            "clear"
        } else {
            "blocked"
        }
    )
    .map_err(fail)?;
    for item in report.blocks {
        let name = names.get(item.place).ok_or("unknown building index")?;
        let reason = match item.reason {
            EntryBlockReason::Closed => "closed",
            EntryBlockReason::AtCapacity => "at-capacity",
            EntryBlockReason::BehindQueue => "behind-queue",
        };
        writeln!(out, "gate\t{name}\t{reason}").map_err(fail)?;
    }
    Ok(())
}

fn describe_admission(
    out: &mut impl Write,
    owner: &NavigationSession,
    layout: HistoricalLayout,
    threshold: f64,
) -> Result<(), String> {
    let report = owner.admission_snapshot(threshold).map_err(fail)?;
    let names = layout
        .places()
        .iter()
        .filter(|place| place.default_capacity.is_some())
        .map(|place| place.id)
        .collect::<Vec<_>>();
    writeln!(
        out,
        "scope\tneutral-historical-admission-report-v1\t{}",
        layout_label(layout)
    )
    .map_err(fail)?;
    writeln!(
        out,
        "frontier\t{}\t{}\t{threshold}",
        report.ticks, report.time
    )
    .map_err(fail)?;
    for item in report.buildings {
        let name = names.get(item.place).ok_or("unknown building index")?;
        let load = item.load;
        let waiting = item.waiting;
        writeln!(
            out,
            "place\t{name}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            load.occupants,
            load.capacity,
            load.over_capacity,
            waiting.waiting,
            waiting.oldest_seconds,
            waiting.mean_seconds,
            waiting.overdue
        )
        .map_err(fail)?;
    }
    Ok(())
}

fn describe_admission_batch(
    input: impl Read,
    out: &mut impl Write,
    owner: &NavigationSession,
    layout: HistoricalLayout,
) -> Result<(), String> {
    const CAP: usize = 1024;
    let mut buffer = String::new();
    input
        .take((CAP + 1) as u64)
        .read_to_string(&mut buffer)
        .map_err(fail)?;
    if buffer.len() > CAP || !buffer.is_ascii() || !buffer.ends_with('\n') {
        return Err("expected a bounded newline-terminated threshold list".into());
    }
    let thresholds = buffer
        .lines()
        .map(value::<f64>)
        .collect::<Result<Vec<_>, _>>()?;
    let reports = owner.admission_snapshot_batch(&thresholds).map_err(fail)?;
    let first = reports.first().ok_or("missing admission report")?;
    let names = layout
        .places()
        .iter()
        .filter(|place| place.default_capacity.is_some())
        .map(|place| place.id)
        .collect::<Vec<_>>();
    let mut response = Vec::new();
    write!(
        response,
        r#"{{"scope":"neutral-historical-admission-batch-v1","ticks":{},"time":{},"reports":["#,
        first.ticks, first.time
    )
    .map_err(fail)?;
    for (index, (&threshold, report)) in thresholds.iter().zip(&reports).enumerate() {
        if index != 0 {
            response.push(b',');
        }
        write!(response, r#"{{"threshold":{threshold},"buildings":["#).map_err(fail)?;
        for (row, item) in report.buildings.iter().enumerate() {
            if row != 0 {
                response.push(b',');
            }
            let name = names.get(item.place).ok_or("unknown building index")?;
            let load = item.load;
            let wait = item.waiting;
            write!(response,
                r#"{{"id":"{name}","waiting":{},"oldestSeconds":{},"meanSeconds":{},"overdue":{},"available":{}}}"#,
                wait.waiting, wait.oldest_seconds, wait.mean_seconds, wait.overdue,
                load.capacity.saturating_sub(load.occupants)
            ).map_err(fail)?;
        }
        response.extend_from_slice(b"]}");
    }
    response.extend_from_slice(b"]}\n");
    out.write_all(&response).map_err(fail)
}

fn travel_preview(
    layout: HistoricalLayout,
    source: &OsString,
    resident: &OsString,
    elapsed: &OsString,
) -> Result<NavigationTravelPreview, String> {
    let (resident, elapsed) = travel_inputs(resident, elapsed)?;
    let owner = NavigationSession::open_historical(Path::new(source), layout).map_err(fail)?;
    owner.preview_travel(resident, &elapsed).map_err(fail)
}

fn projected_travel_preview(
    projection: ProjectedCut,
    resident: &OsString,
    elapsed: &OsString,
) -> Result<NavigationTravelPreview, String> {
    let (resident, elapsed) = travel_inputs(resident, elapsed)?;
    NavigationSession::preview_projected_cut(
        &projection.setup,
        projection.cut,
        projection.speed,
        projection.weather,
        resident,
        &elapsed,
    )
    .map_err(fail)
}

fn travel_inputs(resident: &OsString, elapsed: &OsString) -> Result<(u32, Vec<u16>), String> {
    let resident = value(resident.to_str().ok_or("invalid resident ID")?)?;
    let elapsed = elapsed
        .to_str()
        .filter(|s| s.len() <= 5 * MAX_TRAVEL_PREVIEW_INPUTS)
        .ok_or("invalid elapsed series")?;
    let elapsed = elapsed
        .split(',')
        .map(|term| {
            let n: u16 = value(term)?;
            if n.to_string() != term {
                return Err("invalid elapsed series".to_string());
            }
            Ok(n)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((resident, elapsed))
}

fn verify_preview(
    out: &mut impl Write,
    candidate: &NavigationSession,
    preview: &NavigationTravelPreview,
) -> Result<(), String> {
    if !candidate.matches_travel_preview(preview) {
        return Err("published navigation state does not match preview".into());
    }
    writeln!(
        out,
        "scope\tneutral-historical-travel-preview-verification-v1\tmatched"
    )
    .map_err(fail)
}

fn describe_travel_preview(
    out: &mut impl Write,
    preview: &NavigationTravelPreview,
) -> Result<(), String> {
    let mut buffer = Vec::new();
    writeln!(
        buffer,
        "scope\tneutral-historical-travel-preview-v1\tpaused\t{}",
        u8::from(preview.paused)
    )
    .map_err(fail)?;
    for (index, point) in preview.points.iter().enumerate() {
        let row = &point.resident;
        write!(
            buffer,
            "sample\t{index}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            point.tick,
            point.time,
            point.debt_ms,
            row.id,
            row.position[0],
            row.position[1],
            row.goal[0],
            row.goal[1],
            row.last_update,
            u8::from(row.moving),
            row.route_count,
            row.route_cursor,
        )
        .map_err(fail)?;
        for node in row.route_nodes {
            write!(buffer, "\t{node}").map_err(fail)?;
        }
        buffer.push(b'\n');
    }
    out.write_all(&buffer).map_err(fail)
}

fn observe_travel(
    input: impl Read,
    out: &mut impl Write,
    layout: HistoricalLayout,
) -> Result<(), String> {
    const CAP: usize = 256 * 1024;
    let mut buffer = String::new();
    input
        .take(CAP as u64 + 1)
        .read_to_string(&mut buffer)
        .map_err(fail)?;
    if buffer.len() > CAP || !buffer.ends_with('\n') {
        return Err("expected bounded newline-terminated observation rows".into());
    }
    let mut tracker = TravelObserver::default();
    let mut identity = None;
    let mut tick = None;
    let mut frames = 0;
    for line in buffer.lines() {
        let (file, selection) = line.split_once('\t').ok_or("expected FILE<TAB>SELECTION")?;
        if frames >= MAX_TRAVEL_FRAMES || file.is_empty() || file.chars().any(char::is_control) {
            return Err("invalid travel observation row".into());
        }
        let ids = if selection == "-" {
            Vec::new()
        } else {
            let parsed = selection
                .split(',')
                .take(usize::from(MAX_POPULATION) + 1)
                .map(|term| {
                    if term.is_empty() || !term.bytes().all(|b| b.is_ascii_digit()) {
                        return Err("invalid ID selection".into());
                    }
                    value(term)
                })
                .collect::<Result<Vec<u32>, String>>()?;
            if parsed.len() > usize::from(MAX_POPULATION) {
                return Err("observation selection exceeds population bound".into());
            }
            parsed
        };
        let session = NavigationSession::open_historical(Path::new(file), layout).map_err(fail)?;
        let current_identity = session.historical_identity();
        let checkpoint = session.navigation_cut().map_err(fail)?;
        if identity.is_some_and(|expected| expected != current_identity)
            || tick.is_some_and(|previous| checkpoint.tick < previous)
        {
            return Err("incompatible observation frontier".into());
        }
        let frame = TravelFrame::project(&checkpoint, &ids).map_err(fail)?;
        tracker.observe(&frame).map_err(fail)?;
        frames += 1;
        identity = Some(current_identity);
        tick = Some(checkpoint.tick);
    }
    if frames == 0 {
        return Err("an observation needs a published frame".into());
    }
    let summary = tracker.summary();
    writeln!(
        out,
        r#"{{"scope":"neutral-historical-travel-observation-v1","frames":{},"active":{},"unchangedWithoutUpdate":{},"unchangedWithUpdate":{},"longestObservedSeconds":{},"endedEpisodes":{},"endedEpisodesAtLeast300Seconds":{}}}"#,
        frames, summary.active, summary.unchanged_without_update, summary.unchanged_with_update,
        summary.longest_observed_seconds, summary.ended_episodes, summary.ended_episodes_at_least_300_seconds,
    ).map_err(fail)
}

fn open_known(path: &Path) -> Result<(HistoricalLayout, NavigationSession), String> {
    for layout in [HistoricalLayout::Base, HistoricalLayout::EastMarket] {
        if let Ok(session) = NavigationSession::open_historical(path, layout) {
            return Ok((layout, session));
        }
    }
    Err("not a published navigation state on a supported historical geometry".into())
}

struct ProjectedCut {
    layout: HistoricalLayout,
    setup: NavigationSetup,
    cut: NavigationCheckpoint,
    speed: NavigationSpeed,
    weather: Weather,
}

fn parse(input: impl Read) -> Result<ProjectedCut, String> {
    let mut buffer = String::new();
    input
        .take((LIMIT + 1) as u64)
        .read_to_string(&mut buffer)
        .map_err(fail)?;
    if buffer.len() > LIMIT || !buffer.is_ascii() || !buffer.ends_with('\n') {
        return Err("expected bounded newline-terminated ASCII".into());
    }
    let mut lines = buffer.lines();
    if lines.next() != Some("SM-LEGACY-NAVIGATION-V1") {
        return Err("unknown navigation projection header".into());
    }
    let mut header = lines
        .next()
        .ok_or("navigation frontier required")?
        .split('\t');
    if header.next() != Some("cut") {
        return Err("select the known historical layout explicitly".into());
    }
    let layout = known_layout(header.next())?;
    let count: u16 = next(&mut header)?;
    let seed: u32 = next(&mut header)?;
    let time = next(&mut header)?;
    let tick = next(&mut header)?;
    let paused = flag(&mut header)?;
    let speed = NavigationSpeed::from_historical_factor(next(&mut header)?)
        .ok_or("unsupported saved navigation speed")?;
    let weather = next(&mut header)?;
    let observer = [next(&mut header)?, next(&mut header)?];
    if !(1..=MAX_POPULATION).contains(&count) || header.next().is_some() {
        return Err("invalid bounded navigation frontier".into());
    }
    let setup = NavigationSetup::historical(layout, count, seed);
    let mut agents = Vec::with_capacity(usize::from(count));
    let mut closed_edges = Vec::new();
    let mut admission = AdmissionCheckpoint::default();
    let mut waits = 0;
    for line in lines {
        let mut row = line.split('\t');
        match row.next() {
            Some("resident") if agents.len() < usize::from(count) => {
                let id = next(&mut row)?;
                if id != agents.len() as u32 + 1 {
                    return Err("resident IDs must match the stable roster".into());
                }
                let position = [next(&mut row)?, next(&mut row)?];
                let goal = [next(&mut row)?, next(&mut row)?];
                let last_update = next(&mut row)?;
                let moving = flag(&mut row)?;
                let route_count = next(&mut row)?;
                let route_cursor = next(&mut row)?;
                let mut route_nodes = [0; ROUTE_CAP];
                for entry in &mut route_nodes {
                    *entry = next(&mut row)?;
                }
                agents.push(NavigationRow {
                    id,
                    position,
                    goal,
                    last_update,
                    moving,
                    route_count,
                    route_cursor,
                    route_nodes,
                });
            }
            Some("closed")
                if agents.len() == usize::from(count)
                    && admission.capacity_overrides.is_empty()
                    && admission.queues.is_empty()
                    && closed_edges.len() < ROAD_EDGES.len() =>
            {
                let pair = (next(&mut row)?, next(&mut row)?);
                if pair.0 >= pair.1 || closed_edges.last().is_some_and(|&last| last >= pair) {
                    return Err("closed edges must be canonical and increasing".into());
                }
                closed_edges.push(pair);
            }
            Some("limit") if agents.len() == usize::from(count) && admission.queues.is_empty() => {
                let place = place_id(row.next(), layout)?;
                if admission
                    .capacity_overrides
                    .last()
                    .is_some_and(|&(last, _)| last >= place)
                {
                    return Err("capacity edits must be canonical and increasing".into());
                }
                admission.capacity_overrides.push((place, next(&mut row)?));
            }
            Some("wait") if agents.len() == usize::from(count) && waits < MAX_WAIT_ROWS => {
                let place = place_id(row.next(), layout)?;
                if admission
                    .queues
                    .last()
                    .is_none_or(|(last, _)| *last < place)
                {
                    admission.queues.push((place, Vec::new()));
                }
                let (last, queue) = admission.queues.last_mut().expect("queue just selected");
                if *last != place || queue.len() == usize::from(count) {
                    return Err("wait rows must be grouped by increasing place".into());
                }
                queue.push(Request {
                    id: next(&mut row)?,
                    first: next(&mut row)?,
                    last: next(&mut row)?,
                });
                waits += 1;
            }
            _ => return Err("invalid or out-of-order navigation row".into()),
        }
        if row.next().is_some() {
            return Err("unexpected extra navigation field".into());
        }
    }
    if agents.len() != usize::from(count) {
        return Err("projection lacks the declared stable roster".into());
    }
    let roads = RoadClosureCheckpoint {
        version: ROAD_CLOSURE_VERSION,
        closed_edges,
    };
    let cut = NavigationCheckpoint {
        version: NAVIGATION_CHECKPOINT_VERSION,
        time,
        tick,
        paused,
        observer,
        configured_places: setup.places.clone(),
        infrastructure: (roads, admission),
        agents,
    };
    Ok(ProjectedCut {
        layout,
        setup,
        cut,
        speed,
        weather,
    })
}

fn read_receipt_queries(input: impl Read) -> Result<String, String> {
    const MAX_RECEIPT_QUERY_BYTES: usize = 32 * 1024;
    let mut buffer = String::new();
    input
        .take(MAX_RECEIPT_QUERY_BYTES as u64 + 1)
        .read_to_string(&mut buffer)
        .map_err(fail)?;
    if buffer.len() > MAX_RECEIPT_QUERY_BYTES || !buffer.is_ascii() || !buffer.ends_with('\n') {
        return Err("expected a bounded newline-terminated ASCII receipt list".into());
    }
    Ok(buffer)
}

fn read_frontier_queries(
    input: impl Read,
    layout: HistoricalLayout,
) -> Result<Vec<NavigationFrontierQuery>, String> {
    let input = read_receipt_queries(input)?;
    input[..input.len() - 1]
        .split('\n')
        .map(|row| {
            let (resident, place) = row.split_once('\t').ok_or("expected resident and place")?;
            if place.contains('\t') {
                return Err("unexpected frontier field".into());
            }
            Ok(NavigationFrontierQuery {
                resident: value(resident)?,
                place: u16::try_from(place_id(Some(place), layout)?).map_err(fail)?,
            })
        })
        .collect()
}

fn describe_frontier(
    out: &mut impl Write,
    layout: HistoricalLayout,
    outcome: Option<&'static str>,
    report: &NavigationFrontierReport,
) -> Result<(), String> {
    let scope = if outcome.is_some() {
        "neutral-historical-navigation-frontier-pair-step-v1"
    } else {
        "neutral-historical-navigation-frontier-v1"
    };
    write!(out, r#"{{"scope":"{scope}","#).map_err(fail)?;
    if let Some(value) = outcome {
        write!(out, r#""outcome":"{value}","#).map_err(fail)?;
    }
    write!(
        out,
        r#""geometry":"{}","tick":{},"time":{},"rows":["#,
        layout_label(layout),
        report.tick,
        report.time
    )
    .map_err(fail)?;
    for (index, row) in report.rows.iter().enumerate() {
        if index > 0 {
            write!(out, ",").map_err(fail)?;
        }
        write!(
            out,
            concat!(
                r#"{{"resident":{},"place":{},"x":{},"y":{},"routeCursor":{},"routeCount":{},"#,
                r#""capacity":{},"occupants":{},"overCapacity":{},"waiting":{}}}"#
            ),
            row.query.resident,
            row.query.place,
            row.position[0],
            row.position[1],
            row.route_cursor,
            row.route_count,
            row.load.capacity,
            row.load.occupants,
            row.load.over_capacity,
            row.waiting
        )
        .map_err(fail)?;
    }
    writeln!(out, "]}}").map_err(fail)
}

fn parse_observed_step_query(
    row: &str,
    layout: HistoricalLayout,
) -> Result<ObservedStepQuery<'_>, String> {
    let mut fields = row.split('\t');
    let key = fields.next().ok_or("missing receipt key")?;
    let tick = value(fields.next().ok_or("missing expected tick")?)?;
    let rate = value(fields.next().ok_or("missing expected rate")?)?;
    let speed =
        NavigationSpeed::from_historical_factor(rate).ok_or("unsupported navigation speed")?;
    let resident = value(fields.next().ok_or("missing resident ID")?)?;
    let place = u16::try_from(place_id(fields.next(), layout)?).map_err(fail)?;
    if fields.next().is_some() {
        return Err("unexpected observed step field".into());
    }
    Ok(ObservedStepQuery {
        key,
        expected_tick: tick,
        expected_speed: speed,
        resident,
        place,
    })
}

fn parse_control_receipt_row(row: &str) -> Result<(&str, HistoricalControlQuery), String> {
    let mut fields = row.split('\t');
    let kind = fields.next();
    let key = fields.next().ok_or("missing control receipt key")?;
    let query = match kind {
        Some("road") => {
            let a = next(&mut fields)?;
            let b = next(&mut fields)?;
            let closed = match fields.next() {
                Some("open") => false,
                Some("closed") => true,
                _ => return Err("expected open or closed".into()),
            };
            let tick = next(&mut fields)?;
            HistoricalControlQuery::Road { a, b, closed, tick }
        }
        Some("observer") => {
            let point = [next(&mut fields)?, next(&mut fields)?];
            let tick = next(&mut fields)?;
            HistoricalControlQuery::Observer { point, tick }
        }
        _ => return Err("expected a road or observer receipt query".into()),
    };
    if fields.next().is_some() {
        return Err("unexpected control receipt field".into());
    }
    Ok((key, query))
}

fn write_control_receipts(
    mut out: impl Write,
    results: &[HistoricalControlReceipt],
) -> Result<(), String> {
    let mut buffer = Vec::new();
    write!(
        buffer,
        r#"{{"scope":"neutral-navigation-control-receipts-v1","published":false,"results":["#
    )
    .map_err(fail)?;
    for (index, result) in results.iter().enumerate() {
        if index != 0 {
            buffer.push(b',');
        }
        match result {
            HistoricalControlReceipt::Road(reply) => write!(buffer,
                r#"{{"outcome":"matched","kind":"road","endpoints":[{},{}],"closed":{},"changed":{},"replanned":{},"world_tick":{}}}"#,
                reply.endpoints.0, reply.endpoints.1, reply.closed, reply.changed, reply.replanned, reply.world_tick),
            HistoricalControlReceipt::Observer(reply) => write!(buffer,
                r#"{{"outcome":"matched","kind":"observer","point":[{},{}],"world_tick":{}}}"#,
                reply.point[0], reply.point[1], reply.world_tick),
            HistoricalControlReceipt::Conflict => write!(buffer,r#"{{"outcome":"conflict"}}"#),
            HistoricalControlReceipt::UnknownOrEvicted =>
                write!(buffer,r#"{{"outcome":"unknown-or-evicted"}}"#),
        }.map_err(fail)?;
    }
    buffer.extend_from_slice(b"]}\n");
    out.write_all(&buffer).map_err(fail)
}

fn write_destination_receipts(
    mut out: impl Write,
    results: &[HistoricalDestinationReceipt],
) -> Result<(), String> {
    let mut buffer = Vec::new();
    write!(
        buffer,
        r#"{{"scope":"neutral-navigation-destination-receipts-v1","published":false,"results":["#
    )
    .map_err(fail)?;
    for (index, result) in results.iter().enumerate() {
        if index != 0 {
            buffer.push(b',');
        }
        match result {
            HistoricalDestinationReceipt::Matched(reply) => write!(
                buffer,
                r#"{{"outcome":"matched","resident_id":{},"goal":[{},{}],"world_tick":{}}}"#,
                reply.resident_id, reply.goal[0], reply.goal[1], reply.world_tick
            ),
            HistoricalDestinationReceipt::Conflict => write!(buffer, r#"{{"outcome":"conflict"}}"#),
            HistoricalDestinationReceipt::UnknownOrEvicted => {
                write!(buffer, r#"{{"outcome":"unknown-or-evicted"}}"#)
            }
        }
        .map_err(fail)?;
    }
    buffer.extend_from_slice(b"]}\n");
    out.write_all(&buffer).map_err(fail)
}

fn write_receipt_queries(
    mut out: impl Write,
    results: &[HistoricalAdvanceReceipt],
) -> Result<(), String> {
    write!(
        out,
        r#"{{"scope":"historical-navigation-advance-receipts-v2","results":["#
    )
    .map_err(fail)?;
    for (index, result) in results.iter().enumerate() {
        if index != 0 {
            write!(out, ",").map_err(fail)?;
        }
        match result {
            HistoricalAdvanceReceipt::Matched { world_tick, ticks } => write!(out,
                r#"{{"index":{index},"outcome":"matched","world_tick":{world_tick},"ticks":{ticks}}}"#),
            HistoricalAdvanceReceipt::Conflict => write!(out,
                r#"{{"index":{index},"outcome":"conflict"}}"#),
            HistoricalAdvanceReceipt::UnknownOrEvicted => write!(out,
                r#"{{"index":{index},"outcome":"unknown-or-evicted"}}"#),
        }.map_err(fail)?;
    }
    writeln!(out, "]}}").map_err(fail)
}

fn pause_action(requested: &OsString) -> Result<bool, String> {
    match requested.to_str() {
        Some("pause") => Ok(true),
        Some("resume") => Ok(false),
        _ => Err("expected explicit pause or resume".into()),
    }
}

fn known_layout(token: Option<&str>) -> Result<HistoricalLayout, String> {
    match token {
        Some("base") => Ok(HistoricalLayout::Base),
        Some("east") => Ok(HistoricalLayout::EastMarket),
        _ => Err("unknown historical layout".into()),
    }
}

fn layout_label(layout: HistoricalLayout) -> &'static str {
    match layout {
        HistoricalLayout::Base => "base",
        HistoricalLayout::EastMarket => "east",
    }
}

fn recovery_status(status: TypedRecoveryFile) -> &'static str {
    match status {
        TypedRecoveryFile::ValidState => "valid-navigation-v2",
        TypedRecoveryFile::RejectedState => "incompatible-navigation-v2",
        TypedRecoveryFile::UnsupportedV1 => "unsupported-unchecked-v1",
        TypedRecoveryFile::Missing => "missing",
        TypedRecoveryFile::InvalidEnvelope => "invalid-envelope",
        TypedRecoveryFile::NotRegularFile => "not-regular-file",
        TypedRecoveryFile::Unreadable => "unreadable",
    }
}

fn place_id(field: Option<&str>, layout: HistoricalLayout) -> Result<usize, String> {
    field
        .and_then(|id| layout.admission_index(id))
        .ok_or_else(|| "unknown admission place".into())
}

fn describe(
    out: &mut impl Write,
    session: &NavigationSession,
    layout: HistoricalLayout,
) -> Result<(), String> {
    let state = session.status().map_err(fail)?;
    let cut = session.navigation_cut().map_err(fail)?;
    let (n, seed) = session.historical_identity();
    let place_names: Vec<_> = layout
        .places()
        .iter()
        .filter(|p| p.default_capacity.is_some())
        .map(|p| p.id)
        .collect();
    let [x, y] = cut.observer;
    let name = layout_label(layout);
    writeln!(out, "scope\tlegacy-{name}-navigation-cut").map_err(fail)?;
    writeln!(
        out,
        "cut\t{name}\t{n}\t{seed}\t{}\t{}\t{}\t{}\t{}\t{x}\t{y}",
        cut.time,
        cut.tick,
        u8::from(state.paused),
        state.speed.multiplier(),
        state.weather.historical_label()
    )
    .map_err(fail)?;
    for resident in cut.agents {
        write!(
            out,
            "resident\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            resident.id,
            resident.position[0],
            resident.position[1],
            resident.goal[0],
            resident.goal[1],
            resident.last_update,
            u8::from(resident.moving),
            resident.route_count,
            resident.route_cursor,
        )
        .and_then(|()| {
            for node in resident.route_nodes {
                write!(out, "\t{node}")?;
            }
            writeln!(out)
        })
        .map_err(fail)?;
    }
    for (a, b) in cut.infrastructure.0.closed_edges {
        writeln!(out, "closed\t{a}\t{b}").map_err(fail)?;
    }
    for (id, cap) in cut.infrastructure.1.capacity_overrides {
        writeln!(out, "limit\t{}\t{cap}", place_names[id]).map_err(fail)?;
    }
    for (id, requests) in cut.infrastructure.1.queues {
        for request in requests {
            writeln!(
                out,
                "wait\t{}\t{}\t{}\t{}",
                place_names[id], request.id, request.first, request.last
            )
            .map_err(fail)?;
        }
    }
    Ok(())
}

fn flag(tokens: &mut std::str::Split<'_, char>) -> Result<bool, String> {
    match tokens.next() {
        Some("0") => Ok(false),
        Some("1") => Ok(true),
        _ => Err("expected a binary flag".into()),
    }
}

fn next<T: FromStr>(tokens: &mut std::str::Split<'_, char>) -> Result<T, String> {
    value(tokens.next().ok_or("missing navigation field")?)
}

fn value<T: FromStr>(token: &str) -> Result<T, String> {
    token.parse().map_err(|_| "invalid navigation value".into())
}

fn fail(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
