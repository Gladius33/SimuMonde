#![forbid(unsafe_code)]

//! External host: one fixed artificial inert trial on the neutral core clock.
mod adapter;
mod program_adapter;
mod program_host;

use adapter::{PHASE, PROCESSORS, SCHEMA, SPECS, initial};
use simumonde_core::{
    command_transaction::CommandOutcome,
    extension_checkpoint::{ClockedExtensionCheckpoint, ClockedExtensionCommand, ExtensionSection},
    scheduler::Config,
};
use simumonde_medical::reciprocal_inert_trial::ReciprocalInertTrial;
use std::{fmt::Write as _, path::Path, process::ExitCode};

const TICK_MS: u64 = 1000;
const MAX_INPUT_MS: u64 = 4000;
const PAUSE_INTERVAL_MS: f64 = 777.0;
const CONFIG: Config = Config {
    tick_ms: 1000.0,
    max_catch_up: 4,
    max_gap_ms: 4000.0,
    max_debt_ms: 4000.0,
};
type Owner<'a> = ClockedExtensionCheckpoint<'a, &'static str>;

fn integer(value: &str) -> Result<u64, String> {
    if value.is_empty()
        || (value.len() > 1 && value.starts_with('0'))
        || !value.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("expected a canonical nonnegative decimal integer".into());
    }
    value.parse().map_err(|_| "integer out of range".into())
}

fn report(owner: &Owner<'_>, replayed: Option<bool>) -> Result<String, String> {
    let clock = owner
        .clock_status()
        .map_err(|error| format!("clock rejected: {error:?}"))?;
    if clock.config.tick_ms != CONFIG.tick_ms
        || clock.config.max_catch_up != CONFIG.max_catch_up
        || clock.config.max_gap_ms != CONFIG.max_gap_ms
        || clock.config.max_debt_ms != CONFIG.max_debt_ms
    {
        return Err("unexpected clock configuration".into());
    }
    let ticks = clock.counters.ticks;
    let model_ms = ticks
        .checked_mul(TICK_MS)
        .ok_or("clock frontier overflow")?;
    let checkpoint = owner.get(SCHEMA).ok_or("model section missing")?;
    let model = ReciprocalInertTrial::decode_checkpoint(checkpoint)
        .map_err(|error| format!("model rejected: {error:?}"))?;
    if model.elapsed_ms() != model_ms {
        return Err("clock/model frontier mismatch".into());
    }
    let mut hex = String::with_capacity(checkpoint.len() * 2);
    for &byte in checkpoint {
        write!(&mut hex, "{byte:02x}").expect("writing to a String is infallible");
    }
    let replayed = match replayed {
        Some(true) => "true",
        Some(false) => "false",
        None => "null",
    };
    Ok(format!(
        r#"{{"schema":"p01-core-integration-v1","revision":{},"ticks":{ticks},"model_ms":{model_ms},"replayed":{replayed},"checkpoint_hex":"{hex}"}}"#,
        owner.revision(),
    ))
}

fn run(args: &[String]) -> Result<String, String> {
    if args
        .first()
        .is_some_and(|verb| verb.starts_with("authored-"))
    {
        return program_host::run(args);
    }
    match args {
        [command, file] if command == "init" => {
            let model = initial()?;
            if model.elapsed_ms() != 0 { return Err("initial model frontier is not zero".into()); }
            let payload = model.encode_checkpoint();
            let owner = Owner::create(Path::new(file), &SPECS,
                &[ExtensionSection { schema: SCHEMA, payload: &payload }], PHASE, &PROCESSORS, CONFIG)
                .map_err(|error| format!("init rejected: {error:?}"))?;
            report(&owner, None)
        }
        [command, file] if command == "status" => {
            let owner = Owner::open(Path::new(file), &SPECS, PHASE, &PROCESSORS)
                .map_err(|error| format!("open rejected: {error:?}"))?;
            report(&owner, None)
        }
        [command, file, key, revision, ..]
            if (command == "advance" && args.len() == 5) || (command == "pause" && args.len() == 4) =>
        {
            let paused = command == "pause";
            let expected_revision = integer(revision)?;
            let elapsed_ms = if paused { PAUSE_INTERVAL_MS } else {
                let milliseconds = integer(&args[4])?;
                if milliseconds > MAX_INPUT_MS { return Err("elapsed exceeds 4000 ms".into()); }
                milliseconds as f64
            };
            let mut owner = Owner::open(Path::new(file), &SPECS, PHASE, &PROCESSORS)
                .map_err(|error| format!("open rejected: {error:?}"))?;
            // Refuse to submit against a structurally valid but misaligned open owner.
            report(&owner, None)?;
            let result = owner.submit(ClockedExtensionCommand {
                key, phase_id: PHASE, expected_revision, elapsed_ms, paused,
            }).map_err(|error| format!("submit rejected: {error:?}"))?;
            report(&owner, Some(matches!(result, CommandOutcome::Replayed(_))))
        }
        _ => Err("usage: init FILE | status FILE | advance FILE KEY EXPECTED_REV ELAPSED_MS | pause FILE KEY EXPECTED_REV".into()),
    }
}

fn main() -> ExitCode {
    let result = std::env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "arguments must be UTF-8".to_string())
        })
        .collect::<Result<Vec<_>, _>>()
        .and_then(|args| run(&args));
    match result {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}
