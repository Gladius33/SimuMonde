//! Standalone historical gameplay meters. Not a model of human health.
use simumonde_legacy_needs::{GameplayMeters, LegacyNeeds, LegacyNeedsCheckpoint, LegacyNeedsStep};
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions, hard_link, remove_file, rename};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;

const MAGIC: &[u8; 8] = b"SMGNED01";
const BODY_LEN: usize = MAGIC.len() + 8 + 2 + 4 + 4;
const FILE_LEN: usize = BODY_LEN + 4;
const TIME_LIMIT: f64 = 9_007_199_254_740_991.0;
const SCRIPT_BYTES: usize = 32 * 1024;
const SCRIPT_ROWS: usize = 128;
const USAGE: &str = "Usage: simumonde-gameplay-needs init <checkpoint> <sim-seconds> <hunger:0..100> <energy:0..100>\n       simumonde-gameplay-needs status <checkpoint>\n       simumonde-gameplay-needs step <checkpoint> <sim-seconds> <rest-at-destination|other>\n       simumonde-gameplay-needs run <checkpoint>  # stdin rows: <sim-seconds> <rest-at-destination|other>\nAbstract historical gameplay only, not a medical model.";

fn fail(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

// CRC32/ISO-HDLC over the version and fixed typed payload; not authentication.
fn checksum(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (0_u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}

fn encode(needs: &LegacyNeeds) -> [u8; FILE_LEN] {
    let state = needs.checkpoint();
    let mut bytes = [0; FILE_LEN];
    bytes[..8].copy_from_slice(MAGIC);
    bytes[8..16].copy_from_slice(&state.last_update.to_le_bytes());
    bytes[16] = state.meters.hunger;
    bytes[17] = state.meters.energy;
    bytes[18..22].copy_from_slice(&state.meters.hunger_remainder.to_le_bytes());
    bytes[22..26].copy_from_slice(&state.meters.energy_remainder.to_le_bytes());
    let crc = checksum(&bytes[..BODY_LEN]);
    bytes[BODY_LEN..].copy_from_slice(&crc.to_le_bytes());
    bytes
}

fn decode(bytes: &[u8]) -> Result<LegacyNeeds, String> {
    let bytes = <[u8; FILE_LEN]>::try_from(bytes).map_err(|_| "wrong gameplay checkpoint size")?;
    let [magic @ .., a, b, c, d] = bytes;
    if !magic.starts_with(MAGIC) || checksum(&magic) != u32::from_le_bytes([a, b, c, d]) {
        return Err("invalid gameplay checkpoint version or checksum".into());
    }
    let timestamp = f64::from_le_bytes(bytes[8..16].try_into().map_err(fail)?);
    if !(0.0..=TIME_LIMIT).contains(&timestamp) {
        return Err("saved time exceeds the gameplay clock bounds".into());
    }
    LegacyNeeds::from_checkpoint(LegacyNeedsCheckpoint {
        last_update: timestamp,
        meters: GameplayMeters {
            hunger: bytes[16],
            energy: bytes[17],
            hunger_remainder: f32::from_le_bytes(bytes[18..22].try_into().map_err(fail)?),
            energy_remainder: f32::from_le_bytes(bytes[22..26].try_into().map_err(fail)?),
        },
    })
    .map_err(fail)
}

fn load(path: &Path) -> Result<LegacyNeeds, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(fail)?
        .take((FILE_LEN + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(fail)?;
    decode(&bytes)
}

fn publish(path: &Path, state: &LegacyNeeds, create: bool) -> Result<(), String> {
    let path = std::path::absolute(path).map_err(fail)?;
    let parent = path.parent().ok_or("missing checkpoint parent")?;
    let destination = path.file_name().ok_or("missing checkpoint filename")?;
    for counter in 0..64 {
        let name = format!(".simumonde-needs-stage-{}-{counter}", std::process::id());
        if destination
            .to_str()
            .is_some_and(|dest| dest.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        let temporary = parent.join(name);
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(fail(error)),
        };
        let synced = file
            .write_all(&encode(state))
            .and_then(|()| file.sync_all());
        drop(file);
        let result = synced.and_then(|()| {
            if create {
                hard_link(&temporary, &path)
            } else {
                rename(&temporary, &path)
            }
        });
        if create || result.is_err() {
            let _ = remove_file(&temporary);
        }
        return result.map_err(fail);
    }
    Err("could not reserve a checkpoint staging path".into())
}

fn timestamp(value: &str) -> Result<f64, &'static str> {
    value
        .parse()
        .ok()
        .filter(|n| (0.0..=TIME_LIMIT).contains(n))
        .ok_or("simulation time must be finite and in 0..=9007199254740991 seconds")
}

fn meter(value: &OsStr) -> Result<u8, &'static str> {
    value
        .to_str()
        .filter(|value| {
            !value.is_empty() && value.len() <= 3 && value.bytes().all(|b| b.is_ascii_digit())
        })
        .and_then(|value| value.parse::<u8>().ok())
        .filter(|&value| value <= 100)
        .ok_or("meter must be an integer in 0..=100")
}

fn mode(value: &str) -> Result<bool, &'static str> {
    match value {
        "rest-at-destination" => Ok(true),
        "other" => Ok(false),
        _ => Err("activity must be rest-at-destination or other"),
    }
}

fn state_json(owner: &LegacyNeeds) -> String {
    let state = owner.checkpoint();
    let GameplayMeters {
        hunger,
        energy,
        hunger_remainder,
        energy_remainder,
    } = state.meters;
    format!(
        r#"{{"scope":"historical-gameplay-only","sim_seconds":{},"hunger":{hunger},"energy":{energy},"hunger_remainder_bits":{},"energy_remainder_bits":{}}}"#,
        state.last_update,
        hunger_remainder.to_bits(),
        energy_remainder.to_bits()
    )
}

fn step_json(owner: &LegacyNeeds, step: LegacyNeedsStep) -> String {
    format!(
        r#"{{"elapsed":{},"hunger_delta":{},"energy_delta":{},"state":{}}}"#,
        step.elapsed,
        step.delta.hunger,
        step.delta.energy,
        state_json(owner)
    )
}

fn script(path: &Path, input: impl Read) -> Result<String, String> {
    let mut bytes = Vec::new();
    input
        .take((SCRIPT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(fail)?;
    if bytes.len() > SCRIPT_BYTES {
        return Err("gameplay script exceeds 32 KiB".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(fail)?;
    let mut owner = load(path)?;
    let mut events = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let data = line.split('#').next().unwrap_or("").trim();
        if data.is_empty() {
            continue;
        }
        if events.len() == SCRIPT_ROWS {
            return Err("gameplay script exceeds 128 steps".into());
        }
        let mut fields = data.split_ascii_whitespace();
        let (Some(time), Some(activity), None) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(format!("invalid script row {}", index + 1));
        };
        let step = owner
            .step(timestamp(time)?, mode(activity)?)
            .map_err(|error| format!("invalid step on row {}: {error:?}", index + 1))?;
        events.push(step_json(&owner, step));
    }
    if events.is_empty() {
        return Err("empty gameplay script".into());
    }
    publish(path, &owner, false)?;
    Ok(format!(
        r#"{{"state":{},"events":[{}]}}"#,
        state_json(&owner),
        events.join(",")
    ))
}

fn run(args: &[OsString]) -> Result<String, String> {
    match args {
        [help] if help == "-h" || help == "--help" => Ok(USAGE.to_owned()),
        [op, path, time, hunger, energy] if op == "init" => {
            let now = timestamp(time.to_str().ok_or("time must be numeric")?)?;
            let owner = LegacyNeeds::new(now, meter(hunger)?, meter(energy)?).map_err(fail)?;
            publish(Path::new(path), &owner, true)?;
            Ok(state_json(&owner))
        }
        [op, path] if op == "status" => Ok(state_json(&load(Path::new(path))?)),
        [op, path, time, activity] if op == "step" => {
            let now = timestamp(time.to_str().ok_or("time must be numeric")?)?;
            let rest = mode(activity.to_str().ok_or("invalid activity")?)?;
            let path = Path::new(path);
            let mut owner = load(path)?;
            let step = owner.step(now, rest).map_err(fail)?;
            publish(path, &owner, false)?;
            Ok(step_json(&owner, step))
        }
        [op, path] if op == "run" => script(Path::new(path), io::stdin().lock()),
        _ => Err(USAGE.to_owned()),
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let result =
        run(&args).and_then(|response| writeln!(io::stdout().lock(), "{response}").map_err(fail));
    if let Err(error) = result {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
