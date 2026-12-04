//! External host commands for a data-only fictional authored inert program.
use crate::program_adapter::{PHASE, PROCESSORS, SCHEMA, SPECS, initial, inspect};
use crate::{CONFIG, MAX_INPUT_MS, Owner, PAUSE_INTERVAL_MS, TICK_MS, integer};
use simumonde_core::{
    command_transaction::CommandOutcome,
    extension_checkpoint::{ClockedExtensionCommand, ExtensionSection},
};
use simumonde_medical::authored_program::MAX_AUTHORED_PROGRAM_BYTES;
use std::{
    fmt::Write as _,
    fs::{self, File},
    io::Read,
    path::Path,
};

fn read_program(path: &Path) -> Result<Vec<u8>, String> {
    let io = |error: std::io::Error| format!("program read rejected: {error}");
    let metadata = fs::symlink_metadata(path).map_err(io)?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_AUTHORED_PROGRAM_BYTES as u64 {
        return Err("program must be a bounded regular file, not a symlink".into());
    }
    let file = File::open(path).map_err(io)?;
    let metadata = file.metadata().map_err(io)?;
    if !metadata.is_file() || metadata.len() > MAX_AUTHORED_PROGRAM_BYTES as u64 {
        return Err("program must be a bounded regular file".into());
    }
    let mut raw = Vec::new();
    file.take((MAX_AUTHORED_PROGRAM_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(io)?;
    if raw.is_empty() || raw.len() > MAX_AUTHORED_PROGRAM_BYTES {
        return Err("program length outside bounds".into());
    }
    Ok(raw)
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
    let raw = owner.get(SCHEMA).ok_or("authored model section missing")?;
    let (_, model, phases) = inspect(raw)?;
    if model.elapsed_ms() != model_ms || ticks > phases as u64 {
        return Err("authored clock/model frontier mismatch".into());
    }
    let checkpoint = model.encode_checkpoint();
    let mut hex = String::with_capacity(checkpoint.len() * 2);
    for byte in checkpoint {
        write!(&mut hex, "{byte:02x}").expect("writing to String is infallible");
    }
    let replayed = match replayed {
        Some(true) => "true",
        Some(false) => "false",
        None => "null",
    };
    Ok(format!(
        r#"{{"schema":"p01-core-authored-integration-v1","revision":{},"ticks":{ticks},"model_ms":{model_ms},"replayed":{replayed},"phases":{phases},"checkpoint_hex":"{hex}"}}"#,
        owner.revision(),
    ))
}

fn open(file: &str) -> Result<Owner<'static>, String> {
    Owner::open(Path::new(file), &SPECS, PHASE, &PROCESSORS)
        .map_err(|error| format!("authored open rejected: {error:?}"))
}

pub fn run(args: &[String]) -> Result<String, String> {
    match args {
        [command, file, program] if command == "authored-init" => {
            let source = read_program(Path::new(program))?;
            let payload = initial(&source)?;
            let owner = Owner::create(
                Path::new(file),
                &SPECS,
                &[ExtensionSection {
                    schema: SCHEMA,
                    payload: &payload,
                }],
                PHASE,
                &PROCESSORS,
                CONFIG,
            )
            .map_err(|error| format!("authored init rejected: {error:?}"))?;
            report(&owner, None)
        }
        [command, file] if command == "authored-status" => report(&open(file)?, None),
        [command, file, key, revision, ..]
            if (command == "authored-advance" && args.len() == 5)
                || (command == "authored-pause" && args.len() == 4) =>
        {
            let paused = command == "authored-pause";
            let expected_revision = integer(revision)?;
            let elapsed_ms = if paused {
                PAUSE_INTERVAL_MS
            } else {
                let milliseconds = integer(&args[4])?;
                if milliseconds > MAX_INPUT_MS {
                    return Err("elapsed exceeds 4000 ms".into());
                }
                milliseconds as f64
            };
            let mut owner = open(file)?;
            report(&owner, None)?;
            let receipt = owner
                .submit(ClockedExtensionCommand {
                    key,
                    phase_id: PHASE,
                    expected_revision,
                    elapsed_ms,
                    paused,
                })
                .map_err(|error| format!("authored submit rejected: {error:?}"))?;
            report(&owner, Some(matches!(receipt, CommandOutcome::Replayed(_))))
        }
        _ => Err("usage: authored-init FILE PROGRAM | authored-status FILE | authored-advance FILE KEY EXPECTED_REV ELAPSED_MS | authored-pause FILE KEY EXPECTED_REV".into()),
    }
}
