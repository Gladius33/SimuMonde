//! Bounded, dependency-free parser for fictional passive boundary programs.
//!
//! The ASCII TSV begins with `p01-boundary-program-v1`, then exact
//! columns `duration_ms`, `airway_cmh2o`, and `inflow_ml_per_s`. Each
//! row holds the two boundary inputs for one explicit duration. LF and
//! CRLF are accepted; the final newline is optional. This format is
//! for synthetic exercises only, not a medical instruction or record.

use crate::{
    arterial_reservoir::FlowMlPerS, respiratory_mechanics::HeldAirwayPressure, units::StepMs,
};

pub const MAX_AUTHORED_PROGRAM_BYTES: usize = 32 * 1024;
pub const MAX_AUTHORED_PROGRAM_ROWS: usize = 128;
pub const MAX_AUTHORED_STEP_MS: u64 = 60_000;
pub const MAX_AUTHORED_PROGRAM_MS: u64 = 600_000;

const VERSION: &str = "p01-boundary-program-v1";
const COLUMNS: &str = "duration_ms\tairway_cmh2o\tinflow_ml_per_s";

/// Failure to parse a complete program, with physical line where applicable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthoredProgramError {
    TooManyBytes,
    NonAscii,
    Version,
    Columns,
    Empty,
    TooManyRows { line: usize },
    Fields { line: usize },
    Duration { line: usize },
    AirwayPressure { line: usize },
    HydraulicInflow { line: usize },
    TotalDuration { line: usize },
}

/// One constant boundary step using the existing typed model inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuthoredBoundaryStep {
    pub duration: StepMs,
    pub airway: HeldAirwayPressure,
    pub hydraulic_inflow: FlowMlPerS,
}

/// An immutable, completely validated authored boundary sequence.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthoredProgram {
    steps: Vec<AuthoredBoundaryStep>,
    total_duration_ms: u64,
}

impl AuthoredProgram {
    /// Parse a versioned program or fail without exposing a partial sequence.
    pub fn parse(bytes: &[u8]) -> Result<Self, AuthoredProgramError> {
        use AuthoredProgramError as Error;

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
            let (Some(raw_duration), Some(raw_airway), Some(raw_inflow), None) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                return Err(Error::Fields { line });
            };
            let duration = parse_duration(raw_duration).ok_or(Error::Duration { line })?;
            let airway = parse_scalar(raw_airway)
                .and_then(|value| HeldAirwayPressure::from_cmh2o(value).ok())
                .ok_or(Error::AirwayPressure { line })?;
            let hydraulic_inflow = parse_scalar(raw_inflow)
                .and_then(|value| FlowMlPerS::new(value).ok())
                .ok_or(Error::HydraulicInflow { line })?;
            total_duration_ms = total_duration_ms
                .checked_add(duration.as_millis())
                .filter(|&value| value <= MAX_AUTHORED_PROGRAM_MS)
                .ok_or(Error::TotalDuration { line })?;
            steps.push(AuthoredBoundaryStep {
                duration,
                airway,
                hydraulic_inflow,
            });
        }
        if steps.is_empty() {
            return Err(Error::Empty);
        }
        Ok(Self {
            steps,
            total_duration_ms,
        })
    }

    /// The validated steps, in authored order.
    #[must_use]
    pub fn steps(&self) -> &[AuthoredBoundaryStep] {
        &self.steps
    }

    /// The exact sum of the step durations in milliseconds.
    #[must_use]
    pub const fn total_duration_ms(&self) -> u64 {
        self.total_duration_ms
    }
}

fn parse_duration(field: &str) -> Option<StepMs> {
    if field.starts_with('0') || !field.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let duration = field.parse::<u64>().ok()?;
    if duration > MAX_AUTHORED_STEP_MS {
        return None;
    }
    StepMs::from_millis(duration)
}

fn parse_scalar(field: &str) -> Option<f64> {
    // Decimal/scientific spellings accepted by Rust, with no surrounding
    // whitespace or nonfinite literals. Model constructors own sign rules.
    if !field
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    let value = field.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use AuthoredProgramError as Error;

    fn program(rows: &str) -> String {
        format!("{VERSION}\n{COLUMNS}\n{rows}")
    }

    fn validate(rows: &str) -> Result<AuthoredProgram, Error> {
        AuthoredProgram::parse(program(rows).as_bytes())
    }

    #[test]
    fn exact_typed_boundaries_include_negative_airway_and_zero_inflow() {
        let authored = validate("1\t-0.8\t0\n60000\t1.5e+2\t2.75").unwrap();
        assert_eq!(authored.total_duration_ms(), 60_001);
        assert_eq!(authored.steps().len(), 2);
        let step = authored.steps()[0];
        assert_eq!(step.duration, StepMs::from_millis(1).unwrap());
        assert_eq!(step.airway, HeldAirwayPressure::from_cmh2o(-0.8).unwrap());
        assert_eq!(step.hydraulic_inflow, FlowMlPerS::new(0.0).unwrap());
        let crlf = program("1\t-0.8\t0\n60000\t1.5e+2\t2.75\n").replace('\n', "\r\n");
        assert_eq!(AuthoredProgram::parse(crlf.as_bytes()).unwrap(), authored);
    }

    #[test]
    fn rejects_wrong_schema_columns_empty_and_non_ascii() {
        assert_eq!(
            AuthoredProgram::parse(b"p01-boundary-program-v2\n"),
            Err(Error::Version)
        );
        assert_eq!(
            AuthoredProgram::parse(b"p01-boundary-program-v1\nwrong"),
            Err(Error::Columns)
        );
        assert_eq!(AuthoredProgram::parse(b"\xff"), Err(Error::NonAscii));
        assert_eq!(validate(""), Err(Error::Empty));
        assert_eq!(validate("1\t2\t3\n\n"), Err(Error::Fields { line: 4 }));
        assert_eq!(validate("1\t2\t3\textra"), Err(Error::Fields { line: 3 }));
        assert_eq!(validate("1\t2"), Err(Error::Fields { line: 3 }));
    }

    #[test]
    fn rejects_malformed_and_nonfinite_data_on_the_correct_line() {
        for row in ["0\t1\t1", "60001\t1\t1", "+1\t1\t1", "01\t1\t1"] {
            assert_eq!(validate(row), Err(Error::Duration { line: 3 }));
        }
        for row in ["1\tNaN\t1", "1\t1e999\t1", "1\t 1\t1", "1\t\t1"] {
            assert_eq!(validate(row), Err(Error::AirwayPressure { line: 3 }));
        }
        for row in ["1\t1\t-0.1", "1\t1\tinf", "1\t1\t1\0"] {
            assert_eq!(
                validate(&format!("1\t2\t3\n{row}")),
                Err(Error::HydraulicInflow { line: 4 })
            );
        }
    }

    #[test]
    fn rejects_bounds_and_accepts_exact_row_and_time_limits() {
        let row_max = "1\t0\t0\n".repeat(128);
        assert_eq!(validate(&row_max).unwrap().steps().len(), 128);
        assert_eq!(
            validate(&format!("{row_max}1\t0\t0")),
            Err(Error::TooManyRows { line: 131 })
        );
        let time_max = "60000\t0\t0\n".repeat(10);
        assert_eq!(validate(&time_max).unwrap().total_duration_ms(), 600_000);
        assert_eq!(
            validate(&format!("{time_max}1\t0\t0")),
            Err(Error::TotalDuration { line: 13 })
        );
        assert_eq!(
            AuthoredProgram::parse(&vec![b'0'; MAX_AUTHORED_PROGRAM_BYTES + 1]),
            Err(Error::TooManyBytes)
        );
    }
}
