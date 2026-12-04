//! Bounded ASCII TSV for fictional externally held shared-gauge trials.
//!
//! The first line is `p01-shared-pressure-program-v1`; the next lists the
//! exact five columns declared below. Each data row defines simultaneous
//! held pressures on a common gauge reference for one positive duration.
//! Signs are allowed on all pressures. LF or CRLF and an optional final
//! newline are supported. This format never describes a patient, device
//! setting, or clinical instruction.

use crate::{
    authored_program::{
        MAX_AUTHORED_PROGRAM_BYTES, MAX_AUTHORED_PROGRAM_MS, MAX_AUTHORED_PROGRAM_ROWS,
        MAX_AUTHORED_STEP_MS,
    },
    shared_gauge_pressure::GaugePressurePa,
    shared_pressure_system::HeldSharedPressure,
    units::StepMs,
};

const VERSION: &str = "p01-shared-pressure-program-v1";
const COLUMNS: &str = "duration_ms\texternal_pa\tairway_pa\tliquid_source_pa\tliquid_sink_pa";

/// Gauge field associated with an authored pressure error.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SharedPressureField {
    External,
    Airway,
    LiquidSource,
    LiquidSink,
}

/// An invalid or oversized authored program. Row errors carry a one-based
/// physical line number, including the two header lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthoredSharedPressureError {
    TooManyBytes,
    NonAscii,
    Version,
    Columns,
    Empty,
    TooManyRows {
        line: usize,
    },
    Fields {
        line: usize,
    },
    Duration {
        line: usize,
    },
    Pressure {
        line: usize,
        field: SharedPressureField,
    },
    TotalDuration {
        line: usize,
    },
}

/// Held inputs for one exact positive shared-pressure phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuthoredSharedPressureStep {
    pub duration: StepMs,
    pub held: HeldSharedPressure,
}

/// Completely validated authored inputs in source order.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthoredSharedPressureProgram {
    steps: Vec<AuthoredSharedPressureStep>,
    total_duration_ms: u64,
}

impl AuthoredSharedPressureProgram {
    /// Parse one bounded program, without exposing a partial result on error.
    ///
    /// Syntax validation does not assert mechanical feasibility of a held step.
    pub fn parse(bytes: &[u8]) -> Result<Self, AuthoredSharedPressureError> {
        use AuthoredSharedPressureError as Error;
        use SharedPressureField::{Airway, External, LiquidSink, LiquidSource};

        if bytes.len() > MAX_AUTHORED_PROGRAM_BYTES {
            return Err(Error::TooManyBytes);
        }
        if !bytes.is_ascii() {
            return Err(Error::NonAscii);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| Error::NonAscii)?;
        let mut lines = text.lines();
        if lines.next() != Some(VERSION) {
            return Err(Error::Version);
        }
        if lines.next() != Some(COLUMNS) {
            return Err(Error::Columns);
        }
        let mut steps = Vec::new();
        let mut total_duration_ms = 0_u64;
        for (index, row) in lines.enumerate() {
            let line = index + 3;
            if index >= MAX_AUTHORED_PROGRAM_ROWS {
                return Err(Error::TooManyRows { line });
            }
            let mut fields = row.split('\t');
            let (Some(ms), Some(external), Some(airway), Some(source), Some(sink), None) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            ) else {
                return Err(Error::Fields { line });
            };
            let duration = parse_duration(ms).ok_or(Error::Duration { line })?;
            let pressure =
                |text, field| parse_pressure(text).ok_or(Error::Pressure { line, field });
            let held = HeldSharedPressure {
                external: pressure(external, External)?,
                airway: pressure(airway, Airway)?,
                liquid_source: pressure(source, LiquidSource)?,
                liquid_sink: pressure(sink, LiquidSink)?,
            };
            total_duration_ms = total_duration_ms
                .checked_add(duration.as_millis())
                .filter(|&value| value <= MAX_AUTHORED_PROGRAM_MS)
                .ok_or(Error::TotalDuration { line })?;
            steps.push(AuthoredSharedPressureStep { duration, held });
        }
        if steps.is_empty() {
            return Err(Error::Empty);
        }
        Ok(Self {
            steps,
            total_duration_ms,
        })
    }

    /// The validated phases in authored order.
    #[must_use]
    pub fn steps(&self) -> &[AuthoredSharedPressureStep] {
        &self.steps
    }

    /// Exact sum of all phase durations, in milliseconds.
    #[must_use]
    pub const fn total_duration_ms(&self) -> u64 {
        self.total_duration_ms
    }
}

fn parse_duration(text: &str) -> Option<StepMs> {
    if text.starts_with('0') || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let duration = text.parse::<u64>().ok()?;
    if duration > MAX_AUTHORED_STEP_MS {
        return None;
    }
    StepMs::from_millis(duration)
}

fn parse_pressure(text: &str) -> Option<GaugePressurePa> {
    if !text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    GaugePressurePa::from_pa(text.parse().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use AuthoredSharedPressureError as Error;
    use SharedPressureField::*;

    fn input(rows: &str) -> String {
        format!("{VERSION}\n{COLUMNS}\n{rows}")
    }

    fn program(rows: &str) -> Result<AuthoredSharedPressureProgram, Error> {
        AuthoredSharedPressureProgram::parse(input(rows).as_bytes())
    }

    #[test]
    fn signs_scientific_and_exact_step_types_survive_parse() {
        let rows = "1\t-0\t-0.125\t3e+2\t+2.5\n60000\t-4.5e-2\t6\t-7\t-8";
        let result = program(rows).unwrap();
        assert_eq!(result.total_duration_ms(), 60_001);
        assert_eq!(result.steps().len(), 2);
        let first = result.steps()[0];
        let second = result.steps()[1];
        assert_eq!(first.duration.as_millis(), 1);
        assert_eq!(
            first.held.external.pascals().to_bits(),
            (-0.0_f64).to_bits()
        );
        assert_eq!(first.held.airway.pascals(), -0.125);
        assert_eq!(first.held.liquid_source.pascals(), 300.0);
        assert_eq!(first.held.liquid_sink.pascals(), 2.5);
        assert_eq!(second.held.liquid_source.pascals(), -7.0);
        assert_eq!(second.held.liquid_sink.pascals(), -8.0);
        let crlf = input(&format!("{rows}\n")).replace('\n', "\r\n");
        assert_eq!(
            AuthoredSharedPressureProgram::parse(crlf.as_bytes()).unwrap(),
            result
        );
    }

    #[test]
    fn malformed_fields_are_exact_and_late_errors_are_indexed() {
        for (row, field) in [
            ("1\tNaN\t0\t0\t0", External),
            ("1\t0\t1e999\t0\t0", Airway),
            ("1\t0\t0\t -1\t0", LiquidSource),
            ("1\t0\t0\t0\t", LiquidSink),
        ] {
            assert_eq!(
                program(&format!("1\t0\t0\t0\t0\n{row}")),
                Err(Error::Pressure { line: 4, field })
            );
        }
        for row in [
            "0\t0\t0\t0\t0",
            "60001\t0\t0\t0\t0",
            "+1\t0\t0\t0\t0",
            "01\t0\t0\t0\t0",
        ] {
            assert_eq!(program(row), Err(Error::Duration { line: 3 }));
        }
        assert_eq!(program("1\t0\t0\t0"), Err(Error::Fields { line: 3 }));
        assert_eq!(program("1\t0\t0\t0\t0\t0"), Err(Error::Fields { line: 3 }));
        assert_eq!(program("1\t0\t0\t0\t0\n\n"), Err(Error::Fields { line: 4 }));
        assert_eq!(program(""), Err(Error::Empty));
        assert_eq!(
            AuthoredSharedPressureProgram::parse(b"p01-shared-pressure-program-v2\n"),
            Err(Error::Version)
        );
        assert_eq!(
            AuthoredSharedPressureProgram::parse(b"p01-shared-pressure-program-v1\nwrong\n"),
            Err(Error::Columns)
        );
        assert_eq!(
            AuthoredSharedPressureProgram::parse(b"\xff"),
            Err(Error::NonAscii)
        );
    }

    #[test]
    fn enforces_byte_count_step_count_and_total_duration_limits() {
        let row_max = "1\t0\t0\t0\t0\n".repeat(128);
        assert_eq!(program(&row_max).unwrap().steps().len(), 128);
        assert_eq!(
            program(&format!("{row_max}1\t0\t0\t0\t0")),
            Err(Error::TooManyRows { line: 131 })
        );
        let time_max = "60000\t0\t0\t0\t0\n".repeat(10);
        assert_eq!(program(&time_max).unwrap().total_duration_ms(), 600_000);
        assert_eq!(
            program(&format!("{time_max}1\t0\t0\t0\t0")),
            Err(Error::TotalDuration { line: 13 })
        );
        assert_eq!(
            AuthoredSharedPressureProgram::parse(&vec![b'0'; MAX_AUTHORED_PROGRAM_BYTES + 1]),
            Err(Error::TooManyBytes)
        );
    }
}
