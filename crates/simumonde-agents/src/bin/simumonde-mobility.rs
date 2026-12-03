//! Navigation-only native demonstration of the scheduled mobility world.

#[cfg(feature = "navigation")]
fn main() -> std::process::ExitCode {
    use std::io::Write;
    let args: Result<Vec<_>, _> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect();
    let result = args
        .map_err(|_| demo::USAGE.to_owned())
        .and_then(|args| demo::run(&args, std::io::BufWriter::new(std::io::stdout().lock())));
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
mod demo {
    use simumonde_agents::LegacyPopulation;
    use simumonde_agents::mobility::MobilityWorld;
    use simumonde_agents::occupancy::Rectangle;
    use simumonde_agents::road::RoadNetwork;
    use std::io::Write;

    pub const USAGE: &str = "Usage:\n  simumonde-mobility run <ticks>\n  simumonde-mobility resume <ticks> <checkpoint-after>\n\n1..=1000 ticks, 1.5 simulated seconds per tick. Output: TSV trajectory. Resume restores an in-memory typed checkpoint into a new world.";
    const SEED: u32 = 1;
    const AGENTS: usize = 4;
    const STEP: f64 = 0.125;

    pub fn run(args: &[String], mut output: impl Write) -> Result<(), String> {
        let (ticks, split) = match args {
            [help] if help == "-h" || help == "--help" => {
                return writeln!(output, "{USAGE}")
                    .and_then(|()| output.flush())
                    .map_err(fail);
            }
            [command, ticks] if command == "run" => (ticks, None),
            [command, ticks, split] if command == "resume" => (ticks, Some(split)),
            _ => return Err(USAGE.to_owned()),
        };
        let ticks = ticks
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=1000).contains(n))
            .ok_or("ticks must be in 1..=1000")?;
        let split = split
            .map(|value| {
                value
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..ticks).contains(n))
                    .ok_or("checkpoint-after must be positive and smaller than ticks")
            })
            .transpose()?;

        let population = LegacyPopulation::new(AGENTS, SEED).map_err(fail)?;
        let start = [population.x()[0], population.y()[0]];
        let [x, y] = start.map(f64::from);
        let places = [(
            Rectangle {
                x: x - 1.0,
                y: y - 1.0,
                width: 2.0,
                height: 2.0,
            },
            3,
        )];
        let fresh =
            || MobilityWorld::new(AGENTS, SEED, RoadNetwork::default(), &places).map_err(fail);
        let mut world = fresh()?;
        world.set_observer([x, y]).map_err(fail)?;
        world
            .set_goal(0, [start[0] + 30.0, start[1]])
            .map_err(fail)?;
        writeln!(
            output,
            "tick\tsim_time_s\tagent_0_x\tagent_0_y\tmoving\tat_goal\thome_occupants"
        )
        .map_err(fail)?;
        emit(&mut output, &world)?;
        for tick in 1..=ticks {
            world.step(STEP, 1.0).map_err(fail)?;
            if Some(tick) == split {
                let saved = world.navigation_checkpoint();
                let mut restored = fresh()?;
                restored
                    .restore_navigation_checkpoint(&saved)
                    .map_err(fail)?;
                world = restored;
            }
            emit(&mut output, &world)?;
        }
        output.flush().map_err(fail)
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
