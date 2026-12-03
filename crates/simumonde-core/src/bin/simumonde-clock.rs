//! Native persistent simulation clock CLI, not a network server or world driver.
use simumonde_core::command_transaction::CommandOutcome;
use simumonde_core::scheduler::{Config, SchedulerSnapshot};
use simumonde_core::scheduler_checkpoint::PersistentClock;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "Usage:\n  simumonde-clock init <checkpoint>\n  simumonde-clock status <checkpoint>\n  simumonde-clock advance <checkpoint> <receipt-key> <elapsed-ms>";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match run(&args) {
        Ok(response) => match writeln!(io::stdout().lock(), "{response}") {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                let _ = writeln!(io::stderr().lock(), "cannot write result: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[OsString]) -> Result<String, String> {
    match args {
        [help] if help == "--help" || help == "-h" => Ok(USAGE.to_owned()),
        [command, path] if command == "init" || command == "status" => {
            let path = Path::new(path);
            let clock = if command == "init" {
                PersistentClock::create(path, Config::default())
            } else {
                PersistentClock::open(path)
            }
            .map_err(|error| {
                format!(
                    "cannot {command}: {error:?}",
                    command = command.to_string_lossy()
                )
            })?;
            clock
                .status()
                .map(status_json)
                .map_err(|error| format!("invalid clock state: {error:?}"))
        }
        [command, path, key, elapsed] if command == "advance" => {
            let key = key.to_str().ok_or("receipt key must be ASCII")?;
            let elapsed = elapsed
                .to_str()
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| value.is_finite() && *value >= 0.0)
                .ok_or("elapsed-ms must be a finite nonnegative number")?;
            let mut clock = PersistentClock::open(Path::new(path))
                .map_err(|error| format!("cannot open clock: {error:?}"))?;
            match clock
                .advance(key, elapsed)
                .map_err(|error| format!("cannot advance clock: {error:?}"))?
            {
                CommandOutcome::Applied(ticks) => {
                    Ok(format!(r#"{{"outcome":"applied","ticks":{ticks}}}"#))
                }
                CommandOutcome::Replayed(ticks) => {
                    Ok(format!(r#"{{"outcome":"replayed","ticks":{ticks}}}"#))
                }
            }
        }
        _ => Err(USAGE.to_owned()),
    }
}

fn status_json(status: SchedulerSnapshot) -> String {
    let c = status.config;
    let s = status.counters;
    format!(
        concat!(
            r#"{{"config":{{"tick_ms":{},"max_catch_up":{},"max_gap_ms":{},"max_debt_ms":{}}},"#,
            r#""counters":{{"ticks":{},"last_batch":{},"debt_ms":{},"dropped_ms":{},"gap_events":{},"catch_up_events":{}}}}}"#,
        ),
        c.tick_ms,
        c.max_catch_up,
        c.max_gap_ms,
        c.max_debt_ms,
        s.ticks,
        s.last_batch,
        s.debt_ms,
        s.dropped_ms,
        s.gap_events,
        s.catch_up_events,
    )
}
