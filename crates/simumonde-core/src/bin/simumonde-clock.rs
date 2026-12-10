//! Native persistent simulation clock CLI, not a network server or world driver.
use simumonde_core::command_checkpoint::{
    CheckpointError, ExactReplacement, RecoveryFile, TypedRecoveryFile, inspect_recovery,
};
use simumonde_core::command_receipts::RECEIPT_LIMIT;
use simumonde_core::command_transaction::CommandOutcome;
use simumonde_core::scheduler::{Config, SchedulerSnapshot};
use simumonde_core::scheduler_checkpoint::{
    AtomicClockScriptError, CLOCK_ATOMIC_SCRIPT_MAX, CLOCK_RECEIPT_QUERY_MAX, ClockError,
    ClockReceiptCheck, ClockReceiptQuery, LeasedPersistentClock, PersistentClock,
    ReviewedClockScript, ReviewedScriptMatch,
};
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;

#[path = "support/clock_absolute.rs"]
mod clock_absolute;

const USAGE: &str = "Usage:\n  simumonde-clock init <checkpoint>\n  simumonde-clock status <checkpoint>\n  simumonde-clock recovery-check <checkpoint> <explicit-staging-file>\n  simumonde-clock recovery-verify <checkpoint> <explicit-staging-file>\n  simumonde-clock receipt-check <published-checkpoint> <advance|pause> <receipt-key> <elapsed-ms>\n  simumonde-clock receipt-check-list <published-checkpoint>  # reads advance|pause <receipt-key> <elapsed-ms> rows from stdin\n  simumonde-clock backup <published-checkpoint> <unused-output>\n  simumonde-clock backup-reviewed <published-checkpoint> <reviewed-checkpoint> <unused-output>\n  simumonde-clock compare <published-left> <published-right>\n  simumonde-clock advance <checkpoint> <receipt-key> <elapsed-ms>\n  simumonde-clock script|script-atomic|script-atomic-preview <checkpoint>  # reads advance|pause <receipt-key> <elapsed-ms> rows from stdin\n  simumonde-clock script-reviewed-preview|script-reviewed-resume <checkpoint> <pre-script-origin> <applied-prefix>  # reads the original ordered rows from stdin\n  simumonde-clock inspect-absolute <tick-ms> <max-catch-up> <max-gap-ms> <max-debt-ms>  # read-only synthetic TSV from stdin";
const SCRIPT_BYTE_LIMIT: usize = 256 * 1024;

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
        [command, args @ ..] if command == "inspect-absolute" => {
            clock_absolute::inspect(args, io::stdin().lock()).map(|mut trace| {
                if trace.ends_with('\n') {
                    trace.pop();
                }
                trace
            })
        }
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
        [command, left, right] if command == "compare" => {
            let comparison = PersistentClock::compare(Path::new(left), Path::new(right))
                .map_err(|error| format!("cannot compare clocks: {error:?}"))?;
            Ok(format!(
                concat!(
                    "{{\"scope\":\"published-clock-v2\",\"exact_bytes\":{},\"same_clock_state\":{},",
                    "\"left_ticks\":{},\"right_ticks\":{},\"matching_receipts\":{},",
                    "\"conflicting_receipts\":{},\"left_only_receipts\":{},\"right_only_receipts\":{}}}"
                ),
                comparison.exact_bytes,
                comparison.same_clock_state,
                comparison.left_ticks,
                comparison.right_ticks,
                comparison.matching_receipts,
                comparison.conflicting_receipts,
                comparison.left_only_receipts,
                comparison.right_only_receipts,
            ))
        }
        [command, source, destination] if command == "backup" => {
            PersistentClock::backup(Path::new(source), Path::new(destination))
                .map_err(|error| format!("cannot back up clock: {error:?}"))?;
            Ok(r#"{"outcome":"backed-up","scope":"published-clock-v2"}"#.to_owned())
        }
        [command, source, reviewed, destination] if command == "backup-reviewed" => {
            PersistentClock::backup_reviewed(
                Path::new(source),
                Path::new(reviewed),
                Path::new(destination),
            )
            .map_err(|error| format!("cannot back up exact reviewed clock: {error:?}"))?;
            Ok(r#"{"outcome":"backed-up","scope":"reviewed-published-clock-v2"}"#.to_owned())
        }
        [command, path, staging] if command == "recovery-check" => {
            let inspection = inspect_recovery(Path::new(path), Path::new(staging))
                .map_err(|error| format!("cannot inspect recovery inputs: {error:?}"))?;
            Ok(format!(
                r#"{{"scope":"checkpoint-envelope","committed":"{}","staging":"{}","authority":"committed-path-only"}}"#,
                recovery_status(inspection.committed),
                recovery_status(inspection.staging),
            ))
        }
        [command, path, staging] if command == "recovery-verify" => {
            let inspection = PersistentClock::inspect_recovery(Path::new(path), Path::new(staging))
                .map_err(|error| format!("cannot verify clock recovery inputs: {error:?}"))?;
            Ok(format!(
                r#"{{"scope":"typed-clock-v2-recovery","committed":"{}","staging":"{}","authority":"committed-path-only"}}"#,
                typed_recovery_status(inspection.committed),
                typed_recovery_status(inspection.staging),
            ))
        }
        [command, path, mode, key, elapsed] if command == "receipt-check" => {
            let paused = match mode.to_str() {
                Some("advance") => false,
                Some("pause") => true,
                _ => return Err("receipt mode must be advance or pause".to_owned()),
            };
            let key = key.to_str().ok_or("receipt key must be ASCII")?;
            let elapsed = parse_elapsed(elapsed.to_str().unwrap_or_default())?;
            let check = PersistentClock::check_receipt(Path::new(path), key, elapsed, paused)
                .map_err(|error| format!("cannot check clock receipt: {error:?}"))?;
            Ok(match check {
                ClockReceiptCheck::Matched { ticks } => {
                    format!(r#"{{"scope":"clock-receipt-v2","outcome":"matched","ticks":{ticks}}}"#)
                }
                ClockReceiptCheck::Conflict => {
                    r#"{"scope":"clock-receipt-v2","outcome":"conflict"}"#.to_owned()
                }
                ClockReceiptCheck::UnknownOrEvicted => {
                    r#"{"scope":"clock-receipt-v2","outcome":"unknown-or-evicted"}"#.to_owned()
                }
            })
        }
        [command, path, key, elapsed] if command == "advance" => {
            let key = key.to_str().ok_or("receipt key must be ASCII")?;
            let elapsed = parse_elapsed(elapsed.to_str().unwrap_or_default())?;
            let mut clock = open_clock_writer(Path::new(path))?;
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
        [command, path] if command == "receipt-check-list" => {
            run_receipt_check_list(Path::new(path), io::stdin().lock())
        }
        [command, path, origin, prefix]
            if matches!(
                command.to_str(),
                Some("script-reviewed-preview" | "script-reviewed-resume")
            ) =>
        {
            let prefix = prefix
                .to_str()
                .filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|text| text.parse::<usize>().ok())
                .ok_or("applied-prefix must be a nonnegative integer")?;
            run_script(
                Path::new(path),
                io::stdin().lock(),
                ScriptPolicy::Reviewed {
                    origin: Path::new(origin),
                    prefix,
                    publish: command == "script-reviewed-resume",
                },
            )
        }
        [command, path]
            if matches!(
                command.to_str(),
                Some("script" | "script-atomic" | "script-atomic-preview")
            ) =>
        {
            let policy = if command == "script" {
                ScriptPolicy::Sequential
            } else if command == "script-atomic" {
                ScriptPolicy::Atomic
            } else {
                ScriptPolicy::Preview
            };
            run_script(Path::new(path), io::stdin().lock(), policy)
        }
        _ => Err(USAGE.to_owned()),
    }
}

fn recovery_status(status: RecoveryFile) -> &'static str {
    match status {
        RecoveryFile::ValidEnvelope => "valid-envelope",
        RecoveryFile::Missing => "missing",
        RecoveryFile::InvalidEnvelope => "invalid-envelope",
        RecoveryFile::NotRegularFile => "not-regular-file",
        RecoveryFile::Unreadable => "unreadable",
    }
}

fn typed_recovery_status(status: TypedRecoveryFile) -> &'static str {
    match status {
        TypedRecoveryFile::ValidState => "valid-clock-v2",
        TypedRecoveryFile::RejectedState => "incompatible-clock-v2",
        TypedRecoveryFile::UnsupportedV1 => "unsupported-unchecked-v1",
        TypedRecoveryFile::Missing => "missing",
        TypedRecoveryFile::InvalidEnvelope => "invalid-envelope",
        TypedRecoveryFile::NotRegularFile => "not-regular-file",
        TypedRecoveryFile::Unreadable => "unreadable",
    }
}

fn parse_elapsed(input: &str) -> Result<f64, &'static str> {
    input
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or("elapsed-ms must be a finite nonnegative number")
}

#[derive(Clone, Copy)]
enum Mode {
    Advance,
    Pause,
}

struct ScriptRow<'a> {
    line: usize,
    mode: Mode,
    key: &'a str,
    elapsed_ms: f64,
}

fn parse_row(line: usize, input: &str) -> Result<Option<ScriptRow<'_>>, String> {
    let mut fields = input.split_ascii_whitespace();
    let Some(action) = fields.next() else {
        return Ok(None);
    };
    let (Some(key), Some(elapsed), None) = (fields.next(), fields.next(), fields.next()) else {
        return Err(format!(
            "line {line}: expected advance|pause <receipt-key> <elapsed-ms>"
        ));
    };
    let mode = match action {
        "advance" => Mode::Advance,
        "pause" => Mode::Pause,
        _ => return Err(format!("line {line}: expected advance or pause")),
    };
    if !(16..=128).contains(&key.len())
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(format!("line {line}: invalid receipt key"));
    }
    let elapsed_ms = parse_elapsed(elapsed).map_err(|error| format!("line {line}: {error}"))?;
    Ok(Some(ScriptRow {
        line,
        mode,
        key,
        elapsed_ms,
    }))
}

fn run_receipt_check_list(path: &Path, input: impl Read) -> Result<String, String> {
    const BYTE_LIMIT: usize = 32 * 1024;
    let mut bytes = Vec::new();
    input
        .take((BYTE_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read receipt list: {error}"))?;
    if bytes.len() > BYTE_LIMIT {
        return Err(format!("receipt list exceeds {BYTE_LIMIT} bytes"));
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "receipt list must be UTF-8")?;
    let mut requests = Vec::new();
    for (offset, line) in text.lines().enumerate() {
        let row = parse_row(offset + 1, line)?
            .ok_or_else(|| format!("line {}: empty command", offset + 1))?;
        if requests.len() == CLOCK_RECEIPT_QUERY_MAX {
            return Err(format!(
                "receipt list exceeds {CLOCK_RECEIPT_QUERY_MAX} commands"
            ));
        }
        requests.push(ClockReceiptQuery {
            key: row.key,
            elapsed_ms: row.elapsed_ms,
            paused: matches!(row.mode, Mode::Pause),
        });
    }
    let outcomes = PersistentClock::check_receipt_list(path, &requests)
        .map_err(|error| format!("cannot check clock receipt list: {error:?}"))?;
    let rows = outcomes
        .into_iter()
        .enumerate()
        .map(|(index, check)| match check {
            ClockReceiptCheck::Matched { ticks } => {
                format!(r#"{{"index":{index},"outcome":"matched","ticks":{ticks}}}"#)
            }
            ClockReceiptCheck::Conflict => format!(r#"{{"index":{index},"outcome":"conflict"}}"#),
            ClockReceiptCheck::UnknownOrEvicted => {
                format!(r#"{{"index":{index},"outcome":"unknown-or-evicted"}}"#)
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!(
        r#"{{"scope":"clock-receipt-list-v2","results":[{rows}]}}"#
    ))
}

// All syntax is checked before opening the clock. On execution failure a
// successful prefix remains committed: this is not a batch transaction.
// The bounded row count fits in the receipt window when no other commands
// interleave, so retrying the same prefix can use the original results.
#[derive(Clone, Copy, Eq, PartialEq)]
enum ScriptPolicy<'a> {
    Sequential,
    Atomic,
    Preview,
    Reviewed {
        origin: &'a Path,
        prefix: usize,
        publish: bool,
    },
}

fn run_script(path: &Path, input: impl Read, policy: ScriptPolicy<'_>) -> Result<String, String> {
    let mut bytes = Vec::new();
    input
        .take((SCRIPT_BYTE_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read script: {error}"))?;
    if bytes.len() > SCRIPT_BYTE_LIMIT {
        return Err(format!("script exceeds {SCRIPT_BYTE_LIMIT} bytes"));
    }
    let input = std::str::from_utf8(&bytes).map_err(|_| "script must be UTF-8")?;
    let mut rows = Vec::new();
    let maximum = if policy != ScriptPolicy::Sequential {
        CLOCK_ATOMIC_SCRIPT_MAX
    } else {
        RECEIPT_LIMIT
    };
    for (offset, line) in input.lines().enumerate() {
        if let Some(row) = parse_row(offset + 1, line)? {
            if rows.len() == maximum {
                return Err(format!("script exceeds {maximum} commands"));
            }
            rows.push(row);
        }
    }
    if rows.is_empty() {
        return Err("script has no commands".to_owned());
    }
    if policy != ScriptPolicy::Sequential {
        let commands = rows
            .iter()
            .map(|row| ClockReceiptQuery {
                key: row.key,
                elapsed_ms: row.elapsed_ms,
                paused: matches!(row.mode, Mode::Pause),
            })
            .collect::<Vec<_>>();
        if let ScriptPolicy::Reviewed {
            origin,
            prefix,
            publish,
        } = policy
        {
            let plan =
                ReviewedClockScript::from_origin(origin, prefix, &commands).map_err(|error| {
                    format!("reviewed clock script refused: {error:?}; no rows published")
                })?;
            let predicted = status_json(
                plan.predicted_final()
                    .map_err(|error| format!("{error:?}"))?,
            );
            let result = if publish {
                match plan.publish(path).map_err(|error| {
                    format!("reviewed clock script refused: {error:?}; no rows published")
                })? {
                    ExactReplacement::Published => "published",
                    ExactReplacement::AlreadyExact => "already-exact",
                }
            } else {
                match plan
                    .inspect(path)
                    .map_err(|error| format!("cannot inspect reviewed clock script: {error:?}"))?
                {
                    ReviewedScriptMatch::Prefix => "exact-prefix",
                    ReviewedScriptMatch::Complete => "already-exact",
                    ReviewedScriptMatch::Different => "different",
                }
            };
            let ticks = plan
                .predicted_ticks_per_row()
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",");
            return Ok(format!(
                r#"{{"scope":"clock-reviewed-script-v1","outcome":"{result}","prefix":{prefix},"predicted":{predicted},"ticks_by_row":[{ticks}]}}"#,
            ));
        }
        let describe_error = |error: AtomicClockScriptError| match &error {
            AtomicClockScriptError::InvalidRow { index, .. }
            | AtomicClockScriptError::DuplicateKey { index } => {
                format!(
                    "line {}: {error:?}; no atomic script rows published",
                    rows[*index].line
                )
            }
            _ => format!("atomic clock script refused: {error:?}; no rows published"),
        };
        let (output, preview) = if policy == ScriptPolicy::Preview {
            let preview =
                PersistentClock::preview_atomic_script(path, &commands).map_err(describe_error)?;
            (
                preview.outcomes,
                Some((preview.would_publish, preview.predicted)),
            )
        } else {
            (
                PersistentClock::apply_atomic_script(path, &commands).map_err(describe_error)?,
                None,
            )
        };
        let results = rows
            .iter()
            .zip(output)
            .map(|(row, outcome)| {
                let mode = if matches!(row.mode, Mode::Advance) {
                    "advance"
                } else {
                    "pause"
                };
                script_row_json(row.line, mode, outcome)
            })
            .collect::<Vec<_>>();
        if let Some((would_publish, predicted)) = preview {
            return Ok(format!(
                r#"{{"scope":"clock-atomic-script-preview-v1","published":false,"would_publish":{would_publish},"predicted":{},"results":[{}]}}"#,
                status_json(predicted),
                results.join(",")
            ));
        }
        return Ok(results.join("\n"));
    }

    let mut clock = open_clock_writer(path)?;
    let mut output = Vec::with_capacity(rows.len());
    for (processed, row) in rows.into_iter().enumerate() {
        let line = row.line;
        let (mode, result) = match row.mode {
            Mode::Advance => ("advance", clock.advance(row.key, row.elapsed_ms)),
            Mode::Pause => ("pause", clock.advance_paused(row.key, row.elapsed_ms)),
        };
        let result = result.map_err(|error| format!(
            "line {line}: {error:?} ({processed} prior commands accepted; successful writes remain committed)"
        ))?;
        output.push(script_row_json(line, mode, result));
    }
    Ok(output.join("\n"))
}

fn open_clock_writer(path: &Path) -> Result<LeasedPersistentClock, String> {
    LeasedPersistentClock::open(path).map_err(|error| match error {
        ClockError::Storage(CheckpointError::WriterBusy) => {
            "clock writer busy; no command applied".to_owned()
        }
        other => format!("cannot open clock writer: {other:?}"),
    })
}

fn script_row_json(line: usize, mode: &str, result: CommandOutcome<u32>) -> String {
    let (outcome, ticks) = match result {
        CommandOutcome::Applied(ticks) => ("applied", ticks),
        CommandOutcome::Replayed(ticks) => ("replayed", ticks),
    };
    format!(r#"{{"line":{line},"mode":"{mode}","outcome":"{outcome}","ticks":{ticks}}}"#)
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
