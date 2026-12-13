//! Strict seed projection of the independently representable v0.1 social defaults.

use simumonde_agents::{
    mobility::{MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS, MobilityWorld},
    road::RoadNetwork,
};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

const MAX_PROJECTION_BYTES: usize = 4096;
const JS_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

pub(super) fn read_social_seed(source: &Path) -> Result<MobilityWorld, String> {
    let source_type = fs::symlink_metadata(source).map_err(error)?.file_type();
    if !source_type.is_file() {
        return Err("The social projection must be a regular file, not a link".into());
    }
    let file = File::open(source).map_err(error)?;
    if !file.metadata().map_err(error)?.is_file() {
        return Err("The social projection must be a regular file".into());
    }
    let mut input = String::new();
    file.take((MAX_PROJECTION_BYTES + 1) as u64)
        .read_to_string(&mut input)
        .map_err(error)?;
    if input.len() > MAX_PROJECTION_BYTES {
        return Err(format!(
            "The social projection exceeds {MAX_PROJECTION_BYTES} bytes"
        ));
    }

    let mut lines = input.lines();
    if lines.next() != Some("SM-SOCIAL-SEED-V01") {
        return Err("Expected an explicit SM-SOCIAL-SEED-V01 projection, not a World save".into());
    }
    let [seed, tick, time, observer_x, observer_y] = fields(lines.next())?;
    let seed = seed
        .parse::<u32>()
        .ok()
        .filter(|&value| value != 0)
        .ok_or("Invalid v0.1 seed")?;
    let tick = tick
        .parse::<u64>()
        .ok()
        .filter(|&value| value <= JS_SAFE_INTEGER)
        .ok_or("Invalid v0.1 tick")?;
    let time = number(time, JS_SAFE_INTEGER as f64)?;
    let observer = [number(observer_x, 2400.0)?, number(observer_y, 1600.0)?];

    let mut motions = Vec::new();
    for line in lines {
        let [id, x, y, goal_x, goal_y, moving] = fields(Some(line))?;
        let expected = (motions.len() + 1) as u32;
        if motions.len() >= MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS
            || id.parse::<u32>().ok() != Some(expected)
        {
            return Err(format!(
                "Expected at most {MAX_INDEPENDENT_HOUSEHOLD_RESIDENTS} sequential stable resident IDs beginning at 1"
            ));
        }
        let position = [number(x, 2400.0)? as f32, number(y, 1600.0)? as f32];
        let goal = [
            number(goal_x, 2400.0)? as f32,
            number(goal_y, 1600.0)? as f32,
        ];
        let moving = match moving {
            "0" => false,
            "1" => true,
            _ => return Err("Moving marker must be 0 or 1".into()),
        };
        motions.push((position, goal, moving));
    }
    if motions.len() < 2 {
        return Err("The independent profile requires at least two residents".into());
    }

    // Case 51: constructor uses the saved RNG seed to supply old missing
    // social values/homes. Continue from the original saved seed, not from
    // the constructor's post-initialization stream.
    let mut world =
        MobilityWorld::new(motions.len(), seed, RoadNetwork::default(), &[]).map_err(error)?;
    let mut saved = world.household_visit_checkpoint();
    saved.captured_tick = tick;
    saved.captured_time = time;
    saved.navigation.tick = tick;
    saved.navigation.time = time;
    saved.navigation.observer = observer;
    saved.decision_rng = seed;
    for ((motion, visit), (position, goal, moving)) in saved
        .navigation
        .agents
        .iter_mut()
        .zip(&mut saved.visits)
        .zip(motions)
    {
        motion.position = position;
        motion.goal = goal;
        motion.moving = moving;
        motion.last_update = time;
        visit.next_decision = time;
    }
    world
        .restore_household_visit_checkpoint(&saved)
        .map_err(error)?;
    Ok(world)
}

pub(super) fn fields<const N: usize>(line: Option<&str>) -> Result<[&str; N], String> {
    let mut cols = line.ok_or("Missing row in social projection")?.split('\t');
    let mut out = [""; N];
    for field in &mut out {
        *field = cols
            .next()
            .filter(|value| !value.is_empty())
            .ok_or("Missing field in social projection")?;
    }
    if cols.next().is_some() {
        return Err("Unsupported extra data in social projection".into());
    }
    Ok(out)
}

fn number(raw: &str, max: f64) -> Result<f64, String> {
    raw.parse::<f64>()
        .ok()
        .filter(|value| (0.0..=max).contains(value))
        .map(|value| if value == 0.0 { 0.0 } else { value })
        .ok_or_else(|| format!("Expected a finite value between 0 and {max}"))
}

fn error(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
