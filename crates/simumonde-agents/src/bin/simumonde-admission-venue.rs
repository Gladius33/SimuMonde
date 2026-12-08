//! Neutral, standalone finite geometry admission demo.
use simumonde_agents::{
    admission::{
        Request,
        venue::{AdmissionVenue, MAX_VENUE_RESIDENTS, VenueSnapshot},
    },
    occupancy::Rectangle,
};
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;

const USAGE: &str = "Neutral single venue:\n  preflight (reads explicit projection on stdin)\n  seed NEW_FILE (reads explicit projection on stdin)\n  status FILE\n  set-limit FILE LIMIT|reset\n  attempt FILE SLOT X Y TIME\n  cancel FILE SLOT TIME\n  prune FILE TIME TTL";
const MAX_BYTES: usize = 256 * 1024;

fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).take(7).collect::<Vec<_>>();
    match run(&args, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(
    args: &[std::ffi::OsString],
    input: impl Read,
    mut output: impl Write,
) -> Result<(), String> {
    let (venue, admitted) = match args {
        [help] if help == "-h" || help == "--help" => {
            return writeln!(output, "{USAGE}").map_err(error);
        }
        [operation] if operation == "preflight" => {
            let saved = read_projection(input)?;
            let typed = AdmissionVenue::from_snapshot(&saved).map_err(error)?;
            let payload = typed.verified_seed_payload_len().map_err(error)?;
            return writeln!(
                output,
                r#"{{"scope":"neutral-admission-venue-preflight-v1","residents":{},"places":{},"waiting":{},"payload_bytes":{payload},"published":false}}"#,
                saved.positions.len(),
                1,
                saved.waiting.len(),
            )
            .map_err(error);
        }
        [operation, file] if operation == "seed" => {
            let venue = AdmissionVenue::from_snapshot(&read_projection(input)?).map_err(error)?;
            venue.create_file(Path::new(file)).map_err(error)?;
            (venue, None)
        }
        [operation, file] if operation == "status" => (
            AdmissionVenue::open_file(Path::new(file)).map_err(error)?,
            None,
        ),
        [operation, file, limit] if operation == "set-limit" => {
            let limit = if limit == "reset" {
                None
            } else {
                Some(as_value(limit, "limit")?)
            };
            (
                AdmissionVenue::limit_file(Path::new(file), limit).map_err(error)?,
                None,
            )
        }
        [operation, file, slot, now] if operation == "cancel" => {
            let (venue, cancelled) = AdmissionVenue::cancel_wait_file(
                Path::new(file),
                as_value(slot, "slot")?,
                as_value(now, "time")?,
            )
            .map_err(error)?;
            writeln!(output, "cancelled\t{}", u8::from(cancelled)).map_err(error)?;
            (venue, None)
        }
        [operation, file, now, ttl] if operation == "prune" => {
            let (venue, expired) = AdmissionVenue::expire_waits_file(
                Path::new(file),
                as_value(now, "time")?,
                as_value(ttl, "ttl")?,
            )
            .map_err(error)?;
            writeln!(output, "pruned\t{}", expired.len()).map_err(error)?;
            for slot in expired {
                writeln!(output, "expired\t{slot}").map_err(error)?;
            }
            (venue, None)
        }
        [operation, file, slot, x, y, now] if operation == "attempt" => {
            let (venue, admitted) = AdmissionVenue::attempt_file(
                Path::new(file),
                as_value(slot, "slot")?,
                [as_value(x, "x")?, as_value(y, "y")?],
                as_value(now, "time")?,
            )
            .map_err(error)?;
            (venue, Some(admitted))
        }
        _ => return Err(USAGE.to_owned()),
    };
    describe(&mut output, &venue, admitted)
}

fn read_projection(input: impl Read) -> Result<VenueSnapshot, String> {
    let mut buffer = String::new();
    input
        .take((MAX_BYTES + 1) as u64)
        .read_to_string(&mut buffer)
        .map_err(error)?;
    if buffer.len() > MAX_BYTES || !buffer.is_ascii() || !buffer.ends_with('\n') {
        return Err("expected bounded newline-terminated ASCII".into());
    }
    let mut lines = buffer.lines();
    if lines.next() != Some("SM-NEUTRAL-ADMISSION-V1") {
        return Err("invalid neutral admission header".into());
    }
    let mut header = lines.next().ok_or("venue header is required")?.split('\t');
    let (
        Some("venue"),
        Some(x),
        Some(y),
        Some(width),
        Some(height),
        Some(default),
        Some(active),
        Some(now),
        None,
    ) = (
        header.next(),
        header.next(),
        header.next(),
        header.next(),
        header.next(),
        header.next(),
        header.next(),
        header.next(),
        header.next(),
    )
    else {
        return Err("invalid venue header".into());
    };
    let mut result = VenueSnapshot {
        rectangle: Rectangle {
            x: token(x, "x")?,
            y: token(y, "y")?,
            width: token(width, "width")?,
            height: token(height, "height")?,
        },
        default_limit: token(default, "default limit")?,
        active_limit: token(active, "active limit")?,
        now: token(now, "time")?,
        positions: vec![],
        waiting: vec![],
    };
    for row in lines {
        let mut fields = row.split('\t');
        let (Some(kind), Some(slot), Some(a), Some(b), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err("invalid admission row".into());
        };
        match kind {
            "resident"
                if result.waiting.is_empty()
                    && result.positions.len() < MAX_VENUE_RESIDENTS
                    && token::<usize>(slot, "slot")? == result.positions.len() =>
            {
                result
                    .positions
                    .push([token(a, "position x")?, token(b, "position y")?]);
            }
            "wait" if result.waiting.len() < result.positions.len() => {
                result.waiting.push(Request {
                    id: token(slot, "wait slot")?,
                    first: token(a, "first")?,
                    last: token(b, "last")?,
                });
            }
            _ => return Err("unsupported or out-of-order admission row".into()),
        }
    }
    Ok(result)
}

fn describe(
    mut out: impl Write,
    venue: &AdmissionVenue,
    admitted: Option<bool>,
) -> Result<(), String> {
    let snapshot = venue.snapshot();
    let load = venue.load();
    writeln!(out, "scope\tneutral-admission-venue").map_err(error)?;
    writeln!(out, "time\t{}", snapshot.now).map_err(error)?;
    writeln!(
        out,
        "load\t{}\t{}\t{}\t{}",
        load.capacity,
        load.occupants,
        load.over_capacity,
        snapshot.waiting.len()
    )
    .map_err(error)?;
    if let Some(flag) = admitted {
        writeln!(out, "movement\t{}", u8::from(flag)).map_err(error)?;
    }
    for (slot, [x, y]) in snapshot.positions.into_iter().enumerate() {
        writeln!(out, "resident\t{slot}\t{x}\t{y}").map_err(error)?;
    }
    for row in snapshot.waiting {
        writeln!(out, "wait\t{}\t{}\t{}", row.id, row.first, row.last).map_err(error)?;
    }
    Ok(())
}

fn as_value<T: FromStr>(raw: &OsStr, field: &str) -> Result<T, String> {
    raw.to_str()
        .ok_or_else(|| format!("invalid {field}"))
        .and_then(|v| token(v, field))
}

fn token<T: FromStr>(text: &str, field: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("invalid {field}"))
}

fn error(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
