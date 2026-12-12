use simumonde_agents::LegacyPopulation;
use simumonde_agents::navigation_session::NavigationSetup;
use simumonde_agents::occupancy::Rectangle;
use std::ffi::OsStr;

pub const DEFAULT_POPULATION: u16 = 4;
// The demonstration, including HTTP observation, deliberately keeps its
// legacy limit distinct from the pinned offline migration intake.
pub const MAX_DEMO_POPULATION: u16 = 1024;
pub const SEED: u32 = 1;

pub fn population_arg(value: &OsStr) -> Result<u16, String> {
    value
        .to_str()
        .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|value| (1..=MAX_DEMO_POPULATION).contains(value))
        .ok_or_else(|| format!("population must be an integer in 1..={MAX_DEMO_POPULATION}"))
}

pub fn setup(count: u16) -> Result<(NavigationSetup, [f32; 2]), String> {
    let population =
        LegacyPopulation::new(usize::from(count), SEED).map_err(|e| format!("{e:?}"))?;
    let start = [population.x()[0], population.y()[0]];
    let [x, y] = start.map(f64::from);
    Ok((
        NavigationSetup {
            population: count,
            seed: SEED,
            places: vec![(
                Rectangle {
                    x: x - 1.0,
                    y: y - 1.0,
                    width: 2.0,
                    height: 2.0,
                },
                3,
            )],
        },
        start,
    ))
}
