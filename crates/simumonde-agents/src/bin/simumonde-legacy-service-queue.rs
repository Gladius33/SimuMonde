//! Offline historical game queue adapter. No clinical use or population logic.
use simumonde_agents::clinic_queue::{
    ClinicCandidate, ClinicReport, MAX_SERVICE_SNAPSHOT_SLOTS, standalone::LegacyServiceSchedule,
};
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;

const USAGE: &str = "Standalone historical game queue (fictional only)\n\
    init FILE CAPACITY TIME TICK\nstatus FILE\nadvance FILE TIME TICK TOKENS\n\
    advance reads the complete eligible roster as SLOT<TAB>LEGACY_SCORE rows, or empty stdin";
const INPUT_BYTES: usize = 64 * 1024;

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
