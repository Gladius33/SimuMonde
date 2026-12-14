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
#[path = "support/legacy_social_seed.rs"]
mod legacy_social_seed;

#[cfg(not(any(feature = "economy", feature = "physiology")))]
#[path = "support/legacy_social_v3.rs"]
mod legacy_social_v3;

#[cfg(not(any(feature = "economy", feature = "physiology")))]
mod reduced {
    use simumonde_agents::{
        decision::{Activity, JourneyStatus, Place},
        mobility::{
            MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS, MobilityWorld, geography::HistoricalLayout,
        },
        road::RoadNetwork,
    };
    use simumonde_core::command_checkpoint::TypedRecoveryFile;
    use std::{ffi::OsStr, fmt::Debug, path::Path};

    const HELP: &str = "simumonde-social: reduced off-duty household demo\n\
        Usage:\n  simumonde-social init FILE meeting|absent|singleton|four|nightfall\n  simumonde-social status FILE\n  simumonde-social rest-energy FILE\n  simumonde-social closed-roads FILE\n  simumonde-social base-closed-roads FILE\n  simumonde-social base-status FILE\n  simumonde-social base-rest-energy FILE\n  simumonde-social base-home-waits FILE\n  simumonde-social base-playback FILE\n  simumonde-social base-pause-state FILE\n  simumonde-social base-fork-resume SOURCE NEW_FILE\n  simumonde-social base-backup SOURCE NEW_FILE\n  simumonde-social base-recovery-verify PUBLISHED_FILE EXPLICIT_STAGE\n  simumonde-social base-fork-advance SOURCE NEW_FILE TICKS RATE|saved [ID[,ID...]]\n  simumonde-social base-verify-fork-advance SOURCE PUBLISHED_FILE TICKS RATE|saved [ID[,ID...]]\n  simumonde-social playback FILE\n  simumonde-social pause-state FILE\n  simumonde-social set-paused FILE pause|resume\n  simumonde-social backup SOURCE NEW_FILE\n  simumonde-social upgrade-native-v1 SOURCE NEW_FILE\n  simumonde-social recovery-verify PUBLISHED_FILE EXPLICIT_STAGE\n  simumonde-social advance FILE TICKS [ID[,ID...]]  (1-240 ticks)\n  simumonde-social advance-at-rate FILE TICKS RATE [ID[,ID...]]  (0.25-8x)\n  simumonde-social fork-advance SOURCE NEW_FILE TICKS RATE [ID[,ID...]]\n  simumonde-social adjust-bond FILE RESIDENT_ID EXPECTED DELTA\n  simumonde-social homes FILE\n  simumonde-social set-home FILE RESIDENT_ID X Y\n  simumonde-social request-visit FILE RESIDENT_ID\n  simumonde-social migrate-v01-social PROJECTION NEW_FILE\n  simumonde-social migrate-v03-social NEW_FILE (reviewed projection on stdin)";
    const PARK: Place = Place {
        x: 950.0,
        y: 265.0,
        width: 205.0,
        height: 160.0,
    };
    const START: f64 = 72_000.0;

    pub fn run() -> Result<(), String> {
        let args: Vec<_> = std::env::args_os().skip(1).take(7).collect();
        if args == [OsStr::new("--help")] {
            println!("{HELP}");
            return Ok(());
        }
        let [command, rest @ ..] = args.as_slice() else {
            return Err(HELP.into());
        };
        let world = match (command.to_str(), rest) {
            (Some("init"), [file, scenario]) => {
                let (partner_x, count) = match scenario.to_str() {
                    Some("meeting") => (142.0, 2),
                    Some("absent") => (154.0, 2),
                    Some("singleton") => (142.0, 3),
                    Some("four" | "nightfall") => (142.0, 4),
                    _ => return Err(HELP.into()),
                };
                let mut world =
                    MobilityWorld::new(count, 1, RoadNetwork::default(), &[]).map_err(fail)?;
                if scenario == OsStr::new("nightfall") {
                    initialize_nightfall(&mut world)?;
                } else {
                    initialize(&mut world, partner_x)?;
                }
                world
                    .create_household_visit_file(Path::new(file))
                    .map_err(fail)?;
                world
            }
            (Some("migrate-v01-social"), [source, destination]) => {
                let world = super::legacy_social_seed::read_social_seed(Path::new(source))?;
                world
                    .create_household_visit_file(Path::new(destination))
                    .map_err(fail)?;
                world
            }
            (Some("migrate-v03-social"), [destination]) => {
                let world = super::legacy_social_v3::read_social_cut()?;
                world
                    .create_household_visit_file(Path::new(destination))
                    .map_err(fail)?;
                world
            }
            (Some("status"), [file]) => open(Path::new(file))?,
            (Some("base-status"), [file]) => open_base(Path::new(file))?,
            (Some("base-home-waits"), [file]) => {
                let checkpoint = open_base(Path::new(file))?.household_visit_checkpoint();
                let homes = HistoricalLayout::Base
                    .admission_index("homes")
                    .ok_or(HELP)?;
                println!("id\tfirst\tlast");
                for (place, rows) in checkpoint.navigation.infrastructure.1.queues {
                    if place == homes {
                        for row in rows {
                            let resident = checkpoint
                                .navigation
                                .agents
                                .get(row.id as usize)
                                .ok_or("Unknown resident in home wait")?
                                .id;
                            println!("{resident}\t{}\t{}", row.first, row.last);
                        }
                    }
                }
                return Ok(());
            }
            (Some("pause-state" | "base-pause-state"), [file]) => {
                let world = if command == OsStr::new("base-pause-state") {
                    open_base(Path::new(file))?
                } else {
                    open(Path::new(file))?
                };
                println!("paused\t{}", u8::from(world.paused()));
                return Ok(());
            }
            (Some("set-paused"), [file, intent]) => {
                let paused = match intent.to_str() {
                    Some("pause") => true,
                    Some("resume") => false,
                    _ => return Err("Selection must be pause or resume".into()),
                };
                let path = Path::new(file);
                let mut world = open(path)?;
                if world.paused() != paused {
                    world.set_paused(paused);
                    world.save_household_visit_file(path).map_err(fail)?;
                }
                world
            }
            (Some("base-fork-resume"), [source, destination]) => {
                let mut world = open_base(Path::new(source))?;
                if !world.paused() {
                    return Err("Base household checkpoint is not paused".into());
                }
                world.set_paused(false);
                world
                    .create_household_visit_file(Path::new(destination))
                    .map_err(fail)?;
                world
            }
            (Some("playback" | "base-playback"), [file]) => {
                let world = if command == OsStr::new("base-playback") {
                    open_base(Path::new(file))?
                } else {
                    open(Path::new(file))?
                };
                let rate = world.household_playback_rate();
                println!("rate_f64_be\t{:016x}", rate.to_bits());
                return Ok(());
            }
            (Some("closed-roads" | "base-closed-roads"), [file]) => {
                let world = if command == OsStr::new("base-closed-roads") {
                    open_base(Path::new(file))?
                } else {
                    open(Path::new(file))?
                };
                let checkpoint = world.household_visit_checkpoint();
                println!("from\tto");
                for (a, b) in checkpoint.navigation.infrastructure.0.closed_edges {
                    println!("{a}\t{b}");
                }
                return Ok(());
            }
            (Some("rest-energy" | "base-rest-energy"), [file]) => {
                let world = if command == OsStr::new("base-rest-energy") {
                    open_base(Path::new(file))?
                } else {
                    open(Path::new(file))?
                };
                let checkpoint = world.household_visit_checkpoint();
                let meters = checkpoint
                    .rest_energy
                    .ok_or("No independent rest energy section")?;
                println!("id\tenergy\tremainder_bits");
                for (visit, meter) in checkpoint.visits.iter().zip(meters) {
                    println!(
                        "{}\t{}\t{}",
                        visit.id,
                        meter.energy,
                        meter.remainder.to_bits()
                    );
                }
                return Ok(());
            }
            (Some("backup" | "base-backup"), [source, destination]) => {
                let from = Path::new(source);
                let to = Path::new(destination);
                let scope = if command == OsStr::new("base-backup") {
                    MobilityWorld::backup_base_household_visit_file(from, to).map_err(fail)?;
                    "base-household-visit"
                } else {
                    MobilityWorld::backup_independent_household_visit_file(from, to)
                        .map_err(fail)?;
                    "standalone-household-visit"
                };
                println!("scope\toutcome\n{scope}\tbacked-up");
                return Ok(());
            }
            (Some("upgrade-native-v1"), [source, destination]) => {
                MobilityWorld::upgrade_independent_household_checkpoint_v1(
                    Path::new(source),
                    Path::new(destination),
                )
                .map_err(fail)?;
                println!("scope\toutcome\nstandalone-household-visit\tupgraded-native-v1");
                return Ok(());
            }
            (Some("recovery-verify" | "base-recovery-verify"), [file, stage]) => {
                let file = Path::new(file);
                let stage = Path::new(stage);
                let (scope, inspection) = if command == OsStr::new("base-recovery-verify") {
                    (
                        "base-household-recovery",
                        MobilityWorld::inspect_base_household_recovery(file, stage)
                            .map_err(fail)?,
                    )
                } else {
                    (
                        "standalone-household-recovery",
                        MobilityWorld::inspect_independent_household_recovery(file, stage)
                            .map_err(fail)?,
                    )
                };
                println!(
                    r#"{{"scope":"{}","committed":"{}","staging":"{}","authority":"committed-path-only"}}"#,
                    scope,
                    recovery_label(inspection.committed),
                    recovery_label(inspection.staging)
                );
                return Ok(());
            }
            (Some("request-visit"), [file, id]) => {
                let id = resident_id(id)?;
                let path = Path::new(file);
                let mut world = open(path)?;
                request_visit(&mut world, id)?;
                world.save_household_visit_file(path).map_err(fail)?;
                world
            }
            (Some("homes"), [file]) => {
                let world = open(Path::new(file))?;
                print_homes(&world);
                return Ok(());
            }
            (Some("set-home"), [file, id, x, y]) => {
                let id = resident_id(id)?;
                let position = [home_axis(x, 2400.0)?, home_axis(y, 1600.0)?];
                let path = Path::new(file);
                let mut world = open(path)?;
                let previous = world.change_scheduled_home(id, position).map_err(fail)?;
                if previous != position {
                    world.save_household_visit_file(path).map_err(fail)?;
                }
                print_homes(&world);
                return Ok(());
            }
            (Some("adjust-bond"), [file, id, expected, delta]) => {
                let id = resident_id(id)?;
                let expected = expected
                    .to_str()
                    .and_then(|value| value.parse::<u8>().ok())
                    .filter(|&value| value <= 100)
                    .ok_or("EXPECTED must be an integer from 0 to 100")?;
                let delta = delta
                    .to_str()
                    .and_then(|value| value.parse::<i32>().ok())
                    .filter(|value| (-100..=100).contains(value))
                    .ok_or("DELTA must be a signed integer from -100 to 100")?;
                let path = Path::new(file);
                let mut world = open(path)?;
                let population = world.mobility().population();
                let slot = population
                    .agent_ids()
                    .binary_search(&id)
                    .map_err(|_| "Unknown resident ID")?;
                let current = population
                    .household_bond(slot)
                    .ok_or("Resident has no household partner")?;
                if current != expected {
                    return Err(format!(
                        "Stale household bond: expected {expected}, found {current}"
                    ));
                }
                let (_, after) = world
                    .adjust_scheduled_household_bond(id, delta)
                    .ok_or("Resident has no household partner")?;
                if after != current {
                    world.save_household_visit_file(path).map_err(fail)?;
                }
                world
            }
            (Some("advance"), [file, ticks, selection @ ..]) if selection.len() <= 1 => {
                let path = Path::new(file);
                let world = advance(
                    path,
                    ticks,
                    None,
                    selection.first().map(|id| id.as_os_str()),
                )?;
                world.save_household_visit_file(path).map_err(fail)?;
                world
            }
            (Some("advance-at-rate"), [file, ticks, rate, selection @ ..])
                if selection.len() <= 1 =>
            {
                let path = Path::new(file);
                let world = advance(
                    path,
                    ticks,
                    Some(playback_rate(rate)?),
                    selection.first().map(|id| id.as_os_str()),
                )?;
                world.save_household_visit_file(path).map_err(fail)?;
                world
            }
            (
                Some("fork-advance" | "base-fork-advance" | "base-verify-fork-advance"),
                [source, destination, ticks, rate, selection @ ..],
            ) if selection.len() <= 1 => {
                let verify = command == OsStr::new("base-verify-fork-advance");
                let base = verify || command == OsStr::new("base-fork-advance");
                let world = if base {
                    open_base(Path::new(source))?
                } else {
                    open(Path::new(source))?
                };
                let explicit_rate = if base && rate == OsStr::new("saved") {
                    None
                } else {
                    Some(playback_rate(rate)?)
                };
                let candidate = advance_world(
                    world,
                    ticks,
                    explicit_rate,
                    selection.first().map(|id| id.as_os_str()),
                )?;
                if verify {
                    candidate
                        .verify_base_household_publication(Path::new(destination))
                        .map_err(fail)?;
                    println!("scope\toutcome\nbase-household-fork\tverified-exact");
                    return Ok(());
                }
                candidate
                    .create_household_visit_file(Path::new(destination))
                    .map_err(fail)?;
                candidate
            }
            _ => return Err(HELP.into()),
        };
        print_status(&world);
        Ok(())
    }

    fn playback_rate(rate: &OsStr) -> Result<f64, String> {
        rate.to_str()
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| (0.25..=8.0).contains(value))
            .ok_or_else(|| "RATE must be a finite number from 0.25 to 8".into())
    }

    fn advance(
        path: &Path,
        ticks: &OsStr,
        explicit_rate: Option<f64>,
        selection: Option<&OsStr>,
    ) -> Result<MobilityWorld, String> {
        advance_world(open(path)?, ticks, explicit_rate, selection)
    }

    fn advance_world(
        mut world: MobilityWorld,
        ticks: &OsStr,
        explicit_rate: Option<f64>,
        selection: Option<&OsStr>,
    ) -> Result<MobilityWorld, String> {
        let ticks = ticks
            .to_str()
            .and_then(|tick| tick.parse::<u16>().ok())
            .filter(|ticks| (1..=240).contains(ticks))
            .ok_or("TICKS must be an integer from 1 to 240")?;
        if world.household_visit_checkpoint().navigation.paused {
            return Err("Cannot advance a paused household checkpoint".into());
        }
        let rate = explicit_rate.unwrap_or_else(|| world.household_playback_rate());
        let slots = routine_slots(&world, selection)?;
        for _ in 0..ticks {
            world
                .step_with_ordinary_social_routines(&slots, PARK, 0.5, rate)
                .map_err(fail)?;
        }
        Ok(world)
    }

    fn initialize(world: &mut MobilityWorld, partner_x: f32) -> Result<(), String> {
        let mut seeded = world.household_visit_checkpoint();
        seeded.captured_time = START;
        seeded.navigation.time = START;
        seeded.navigation.observer = [100.0; 2];
        seeded.decision_rng = 1;
        let resident_count = seeded.visits.len();
        seeded.household_bonds[..resident_count / 2].fill(74);
        for (row, x) in seeded
            .navigation
            .agents
            .iter_mut()
            .zip([130.0, partner_x, 144.0, 184.0])
        {
            row.position = [x, 100.0];
            row.goal = row.position;
            row.last_update = START;
            row.route_count = 0;
            row.route_cursor = 0;
            row.route_nodes.fill(0);
        }
        for (slot, row) in seeded.visits.iter_mut().enumerate() {
            row.home = [
                [100.0, 100.0],
                [130.0, 100.0],
                [144.0, 100.0],
                [184.0, 100.0],
            ][slot];
            if slot % 2 == 0 && slot + 1 < resident_count {
                row.social = 50;
                row.social_remainder = 0.8;
                row.activity = Activity::Social as u8;
                row.next_decision = START + if slot == 0 { 144.0 } else { 1000.0 };
            } else {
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

    fn initialize_nightfall(world: &mut MobilityWorld) -> Result<(), String> {
        let mut saved = world.household_visit_checkpoint();
        saved.captured_time = 79_152.0;
        saved.navigation.time = saved.captured_time;
        saved.navigation.observer = [100.0; 2];
        saved.decision_rng = 1;
        saved.household_bonds.fill(74);
        for (slot, (motion, visit)) in saved
            .navigation
            .agents
            .iter_mut()
            .zip(&mut saved.visits)
            .enumerate()
        {
            motion.position = [
                [130.0, 100.0],
                [142.0, 100.0],
                [184.0, 100.0],
                [244.0, 100.0],
            ][slot];
            motion.goal = [
                [130.0, 100.0],
                [176.0, 100.0],
                [224.0, 100.0],
                [244.0, 100.0],
            ][slot];
            motion.last_update = saved.captured_time;
            motion.route_count = 0;
            motion.route_cursor = 0;
            motion.route_nodes.fill(0);
            visit.home = [
                [100.0, 100.0],
                [142.0, 100.0],
                [184.0, 100.0],
                [220.0, 100.0],
            ][slot];
            visit.activity = if matches!(slot, 1 | 2) {
                Activity::Social
            } else {
                Activity::Rest
            } as u8;
            visit.social = 35;
            visit.social_remainder = 0.0;
            visit.next_decision = if slot == 2 { 79_248.0 } else { 79_200.0 };
        }
        world
            .restore_household_visit_checkpoint(&saved)
            .map_err(fail)
    }

    fn routine_slots(
        world: &MobilityWorld,
        selection: Option<&OsStr>,
    ) -> Result<Vec<usize>, String> {
        let ids = world.mobility().population().agent_ids();
        let Some(selection) = selection else {
            return Ok((0..ids.len()).collect());
        };
        let selection = selection
            .to_str()
            .filter(|value| value.len() <= MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS * 3)
            .ok_or("Expected a bounded comma-separated list of resident IDs")?;
        let mut selected = vec![false; ids.len()];
        for value in selection.split(',') {
            let id = resident_id(OsStr::new(value))?;
            let slot = ids.binary_search(&id).map_err(|_| "Unknown resident ID")?;
            if std::mem::replace(&mut selected[slot], true) {
                return Err("Duplicate resident ID".into());
            }
        }
        Ok(selected
            .into_iter()
            .enumerate()
            .filter_map(|(slot, selected)| selected.then_some(slot))
            .collect())
    }

    fn request_visit(world: &mut MobilityWorld, id: u32) -> Result<(), String> {
        let checkpoint = world.household_visit_checkpoint();
        if checkpoint.navigation.paused {
            return Err("Cannot request a visit in a paused household".into());
        }
        let hour = (checkpoint.captured_time / 3600.0) % 24.0;
        if !(6.0..22.0).contains(&hour) {
            return Err(
                "A visit request is only available during ordinary daytime or evening".into(),
            );
        }
        let slot = checkpoint
            .visits
            .binary_search_by_key(&id, |resident| resident.id)
            .map_err(|_| "Unknown resident ID")?;
        let visit = &checkpoint.visits[slot];
        let motion = &checkpoint.navigation.agents[slot];
        let dx = f64::from(motion.position[0]) - f64::from(motion.goal[0]);
        let dy = f64::from(motion.position[1]) - f64::from(motion.goal[1]);
        let journey = JourneyStatus {
            route_count: motion.route_count,
            route_cursor: motion.route_cursor,
            distance_squared: dx * dx + dy * dy,
        };
        // Same deterministic low-social threshold as an ordinary decision.
        // Leave the evening random branch and competing policies to the normal schedule.
        if visit.activity != Activity::Rest as u8 || visit.social >= 43 || !journey.arrived() {
            return Err(
                "Resident must be resting at their destination and need social time".into(),
            );
        }
        world.schedule_social_visit(slot, PARK).map_err(fail)?;
        if world.navigation_checkpoint().agents[slot].route_count == 255 {
            // The one-shot CLI publishes only on success. A blocked candidate
            // and its staged decision draws are discarded with this local world.
            return Err("No reachable route for the selected social visit".into());
        }
        Ok(())
    }

    fn recovery_label(status: TypedRecoveryFile) -> &'static str {
        match status {
            TypedRecoveryFile::ValidState => "valid-household",
            TypedRecoveryFile::RejectedState => "incompatible-household",
            TypedRecoveryFile::UnsupportedV1 => "unsupported-unchecked-v1",
            TypedRecoveryFile::Missing => "missing",
            TypedRecoveryFile::InvalidEnvelope => "invalid-envelope",
            TypedRecoveryFile::NotRegularFile => "not-regular-file",
            TypedRecoveryFile::Unreadable => "unreadable",
        }
    }

    fn resident_id(value: &OsStr) -> Result<u32, String> {
        value
            .to_str()
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|&value| value != 0)
            .ok_or_else(|| "RESIDENT_ID must be a positive stable resident ID".into())
    }

    fn home_axis(value: &OsStr, limit: f64) -> Result<f32, String> {
        // Check the entered number before rounding it to a saved f32.
        value
            .to_str()
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| (0.0..=limit).contains(value))
            .map(|value| if value == 0.0 { 0.0 } else { value as f32 })
            .ok_or_else(|| format!("Home coordinate must be finite and between 0 and {limit}"))
    }

    fn print_homes(world: &MobilityWorld) {
        println!("id\thome_x\thome_y");
        for resident in world.household_visit_checkpoint().visits {
            let [x, y] = resident.home;
            println!("{}\t{x}\t{y}", resident.id);
        }
    }

    fn print_status(world: &MobilityWorld) {
        let saved = world.household_visit_checkpoint();
        println!(
            "tick\ttime\tbond\tseed\tid\tx\ty\tgoal_x\tgoal_y\tactivity\tsocial\tsocial_bits\tdeadline"
        );
        for (slot, (motion, visit)) in saved
            .navigation
            .agents
            .iter()
            .zip(&saved.visits)
            .enumerate()
        {
            let [x, y] = motion.position;
            let [gx, gy] = motion.goal;
            println!(
                "{}\t{}\t{}\t{}\t{}\t{x}\t{y}\t{gx}\t{gy}\t{}\t{}\t{}\t{}",
                saved.captured_tick,
                saved.captured_time,
                world
                    .mobility()
                    .population()
                    .household_bond(slot)
                    .map_or(-1, i16::from),
                saved.decision_rng,
                visit.id,
                visit.activity,
                visit.social,
                visit.social_remainder.to_bits(),
                visit.next_decision,
            );
        }
    }

    fn open(path: &Path) -> Result<MobilityWorld, String> {
        MobilityWorld::open_independent_household_visit_file(path).map_err(fail)
    }

    fn open_base(path: &Path) -> Result<MobilityWorld, String> {
        MobilityWorld::open_base_household_visit_file(path).map_err(fail)
    }

    fn fail(error: impl Debug) -> String {
        format!("{error:?}")
    }
}
