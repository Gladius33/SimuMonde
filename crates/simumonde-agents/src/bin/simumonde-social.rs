//! Offline, deliberately reduced household routine demo.

#[cfg(any(feature = "economy", feature = "physiology"))]
fn main() -> std::process::ExitCode {
    eprintln!(
        "Build simumonde-social with --no-default-features --features navigation,behavior,social only."
    );
    std::process::ExitCode::FAILURE
}

#[cfg(not(any(feature = "economy", feature = "physiology")))]
fn main() -> std::process::ExitCode {
    match reduced::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(feature = "economy", feature = "physiology")))]
mod reduced {
    use simumonde_agents::{
        decision::{Activity, Place},
        mobility::MobilityWorld,
        road::RoadNetwork,
    };
    use std::{ffi::OsStr, fmt::Debug, path::Path};

    const HELP: &str = "simumonde-social: reduced off-duty household demo\n\
        Usage:\n  simumonde-social init FILE meeting|absent\n  simumonde-social status FILE\n  simumonde-social advance FILE TICKS  (1-240)";
    const PARK: Place = Place {
        x: 950.0,
        y: 265.0,
        width: 205.0,
        height: 160.0,
    };
    const START: f64 = 72_000.0;

    pub fn run() -> Result<(), String> {
        let args: Vec<_> = std::env::args_os().skip(1).take(4).collect();
        if args == [OsStr::new("--help")] {
            println!("{HELP}");
            return Ok(());
        }
        let [command, rest @ ..] = args.as_slice() else {
            return Err(HELP.into());
        };
        let mut world = MobilityWorld::new(2, 1, RoadNetwork::default(), &[]).map_err(fail)?;
        match (command.to_str(), rest) {
            (Some("init"), [file, scenario]) => {
                let partner_x = match scenario.to_str() {
                    Some("meeting") => 142.0,
                    Some("absent") => 154.0,
                    _ => return Err(HELP.into()),
                };
                initialize(&mut world, partner_x)?;
                world
                    .create_household_visit_file(Path::new(file))
                    .map_err(fail)?;
            }
            (Some("status"), [file]) => {
                world
                    .recover_household_visit_file(Path::new(file))
                    .map_err(fail)?;
            }
            (Some("advance"), [file, ticks]) => {
                let ticks = ticks
                    .to_str()
                    .and_then(|ticks| ticks.parse::<u16>().ok())
                    .filter(|ticks| (1..=240).contains(ticks))
                    .ok_or("TICKS must be an integer from 1 to 240")?;
                let path = Path::new(file);
                world.recover_household_visit_file(path).map_err(fail)?;
                if world.household_visit_checkpoint().navigation.paused {
                    return Err("Cannot advance a paused household checkpoint".into());
                }
                for _ in 0..ticks {
                    world
                        .step_with_ordinary_social_routines(&[0, 1], PARK, 0.5, 8.0)
                        .map_err(fail)?;
                }
                world.save_household_visit_file(path).map_err(fail)?;
            }
            _ => return Err(HELP.into()),
        }
        print_status(&world);
        Ok(())
    }

    fn initialize(world: &mut MobilityWorld, partner_x: f32) -> Result<(), String> {
        let mut seeded = world.household_visit_checkpoint();
        seeded.captured_time = START;
        seeded.navigation.time = START;
        seeded.navigation.observer = [100.0; 2];
        seeded.decision_rng = 1;
        seeded.household_bonds[0] = 74;
        for (row, x) in seeded.navigation.agents.iter_mut().zip([130.0, partner_x]) {
            row.position = [x, 100.0];
            row.goal = row.position;
            row.last_update = START;
            row.route_count = 0;
            row.route_cursor = 0;
            row.route_nodes.fill(0);
        }
        for (slot, row) in seeded.visits.iter_mut().enumerate() {
            if slot == 0 {
                row.home = [100.0; 2];
                row.social = 50;
                row.social_remainder = 0.8;
                row.activity = Activity::Social as u8;
                row.next_decision = START + 144.0;
            } else {
                row.home = [130.0, 100.0];
                row.social = 35;
                row.social_remainder = 0.0;
                row.activity = Activity::Rest as u8;
                row.next_decision = START + 48.0;
            }
        }
        world
            .restore_household_visit_checkpoint(&seeded)
            .map_err(fail)
    }

    fn print_status(world: &MobilityWorld) {
        let saved = world.household_visit_checkpoint();
        println!(
            "tick\ttime\tbond\tseed\tid\tx\ty\tgoal_x\tgoal_y\tactivity\tsocial\tsocial_bits\tdeadline"
        );
        for (motion, visit) in saved.navigation.agents.iter().zip(&saved.visits) {
            let [x, y] = motion.position;
            let [gx, gy] = motion.goal;
            println!(
                "{}\t{}\t{}\t{}\t{}\t{x}\t{y}\t{gx}\t{gy}\t{}\t{}\t{}\t{}",
                saved.captured_tick,
                saved.captured_time,
                saved.household_bonds[0],
                saved.decision_rng,
                visit.id,
                visit.activity,
                visit.social,
                visit.social_remainder.to_bits(),
                visit.next_decision,
            );
        }
    }

    fn fail(error: impl Debug) -> String {
        format!("{error:?}")
    }
}
