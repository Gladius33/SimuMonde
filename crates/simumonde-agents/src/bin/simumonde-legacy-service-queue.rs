//! Offline historical game queue adapter. No clinical use or population logic.
use simumonde_agents::clinic_queue::{
    ClinicCandidate, ClinicReport, MAX_SERVICE_SNAPSHOT_SLOTS, ServiceWait, ServiceWaitSnapshot,
    standalone::{
        LegacyServiceFrame, LegacyServiceSchedule, MAX_SCRIPT_CANDIDATES, MAX_SERVICE_FRAMES,
    },
};
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;

const USAGE: &str = "Standalone historical game queue (fictional only)\n\
    init FILE CAPACITY TIME TICK\nstatus FILE\nmigrate-wait NEW_FILE\nadvance FILE TIME TICK TOKENS\nrun-script FILE\npreview-script FILE\nfork-script FILE NEW_FILE\ncompare-supply FILE LEFT_SCRIPT RIGHT_SCRIPT\n\
    advance reads the complete eligible roster as SLOT<TAB>LEGACY_SCORE rows, or empty stdin";
const INPUT_BYTES: usize = 64 * 1024;
const PROJECTION_BYTES: usize = 160 * 1024;
const SCRIPT_BYTES: usize = 768 * 1024;

fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).take(6).collect::<Vec<_>>();
    let result = run(&args, io::stdin().lock(), io::stdout().lock());
    if let Err(error) = result {
        let _ = writeln!(io::stderr().lock(), "{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run(
    args: &[std::ffi::OsString],
    input: impl Read,
    mut output: impl Write,
) -> Result<(), String> {
    let (schedule, report) = match args {
        [help] if help == "-h" || help == "--help" => {
            return writeln!(output, "{USAGE}").map_err(fail);
        }
        [command, path, capacity, now, tick] if command == "init" => {
            let schedule = LegacyServiceSchedule::new(
                parse(capacity, "CAPACITY")?,
                parse(now, "TIME")?,
                parse(tick, "TICK")?,
            )
            .map_err(fail)?;
            schedule.create(Path::new(path)).map_err(fail)?;
            (schedule, None)
        }
        [command, path] if command == "status" => (
            LegacyServiceSchedule::open(Path::new(path)).map_err(fail)?,
            None,
        ),
        [command, path] if command == "migrate-wait" => {
            let (snapshot, tick) = projection(input)?;
            let schedule = LegacyServiceSchedule::from_snapshot(&snapshot, tick).map_err(fail)?;
            schedule.create(Path::new(path)).map_err(fail)?;
            (schedule, None)
        }
        [command, path] if command == "run-script" || command == "preview-script" => {
            let frames = script(input)?;
            let path = Path::new(path);
            let (schedule, results) = if command == "preview-script" {
                let staged =
                    LegacyServiceSchedule::preview_sequence(path, &frames).map_err(fail)?;
                writeln!(output, "publication\tpreview-only").map_err(fail)?;
                staged
            } else {
                LegacyServiceSchedule::advance_sequence_published(path, &frames).map_err(fail)?
            };
            return describe_script(&mut output, &schedule, frames, results);
        }
        [command, source, destination] if command == "fork-script" => {
            let frames = script(input)?;
            let (schedule, results) = LegacyServiceSchedule::fork_sequence(
                Path::new(source),
                Path::new(destination),
                &frames,
            )
            .map_err(fail)?;
            writeln!(output, "publication\tnew-checkpoint").map_err(fail)?;
            return describe_script(&mut output, &schedule, frames, results);
        }
        [command, path, left, right] if command == "compare-supply" => {
            let left = script(std::fs::File::open(left).map_err(fail)?)?;
            let right = script(std::fs::File::open(right).map_err(fail)?)?;
            let [(a, ar), (b, br)] =
                LegacyServiceSchedule::compare_supply_sequences(Path::new(path), &left, &right)
                    .map_err(fail)?;
            let mut staged = b"publication\tcomparison-only\n".to_vec();
            writeln!(staged, "alternative\tleft").map_err(fail)?;
            describe_script(&mut staged, &a, left, ar)?;
            writeln!(staged, "alternative\tright").map_err(fail)?;
            describe_script(&mut staged, &b, right, br)?;
            return output.write_all(&staged).map_err(fail);
        }
        [command, path, now, tick, supply] if command == "advance" => {
            let supply = parse::<usize>(supply, "TOKENS")?;
            let candidates = frame(input)?;
            let (schedule, report) = LegacyServiceSchedule::advance_published(
                Path::new(path),
                parse(now, "TIME")?,
                parse(tick, "TICK")?,
                supply,
                &candidates,
            )
            .map_err(fail)?;
            (schedule, Some((supply, report)))
        }
        _ => return Err(USAGE.to_owned()),
    };
    describe(&mut output, &schedule, report)
}

fn describe_script(
    output: &mut impl Write,
    schedule: &LegacyServiceSchedule,
    frames: Vec<LegacyServiceFrame>,
    results: Vec<ClinicReport>,
) -> Result<(), String> {
    for (index, (frame, report)) in frames.iter().zip(results).enumerate() {
        writeln!(
            output,
            "frame-result\t{index}\t{}\t{}\t{}\t{}\t{}",
            frame.supply - report.treated.len(),
            report.treated.len(),
            report.wait_seconds,
            report.abandoned,
            report.abandoned_seconds,
        )
        .map_err(fail)?;
        for slot in report.treated {
            writeln!(output, "frame-served\t{index}\t{slot}").map_err(fail)?;
        }
    }
    describe(output, schedule, None)
}

fn parse<T: FromStr>(raw: &OsStr, field: &str) -> Result<T, String> {
    raw.to_str()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("invalid {field}"))
}

fn frame(input: impl Read) -> Result<Vec<ClinicCandidate>, String> {
    let mut buffer = String::new();
    input
        .take((INPUT_BYTES + 1) as u64)
        .read_to_string(&mut buffer)
        .map_err(fail)?;
    if buffer.len() > INPUT_BYTES || !buffer.is_ascii() {
        return Err("candidate frame must be bounded ASCII".into());
    }
    let mut candidates = Vec::new();
    for row in buffer.lines() {
        if candidates.len() >= MAX_SERVICE_SNAPSHOT_SLOTS {
            return Err("too many candidate rows".into());
        }
        let (slot, score) = row
            .split_once('\t')
            .ok_or("expected slot and synthetic score")?;
        candidates.push(ClinicCandidate {
            slot: slot.parse().map_err(|_| "invalid slot")?,
            health: score.parse().map_err(|_| "invalid synthetic score")?,
        });
    }
    Ok(candidates)
}

fn projection(input: impl Read) -> Result<(ServiceWaitSnapshot, u64), String> {
    let mut buffer = String::new();
    input
        .take((PROJECTION_BYTES + 1) as u64)
        .read_to_string(&mut buffer)
        .map_err(fail)?;
    if buffer.len() > PROJECTION_BYTES || !buffer.is_ascii() || !buffer.ends_with('\n') {
        return Err("projection must be bounded newline-terminated ASCII".into());
    }
    let mut lines = buffer.lines();
    let counted = match lines.next() {
        Some("SM-LEGACY-GAME-QUEUE-V1") => false,
        Some("SM-LEGACY-GAME-QUEUE-V2") => true,
        _ => return Err("unsupported queue projection header".into()),
    };
    let mut header = lines.next().ok_or("missing queue frontier")?.split('\t');
    let capacity: usize = parse(
        OsStr::new(header.next().ok_or("missing capacity")?),
        "CAPACITY",
    )?;
    let observed_at = parse(OsStr::new(header.next().ok_or("missing time")?), "TIME")?;
    let tick = parse(OsStr::new(header.next().ok_or("missing tick")?), "TICK")?;
    if !(1..=MAX_SERVICE_SNAPSHOT_SLOTS).contains(&capacity) {
        return Err("projection capacity out of bounds".into());
    }
    let declared = if counted {
        let count = parse::<usize>(
            OsStr::new(header.next().ok_or("missing declared wait count")?),
            "COUNT",
        )?;
        if count > capacity {
            return Err("declared wait count exceeds capacity".into());
        }
        Some(count)
    } else {
        None
    };
    if header.next().is_some() {
        return Err("unexpected queue frontier field".into());
    }

    let mut waiting = Vec::new();
    for row in lines {
        if waiting.len() >= declared.unwrap_or(capacity) {
            return Err("more waiting rows than declared".into());
        }
        let (slot, since) = row.split_once('\t').ok_or("invalid waiting row")?;
        waiting.push(ServiceWait {
            slot: parse(OsStr::new(slot), "SLOT")?,
            since: parse(OsStr::new(since), "SINCE")?,
        });
    }
    if declared.is_some_and(|count| count != waiting.len()) {
        return Err("waiting rows incomplete".into());
    }
    Ok((
        ServiceWaitSnapshot {
            observed_at,
            capacity,
            waiting,
        },
        tick,
    ))
}

fn script(input: impl Read) -> Result<Vec<LegacyServiceFrame>, String> {
    let mut buffer = String::new();
    input
        .take((SCRIPT_BYTES + 1) as u64)
        .read_to_string(&mut buffer)
        .map_err(fail)?;
    if buffer.len() > SCRIPT_BYTES || !buffer.is_ascii() || !buffer.ends_with('\n') {
        return Err("script must be bounded newline-terminated ASCII".into());
    }
    let mut rows = buffer.lines();
    if rows.next() != Some("SM-LEGACY-GAME-QUEUE-SCRIPT-V1") {
        return Err("unsupported queue script header".into());
    }
    let mut frames = Vec::<LegacyServiceFrame>::new();
    let mut candidates = 0;
    for row in rows {
        let mut fields = row.split('\t');
        match (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) {
            (Some("frame"), Some(now), Some(tick), Some(supply), None) => {
                if frames.len() >= MAX_SERVICE_FRAMES {
                    return Err("too many script frames".into());
                }
                frames.push(LegacyServiceFrame {
                    now: parse(OsStr::new(now), "TIME")?,
                    tick: parse(OsStr::new(tick), "TICK")?,
                    supply: parse(OsStr::new(supply), "TOKENS")?,
                    candidates: Vec::new(),
                });
            }
            (Some("candidate"), Some(slot), Some(score), None, None) => {
                let frame = frames.last_mut().ok_or("candidate before first frame")?;
                if candidates >= MAX_SCRIPT_CANDIDATES
                    || frame.candidates.len() >= MAX_SERVICE_SNAPSHOT_SLOTS
                {
                    return Err("too many script candidates".into());
                }
                frame.candidates.push(ClinicCandidate {
                    slot: parse(OsStr::new(slot), "SLOT")?,
                    health: parse(OsStr::new(score), "SCORE")?,
                });
                candidates += 1;
            }
            _ => return Err("malformed script row".into()),
        }
    }
    if frames.is_empty() {
        return Err("missing script frames".into());
    }
    Ok(frames)
}

fn describe(
    mut out: impl Write,
    schedule: &LegacyServiceSchedule,
    report: Option<(usize, ClinicReport)>,
) -> Result<(), String> {
    let snapshot = schedule.snapshot().map_err(fail)?;
    writeln!(out, "scope\tlegacy-gameplay-service-queue").map_err(fail)?;
    writeln!(
        out,
        "frontier\t{}\t{}\t{}",
        snapshot.observed_at,
        schedule.tick(),
        snapshot.capacity
    )
    .map_err(fail)?;
    if let Some((supply, report)) = report {
        writeln!(
            out,
            "result\t{}\t{}\t{}\t{}\t{}",
            supply - report.treated.len(),
            report.treated.len(),
            report.wait_seconds,
            report.abandoned,
            report.abandoned_seconds,
        )
        .map_err(fail)?;
        for slot in report.treated {
            writeln!(out, "served\t{slot}").map_err(fail)?;
        }
    }
    for wait in snapshot.waiting {
        writeln!(out, "waiting\t{}\t{}", wait.slot, wait.since).map_err(fail)?;
    }
    Ok(())
}

fn fail(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
