//! Offline writer and receiver for one optional historical game step.
#[path = "support/historical_game/plan.rs"]
mod plan;
use simumonde_agents::{
    clinic_queue::MAX_SERVICE_SNAPSHOT_SLOTS,
    decision_transaction::Place,
    mobility::{ClinicWorld, MobilityWorld},
    occupancy::Rectangle,
    road::RoadNetwork,
};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;

const MAX_LAYOUT_BYTES: usize = 8192;
const MAX_LAYOUT_PLACES: usize = 64;

fn geometry(words: &[&str]) -> Result<Place, &'static str> {
    let [x, y, width, height] = words else {
        return Err("invalid geometry");
    };
    let number = |word: &str| word.parse::<f64>().map_err(|_| "invalid geometry");
    let place = Place {
        x: number(x)?,
        y: number(y)?,
        width: number(width)?,
        height: number(height)?,
    };
    if ![place.x, place.y, place.width, place.height]
        .iter()
        .all(|v| v.is_finite())
        || place.width <= 0.0
        || place.height <= 0.0
        || place.x < 0.0
        || place.y < 0.0
        || place.x + place.width > 2400.0
        || place.y + place.height > 1600.0
    {
        return Err("invalid geometry");
    }
    Ok(place)
}

struct Receiver {
    world: ClinicWorld,
    count: usize,
    venue: Place,
    places: Vec<Place>,
}

fn receiver(source: impl Read) -> Result<Receiver, &'static str> {
    let mut bytes = Vec::new();
    source
        .take((MAX_LAYOUT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read receiver layout")?;
    if bytes.len() > MAX_LAYOUT_BYTES || !bytes.is_ascii() {
        return Err("receiver layout exceeds its format bounds");
    }
    let raw = std::str::from_utf8(&bytes).map_err(|_| "invalid layout")?;
    let mut lines = raw.lines();
    if lines.next() != Some("simumonde-historical-game-layout-v1") {
        return Err("unsupported historical layout");
    }
    let count = lines
        .next()
        .and_then(|line| line.strip_prefix("agents "))
        .and_then(|word| word.parse::<usize>().ok())
        .filter(|count| (1..=MAX_SERVICE_SNAPSHOT_SLOTS).contains(count))
        .ok_or("invalid agent count")?;
    let venue = lines
        .next()
        .and_then(|line| line.strip_prefix("venue "))
        .ok_or("missing venue")?;
    let venue = geometry(&venue.split_ascii_whitespace().collect::<Vec<_>>())?;
    let mut places = Vec::new();
    for line in lines {
        if places.len() == MAX_LAYOUT_PLACES {
            return Err("too many receiving places");
        }
        let line = line.strip_prefix("place ").ok_or("unknown receiving row")?;
        let words = line.split_ascii_whitespace().collect::<Vec<_>>();
        let [dims @ .., capacity] = words.as_slice() else {
            return Err("invalid receiving place");
        };
        let rect = geometry(dims)?;
        let capacity = capacity
            .parse::<u32>()
            .map_err(|_| "invalid receiving capacity")?;
        places.push((
            Rectangle {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            },
            capacity,
        ));
    }
    let world = MobilityWorld::new(count, 1, RoadNetwork::default(), &places)
        .map_err(|_| "invalid receiver layout")?;
    let world = ClinicWorld::new(world, venue, 0).map_err(|_| "invalid service venue")?;
    Ok(Receiver {
        world,
        count,
        venue,
        places: places
            .into_iter()
            .map(|(r, _)| Place {
                x: r.x,
                y: r.y,
                width: r.width,
                height: r.height,
            })
            .collect(),
    })
}

fn author(
    source: &Path,
    destination: &Path,
    decisions: &Path,
    input: impl Read,
) -> Result<String, &'static str> {
    let Receiver {
        mut world,
        count,
        venue,
        places,
    } = receiver(input)?;
    let decisions =
        std::fs::File::open(decisions).map_err(|_| "cannot open historical decisions")?;
    let plan = plan::read(decisions, count, venue, &places)?;
    world
        .recover_service_continuation(source)
        .map_err(|_| "historical checkpoint was not accepted")?;
    world
        .create_planned_service_continuation(destination, plan.seconds, plan.speed, &plan.frames)
        .map_err(
            |_| "new plan was not confirmed; inspect inputs and destination before retrying",
        )?;
    Ok(format!(
        r#"{{"scope":"one-historical-game-plan","agents":{count}}}"#
    ))
}

fn run(args: &[std::ffi::OsString], input: impl Read) -> Result<String, &'static str> {
    if let [flag, source, destination, decisions] = args
        && flag == "--plan"
    {
        return author(
            Path::new(source),
            Path::new(destination),
            Path::new(decisions),
            input,
        );
    }
    let [source, destination] = args else {
        return Err(
            "usage: simumonde-historical-game-receive [--plan] SOURCE NEW_FILE [DECISIONS] < LAYOUT",
        );
    };
    let recovered = receiver(input)?
        .world
        .recover_and_step_service_continuation(Path::new(source))
        .map_err(|_| "historical planned state was not accepted")?;
    recovered
        .world
        .create_service_continuation(Path::new(destination))
        .map_err(|_| "new checkpoint was not confirmed; inspect it before retrying")?;
    let slots = |rows: &[usize]| {
        rows.iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",")
    };
    Ok(format!(
        r#"{{"scope":"one-historical-game-step","tick":{},"time":{},"served_slots":[{}],"cancelled_external_food_slots":[{}]}}"#,
        recovered.tick.tick,
        recovered.tick.time,
        slots(&recovered.service.treated),
        slots(&recovered.cancelled_food),
    ))
}

fn acknowledge(mut response: String) -> io::Result<()> {
    response.push('\n');
    #[cfg(unix)]
    {
        use std::os::fd::AsFd;
        let mut out = std::fs::File::from(io::stdout().as_fd().try_clone_to_owned()?);
        out.write_all(response.as_bytes())?;
        out.flush()
    }
    #[cfg(windows)]
    {
        use std::{io::IsTerminal, os::windows::io::AsHandle};
        let stdout = io::stdout();
        if stdout.is_terminal() {
            // Keep the standard Unicode console conversion.
            let mut out = stdout.lock();
            out.write_all(response.as_bytes())?;
            return out.flush();
        }
        let mut out = std::fs::File::from(stdout.as_handle().try_clone_to_owned()?);
        out.write_all(response.as_bytes())?;
        out.flush()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let mut out = io::stdout().lock();
        out.write_all(response.as_bytes())?;
        out.flush()
    }
}

fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).take(5).collect::<Vec<_>>();
    match run(&args, io::stdin().lock()) {
        Ok(result) => {
            if acknowledge(result).is_ok() {
                ExitCode::SUCCESS
            } else {
                eprintln!("output already published; result was not acknowledged");
                ExitCode::FAILURE
            }
        }
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}
