use simumonde_agents::food_queue::fiscal::RegionalEssentialAdvance;
use simumonde_agents::mobility::{MAX_REGIONAL_SCENARIO_RESIDENTS, RegionalHouseholdScenario};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_SEED: u32 = 351;
const MAX_STEPS: u64 = 240;
const USAGE: &str = "\
usage: simumonde-central-scale init FILE COUNT [SEED]
       simumonde-central-scale status FILE COUNT
       simumonde-central-scale advance FILE COUNT STEPS
       simumonde-central-scale split SOURCE DEST COUNT STEPS
COUNT: 2..1000 residents (same exact count on reopen)
STEPS: 1..240; each step advances six simulated seconds.";

#[derive(Default)]
struct Activity {
    regional_periods: u64,
    procured: u64,
    essential_wages: u64,
    served: usize,
}

pub(crate) fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let command = args.first().and_then(|arg| arg.to_str());
    let (scenario, activity) = match (command, args.as_slice()) {
        (Some("--help" | "-h"), [_]) => {
            println!("{USAGE}");
            return Ok(());
        }
        (Some("init"), [_, file, count]) => (
            init(Path::new(file), population(count)?, DEFAULT_SEED)?,
            Activity::default(),
        ),
        (Some("init"), [_, file, count, seed]) => {
            let seed = bounded(seed, 1, u64::from(u32::MAX), "seed")? as u32;
            (
                init(Path::new(file), population(count)?, seed)?,
                Activity::default(),
            )
        }
        (Some("status"), [_, file, count]) => (
            reopen(Path::new(file), population(count)?)?,
            Activity::default(),
        ),
        (Some("advance"), [_, file, count, ticks]) => {
            let file = Path::new(file);
            let steps = bounded(ticks, 1, MAX_STEPS, "steps")?;
            let mut scenario = reopen(file, population(count)?)?;
            let activity = advance(&mut scenario, steps)?;
            scenario.save(file).map_err(fail)?;
            (scenario, activity)
        }
        (Some("split"), [_, source, target, count, ticks]) => {
            let target = Path::new(target);
            absent(target)?;
            let steps = bounded(ticks, 1, MAX_STEPS, "steps")?;
            let mut scenario = reopen(Path::new(source), population(count)?)?;
            let activity = advance(&mut scenario, steps)?;
            publish_new(&scenario, target)?;
            (scenario, activity)
        }
        _ => return Err(USAGE.to_owned()),
    };
    json(&scenario, &activity);
    Ok(())
}

fn population(text: &OsStr) -> Result<usize, String> {
    bounded(
        text,
        2,
        MAX_REGIONAL_SCENARIO_RESIDENTS as u64,
        "resident count",
    )
    .map(|count| count as usize)
}

fn bounded(value: &OsStr, min: u64, max: u64, name: &str) -> Result<u64, String> {
    value
        .to_str()
        .filter(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse().ok())
        .filter(|&value| (min..=max).contains(&value))
        .ok_or_else(|| format!("{name} must be an integer from {min} through {max}"))
}

fn init(path: &Path, count: usize, seed: u32) -> Result<RegionalHouseholdScenario, String> {
    absent(path)?;
    let scenario = RegionalHouseholdScenario::seed(count, seed).map_err(fail)?;
    publish_new(&scenario, path)?;
    Ok(scenario)
}

fn reopen(path: &Path, count: usize) -> Result<RegionalHouseholdScenario, String> {
    RegionalHouseholdScenario::reopen(path, count).map_err(|error| {
        format!("cannot reopen Central scenario with {count} residents: {error:?}")
    })
}

fn advance(scenario: &mut RegionalHouseholdScenario, steps: u64) -> Result<Activity, String> {
    let mut activity = Activity::default();
    for _ in 0..steps {
        let report = scenario.step(0.5, 1.0).map_err(fail)?;
        activity.served += report.tick.service.served.len();
        if let RegionalEssentialAdvance::Committed(period) = report.tick.regional {
            activity.regional_periods += 1;
            activity.procured += period
                .regional
                .regional
                .period
                .market
                .cash
                .procurement
                .quantity;
            activity.essential_wages += period.essential.wages.into_iter().sum::<u64>();
        }
    }
    Ok(activity)
}

fn json(scenario: &RegionalHouseholdScenario, activity: &Activity) {
    let world = scenario.world();
    let p = world.mobility().population();
    let region = scenario.link().economy();
    let market = region.supply.market;
    let moving = world.moving().iter().filter(|&&value| value).count();
    let wallets = p.wallet().iter().map(|&v| u64::from(v)).sum::<u64>();
    println!(
        concat!(
            "{{\"residents\":{},\"tick\":{},\"sim_time_s\":{},\"regional_period\":{},",
            "\"moving_slots\":{},\"resident_1\":{{\"id\":{},\"x\":{},\"y\":{}}},",
            "\"wallet_total\":{},\"central_stock\":{},\"central_cash\":{},\"sales\":{},",
            "\"farm_wages_paid\":{},\"treasury\":{},",
            "\"steps_result\":{{\"regional_periods\":{},\"procured\":{},\"essential_wages\":{},\"served\":{}}}}}"
        ),
        p.count(),
        world.tick(),
        world.time(),
        region.market.state.clock.last_period(),
        moving,
        p.agent_ids()[0],
        p.x()[0],
        p.y()[0],
        wallets,
        market.stock,
        market.cash,
        market.sales,
        region.farm.account.wages_paid,
        region.public.treasury,
        activity.regional_periods,
        activity.procured,
        activity.essential_wages,
        activity.served,
    );
}

fn absent(target: &Path) -> Result<(), String> {
    match fs::symlink_metadata(target) {
        Ok(_) => Err("destination already exists".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(fail(error)),
    }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn publish_new(scenario: &RegionalHouseholdScenario, target: &Path) -> Result<(), String> {
    let parent = target
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    for attempt in 0..64 {
        let dir = parent.join(format!(
            ".simumonde-central-{}-{attempt}",
            std::process::id()
        ));
        match fs::create_dir(&dir) {
            Ok(()) => {
                let staged = Scratch(dir);
                let file = staged.0.join("state.bin");
                scenario.save(&file).map_err(fail)?;
                return fs::hard_link(file, target).map_err(fail);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(fail(error)),
        }
    }
    Err("cannot reserve temporary Central checkpoint directory".into())
}

fn fail(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
