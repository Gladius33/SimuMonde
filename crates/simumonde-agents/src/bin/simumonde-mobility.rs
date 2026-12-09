//! Navigation-only native demonstration of the scheduled mobility world.

#[cfg(feature = "navigation")]
fn main() -> std::process::ExitCode {
    use std::io::Write;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let result = demo::run(&args, std::io::BufWriter::new(std::io::stdout().lock()));
    if let Err(message) = result {
        let _ = writeln!(std::io::stderr().lock(), "{message}");
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}

#[cfg(not(feature = "navigation"))]
fn main() -> std::process::ExitCode {
    eprintln!("simumonde-mobility requires the navigation feature");
    std::process::ExitCode::FAILURE
}

#[cfg(feature = "navigation")]
#[path = "support/navigation_demo_setup.rs"]
mod navigation_demo_setup;

#[cfg(feature = "navigation")]
#[path = "support/navigation_sample.rs"]
mod navigation_sample;

#[cfg(feature = "navigation")]
mod demo {
    use super::navigation_demo_setup::{DEFAULT_POPULATION, SEED, population_arg, setup};
    use simumonde_agents::mobility::MobilityWorld;
    use simumonde_agents::mobility_observation::observe_mobility;
    use simumonde_agents::navigation_session::{NavigationSession, NavigationSpeed};
    use simumonde_agents::road::RoadNetwork;
    use simumonde_core::command_transaction::CommandOutcome;
    use std::ffi::OsString;
    use std::io::Write;
    use std::path::Path;

    const USAGE: &str = "Usage:\n  simumonde-mobility run <ticks>\n  simumonde-mobility resume <ticks> <checkpoint-after>\n  simumonde-mobility save <checkpoint> <ticks>\n  simumonde-mobility resume-file <checkpoint> <additional-ticks>\n  simumonde-mobility frames <ticks>\n  simumonde-mobility sample-position <older.smcfrm> <newer.smcfrm> <phase> <resident-id> <seconds>\n  simumonde-mobility session-init <checkpoint>\n  simumonde-mobility session-status <checkpoint>\n  simumonde-mobility session-speed <checkpoint> <receipt-key> <1|2|4|8>\n  simumonde-mobility session-advance <checkpoint> <receipt-key> <elapsed-ms>\n  simumonde-mobility session-road <checkpoint> <receipt-key> <a> <b> <close|open>\n  simumonde-mobility session-route <checkpoint> <from> <to>\n\n1..=1000 ticks, 1.5 simulated seconds per tick. Output: TSV trajectory. resume restores an in-memory checkpoint. save replaces the selected checkpoint file. resume-file emits only additional TSV rows, without a header. frames emits binary V1 observation records instead of TSV. session commands use a separate transactional checkpoint format and emit JSON. Append [--population N] to any session command (1..=1024, default 4); use the same N on every open.";
    const AGENTS: usize = DEFAULT_POPULATION as usize;
    const STEP: f64 = 0.125;

    enum Mode<'a> {
        Run,
        Frames,
        Split(u32),
        Save(&'a Path),
        Recover(&'a Path),
    }

    fn bounded_ticks(value: &OsString) -> Option<u32> {
        value
            .to_str()?
            .parse()
            .ok()
            .filter(|n| (1..=1000).contains(n))
    }

    pub fn run(args: &[OsString], mut output: impl Write) -> Result<(), String> {
        if let [command, rest @ ..] = args
            && command == "sample-position"
        {
            let response = super::navigation_sample::run(rest)?;
            return output
                .write_all(response.as_bytes())
                .and_then(|()| output.flush())
                .map_err(fail);
        }

        if let [command, ..] = args
            && matches!(
                command.to_str(),
                Some(
                    "session-init"
                        | "session-status"
                        | "session-speed"
                        | "session-advance"
                        | "session-road"
                        | "session-route"
                )
            )
        {
            return session_command(args, output);
        }

        let ticks_from = |value| bounded_ticks(value).ok_or("ticks must be in 1..=1000");
        let (mode, ticks) = match args {
            [help] if help == "-h" || help == "--help" => {
                return writeln!(output, "{USAGE}")
                    .and_then(|()| output.flush())
                    .map_err(fail);
            }
            [command, ticks] if command == "run" => (Mode::Run, ticks_from(ticks)?),
            [command, ticks] if command == "frames" => (Mode::Frames, ticks_from(ticks)?),
            [command, ticks, split] if command == "resume" => {
                let ticks = ticks_from(ticks)?;
                let split = bounded_ticks(split)
                    .filter(|n| *n < ticks)
                    .ok_or("checkpoint-after must be positive and smaller than ticks")?;
                (Mode::Split(split), ticks)
            }
            [command, path, ticks] if command == "save" => {
                (Mode::Save(Path::new(path)), ticks_from(ticks)?)
            }
            [command, path, ticks] if command == "resume-file" => {
                (Mode::Recover(Path::new(path)), ticks_from(ticks)?)
            }
            _ => return Err(USAGE.to_owned()),
        };

        let (setup, start) = setup(DEFAULT_POPULATION)?;
        let [x, y] = start.map(f64::from);
        let fresh = || {
            MobilityWorld::new(AGENTS, SEED, RoadNetwork::default(), &setup.places).map_err(fail)
        };
        let mut world = fresh()?;
        let mut trajectory = Vec::new();
        if let Mode::Recover(path) = mode {
            world
                .recover_navigation_file(path)
                .map_err(|error| format!("cannot resume navigation checkpoint: {error:?}"))?;
            if world.navigation_checkpoint().paused {
                return Err("cannot resume a paused checkpoint in this demo".to_owned());
            }
        } else {
            world.set_observer([x, y]).map_err(fail)?;
            world
                .set_goal(0, [start[0] + 30.0, start[1]])
                .map_err(fail)?;
            if !matches!(mode, Mode::Frames) {
                writeln!(
                    trajectory,
                    "tick\tsim_time_s\tagent_0_x\tagent_0_y\tmoving\tat_goal\thome_occupants"
                )
                .map_err(fail)?;
            }
            emit_mode(&mut trajectory, &world, &mode)?;
        }
        for tick in 1..=ticks {
            world.step(STEP, 1.0).map_err(fail)?;
            if matches!(mode, Mode::Split(split) if split == tick) {
                let saved = world.navigation_checkpoint();
                let mut restored = fresh()?;
                restored
                    .restore_navigation_checkpoint(&saved)
                    .map_err(fail)?;
                world = restored;
            }
            emit_mode(&mut trajectory, &world, &mode)?;
        }
        if let Mode::Save(path) = mode {
            world
                .save_navigation_file(path)
                .map_err(|error| format!("cannot save navigation checkpoint: {error:?}"))?;
        }
        output
            .write_all(&trajectory)
            .and_then(|()| output.flush())
            .map_err(fail)
    }

    fn road_node(input: &OsString) -> Result<u8, &'static str> {
        input
            .to_str()
            .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|value| value.parse::<u8>().ok())
            .ok_or("road node must be an integer in 0..=255")
    }

    fn session_command(args: &[OsString], mut output: impl Write) -> Result<(), String> {
        let (args, count) = match args {
            [session @ .., flag, value] if flag == "--population" => {
                (session, population_arg(value)?)
            }
            _ => (args, DEFAULT_POPULATION),
        };
        let (setup, start) = setup(count)?;
        let mut reply = Vec::new();
        match args {
            [command, path] if command == "session-init" || command == "session-status" => {
                let path = Path::new(path);
                let session = if command == "session-init" {
                    NavigationSession::create(
                        path,
                        setup,
                        start.map(f64::from),
                        &[(0, [start[0] + 30.0, start[1]])],
                    )
                } else {
                    NavigationSession::open(path, setup)
                }
                .map_err(fail)?;
                let status = session.status().map_err(fail)?;
                write!(
                    reply,
                    r#"{{"tick":{},"sim_time_s":{},"debt_ms":{},"agents":["#,
                    status.frame.tick, status.frame.time_seconds, status.clock.debt_ms
                )
                .map_err(fail)?;
                for (i, a) in status.frame.agents.iter().enumerate() {
                    if i != 0 {
                        reply.push(b',');
                    }
                    write!(
                        reply,
                        r#"{{"id":{},"x":{},"y":{},"moving":{},"at_goal":{}}}"#,
                        a.id, a.x, a.y, a.moving, a.at_goal
                    )
                    .map_err(fail)?;
                }
                writeln!(reply, r#"],"speed":{}}}"#, status.speed.multiplier()).map_err(fail)?;
            }
            [command, path, key, rate] if command == "session-speed" => {
                let key = key.to_str().ok_or("receipt key must be ASCII")?;
                let rate = match rate.to_str() {
                    Some("1") => NavigationSpeed::Normal,
                    Some("2") => NavigationSpeed::Double,
                    Some("4") => NavigationSpeed::Quadruple,
                    Some("8") => NavigationSpeed::Octuple,
                    _ => return Err("speed must be 1, 2, 4 or 8".to_owned()),
                };
                let mut session = NavigationSession::open(Path::new(path), setup).map_err(fail)?;
                let (outcome, speed) = match session.set_speed(key, rate).map_err(fail)? {
                    CommandOutcome::Applied(speed) => ("applied", speed),
                    CommandOutcome::Replayed(speed) => ("replayed", speed),
                };
                writeln!(
                    reply,
                    r#"{{"outcome":"{outcome}","speed":{}}}"#,
                    speed.multiplier()
                )
                .map_err(fail)?;
            }
            [command, path, key, elapsed] if command == "session-advance" => {
                let key = key.to_str().ok_or("receipt key must be ASCII")?;
                let elapsed = elapsed
                    .to_str()
                    .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|value| value.parse::<u16>().ok())
                    .filter(|value| *value <= 1000)
                    .ok_or("elapsed-ms must be an integer in 0..=1000")?;
                let mut session = NavigationSession::open(Path::new(path), setup).map_err(fail)?;
                let (outcome, result) = match session.advance(key, elapsed).map_err(fail)? {
                    CommandOutcome::Applied(result) => ("applied", result),
                    CommandOutcome::Replayed(result) => ("replayed", result),
                };
                writeln!(
                    reply,
                    r#"{{"outcome":"{outcome}","ticks":{},"world_tick":{}}}"#,
                    result.ticks, result.world_tick
                )
                .map_err(fail)?;
            }
            [command, path, key, a, b, action] if command == "session-road" => {
                let key = key.to_str().ok_or("receipt key must be ASCII")?;
                let (a, b) = (road_node(a)?, road_node(b)?);
                let closed = match action.to_str() {
                    Some("close") => true,
                    Some("open") => false,
                    _ => return Err("road action must be close or open".to_owned()),
                };
                let mut session = NavigationSession::open(Path::new(path), setup).map_err(fail)?;
                let (outcome, result) = match session.edit_road(key, a, b, closed).map_err(fail)? {
                    CommandOutcome::Applied(result) => ("applied", result),
                    CommandOutcome::Replayed(result) => ("replayed", result),
                };
                writeln!(reply, r#"{{"outcome":"{outcome}","edge":[{},{}],"closed":{},"changed":{},"replanned":{},"world_tick":{}}}"#,
                    result.endpoints.0, result.endpoints.1, result.closed, result.changed, result.replanned, result.world_tick)
                    .map_err(fail)?;
            }
            [command, path, from, to] if command == "session-route" => {
                let (from, to) = (road_node(from)?, road_node(to)?);
                let session = NavigationSession::open(Path::new(path), setup).map_err(fail)?;
                let status = session.observe_road(from, to).map_err(fail)?;
                write!(
                    reply,
                    r#"{{"world_tick":{},"closed_edges":["#,
                    status.world_tick
                )
                .map_err(fail)?;
                for (i, (a, b)) in status.closed_edges.iter().enumerate() {
                    if i != 0 {
                        reply.push(b',');
                    }
                    write!(reply, "[{a},{b}]").map_err(fail)?;
                }
                writeln!(reply, r#"],"route":{:?}}}"#, status.route).map_err(fail)?;
            }
            _ => return Err(USAGE.to_owned()),
        }
        output
            .write_all(&reply)
            .and_then(|()| output.flush())
            .map_err(fail)
    }

    fn emit_mode(
        output: &mut impl Write,
        world: &MobilityWorld,
        mode: &Mode<'_>,
    ) -> Result<(), String> {
        if matches!(mode, Mode::Frames) {
            observe_mobility(world).write_to(output).map_err(fail)
        } else {
            emit(output, world)
        }
    }

    fn emit(output: &mut impl Write, world: &MobilityWorld) -> Result<(), String> {
        let mobility = world.mobility();
        let population = mobility.population();
        let home = mobility
            .occupancy()
            .building_load(0)
            .ok_or("fixture home missing")?;
        writeln!(
            output,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            world.tick(),
            world.time(),
            population.x()[0],
            population.y()[0],
            world.moving()[0],
            population.x()[0] == population.goal_x()[0]
                && population.y()[0] == population.goal_y()[0],
            home.occupants
        )
        .map_err(fail)
    }

    fn fail(error: impl std::fmt::Debug) -> String {
        format!("mobility demo failed: {error:?}")
    }
}
