//! Bounded diagnostic surface for the in-memory scheduler's absolute timestamps.

use simumonde_core::scheduler::{Config, Scheduler};
use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::Read;

const MAX_BYTES: usize = 64 * 1024;
const MAX_ROWS: usize = 1024;
const MAX_MILLIS: f64 = 1e15;
const HEADER: &str = concat!(
    "schema=simumonde-clock-absolute-v1\n",
    "op\tnow_ms\tbatch\tticks\tlast_batch\tdebt_ms\toverdue_ms\tdropped_ms\tgap_events\tcatch_up_events\n"
);

#[derive(Clone, Copy)]
enum Operation {
    Advance,
    Pause,
    Freeze,
    Reset,
}

impl Operation {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "advance" => Some(Self::Advance),
            "pause" => Some(Self::Pause),
            "freeze" => Some(Self::Freeze),
            "reset" => Some(Self::Reset),
            _ => None,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Advance => "advance",
            Self::Pause => "pause",
            Self::Freeze => "freeze",
            Self::Reset => "reset",
        }
    }
}

fn decimal(raw: &str) -> Option<f64> {
    if raw.len() > 64 {
        return None;
    }
    let (mantissa, exponent) = raw
        .split_once(['e', 'E'])
        .map_or((raw, None), |(m, e)| (m, Some(e)));
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !mantissa.split_once('.').map_or_else(
        || digits(mantissa),
        |(whole, frac)| digits(whole) && digits(frac),
    ) || exponent.is_some_and(|e| !digits(e.strip_prefix(['+', '-']).unwrap_or(e)))
    {
        return None;
    }
    let value = raw.parse::<f64>().ok()?;
    ((0.0..=MAX_MILLIS).contains(&value)
        && (value != 0.0 || !mantissa.bytes().any(|b| matches!(b, b'1'..=b'9'))))
    .then_some(value)
}

fn config(args: &[OsString]) -> Result<Config, String> {
    let [tick, catch_up, gap, debt] = args else {
        return Err("expected tick-ms, max-catch-up, max-gap-ms and max-debt-ms".into());
    };
    let ms = |arg: &OsString| arg.to_str().and_then(decimal);
    let count = catch_up
        .to_str()
        .filter(|s| !s.is_empty() && s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|count| (1..=64).contains(count))
        .ok_or("invalid max-catch-up (expected integer 1..64)")?;
    Ok(Config {
        tick_ms: ms(tick).ok_or("invalid tick-ms")?,
        max_catch_up: count,
        max_gap_ms: ms(gap).ok_or("invalid max-gap-ms")?,
        max_debt_ms: ms(debt).ok_or("invalid max-debt-ms")?,
    })
}

/// Parse a complete bounded request and report one post-operation snapshot per
/// row. This is diagnostic only: there is no World or persistent state.
pub fn inspect(config_args: &[OsString], input: impl Read) -> Result<String, String> {
    let mut scheduler = Scheduler::new(config(config_args)?)
        .map_err(|error| format!("invalid scheduler configuration: {error:?}"))?;
    let mut raw = Vec::new();
    input
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|error| format!("cannot read scheduler input: {error}"))?;
    if raw.len() > MAX_BYTES || !raw.is_ascii() {
        return Err("scheduler input exceeds byte bound or contains non-ASCII bytes".into());
    }
    let source = std::str::from_utf8(&raw).map_err(|_| "invalid scheduler input text")?;
    let mut rows = Vec::new();
    for (index, row) in source.lines().enumerate() {
        if index == MAX_ROWS {
            return Err("scheduler input exceeds row bound".into());
        }
        let (op, now) = row
            .split_once('\t')
            .and_then(|(op, now)| Some((Operation::parse(op)?, decimal(now)?)))
            .ok_or_else(|| format!("invalid scheduler row {}", index + 1))?;
        rows.push((op, now));
    }
    if rows.is_empty() {
        return Err("scheduler input has no operations".into());
    }

    let mut output = String::from(HEADER);
    for (index, (op, now)) in rows.into_iter().enumerate() {
        let batch = match op {
            Operation::Advance => scheduler.advance(now, false, |_| {}),
            Operation::Pause => scheduler.advance(now, true, |_| {}),
            Operation::Freeze => scheduler.freeze(now).map(|()| 0),
            Operation::Reset => scheduler.reset(Some(now)).map(|()| 0),
        }
        .map_err(|error| format!("scheduler row {} failed: {error:?}", index + 1))?;
        let counters = scheduler.counters();
        writeln!(
            output,
            "{}\t{now}\t{batch}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            op.id(),
            counters.ticks,
            counters.last_batch,
            counters.debt_ms,
            scheduler.overdue_ms(),
            counters.dropped_ms,
            counters.gap_events,
            counters.catch_up_events,
        )
        .expect("writing to a String is infallible");
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> [OsString; 4] {
        ["10", "2", "50", "30"].map(OsString::from)
    }

    #[test]
    fn exact_reports_for_catch_up_debt_pause_freeze_descending_and_reset() {
        let input = "advance\t100\r\nadvance\t176\r\npause\t500\r\nfreeze\t600\r\nadvance\t590\r\nadvance\t600\r\nreset\t3\r\nadvance\t4.5e0";
        let result = inspect(&fixture(), input.as_bytes()).unwrap();
        assert_eq!(
            result.strip_prefix(HEADER).unwrap(),
            concat!(
                "advance\t100\t0\t0\t0\t0\t0\t0\t0\t0\n",
                "advance\t176\t2\t2\t2\t10\t0\t46\t2\t1\n",
                "pause\t500\t0\t2\t0\t0\t0\t46\t2\t1\n",
                "freeze\t600\t0\t2\t0\t0\t0\t46\t2\t1\n",
                "advance\t590\t0\t2\t0\t0\t0\t46\t2\t1\n",
                "advance\t600\t1\t3\t1\t0\t0\t46\t2\t1\n",
                "reset\t3\t0\t0\t0\t0\t0\t0\t0\t0\n",
                "advance\t4.5\t0\t0\t0\t1.5\t0\t0\t0\t0\n",
            )
        );
    }

    #[test]
    fn rejects_late_bad_rows_and_out_of_contract_inputs() {
        for row in [
            "advance\t-0",
            "advance\t+0",
            "advance\tNaN",
            "advance\t1e-999",
            "advance\t1e16",
            "advance\t1e1e1",
            "advance\t0\t1",
            "advance\t 1",
            "advance\t1.",
            "discard\t0",
            "",
        ] {
            let input = format!("advance\t0\n{row}\n");
            assert!(inspect(&fixture(), input.as_bytes()).is_err(), "{row:?}");
        }
        assert!(inspect(&fixture(), &b""[..]).is_err());
        assert!(inspect(&fixture(), &vec![b'a'; MAX_BYTES + 1][..]).is_err());
        let rows = "advance\t0\n".repeat(MAX_ROWS + 1);
        assert!(inspect(&fixture(), rows.as_bytes()).is_err());
        let mut bad = fixture();
        bad[1] = "65".into();
        assert!(inspect(&bad, &b"advance\t0"[..]).is_err());
        bad[1] = "1".into();
        bad[0] = "0".into();
        assert!(inspect(&bad, &b"advance\t0"[..]).is_err());
    }
}
