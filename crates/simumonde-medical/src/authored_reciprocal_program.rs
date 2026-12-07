//! Bounded ASCII TSV for fictional held reciprocal boundary trials.
//!
//! The first line is `p01-reciprocal-program-v1`; the next lists the
//! exact five columns declared below. Each data row defines simultaneous
//! held airway/muscle pressures, gauge for chamber B, and an imposed
//! nonnegative return for one positive duration.
//! Signs are allowed on all pressures. LF or CRLF and an optional final
//! newline are supported. This format never describes a patient, device
//! setting, or clinical instruction.

use crate::units::positive_part;
use crate::{
    authored_program::{
        MAX_AUTHORED_PROGRAM_BYTES, MAX_AUTHORED_PROGRAM_MS, MAX_AUTHORED_PROGRAM_ROWS,
        MAX_AUTHORED_STEP_MS,
    },
    chest_wall_closed_system::HeldChestWallPhase,
    closed_compliant_pair::MAX_PAIR_RETURN_ML_PER_S,
    respiratory_mechanics::HeldAirwayPressure,
    shared_gauge_pressure::GaugePressurePa,
    units::StepMs,
};

const VERSION: &str = "p01-reciprocal-program-v1";
const COLUMNS: &str = "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s";

/// Gauge field associated with an authored pressure error.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReciprocalPressureField {
    Airway,
    Muscle,
    ExternalB,
}

/// An invalid or oversized authored program. Row errors carry a one-based
/// physical line number, including the two header lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthoredReciprocalProgramError {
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
        field: ReciprocalPressureField,
    },
    ReturnFlow {
        line: usize,
    },
    TotalDuration {
        line: usize,
    },
}

/// Held inputs for one exact positive reciprocal phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuthoredReciprocalPhase {
    pub duration: StepMs,
    pub held: HeldChestWallPhase,
    pub return_ml_per_s: f64,
}

/// Completely validated authored inputs in source order.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthoredReciprocalProgram {
    steps: Vec<AuthoredReciprocalPhase>,
    total_duration_ms: u64,
}

impl AuthoredReciprocalProgram {
    /// Parse one bounded program, without exposing a partial result on error.
    ///
    /// Syntax validation does not assert mechanical feasibility of a held step.
    pub fn parse(bytes: &[u8]) -> Result<Self, AuthoredReciprocalProgramError> {
        use AuthoredReciprocalProgramError as Error;
        use ReciprocalPressureField::{Airway, ExternalB, Muscle};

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
            let (Some(ms), Some(airway), Some(muscle), Some(external_b), Some(return_flow), None) = (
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
            let air = |text, field| {
                parse_finite(text)
                    .and_then(|value| HeldAirwayPressure::from_cmh2o(value).ok())
                    .ok_or(Error::Pressure { line, field })
            };
            let held = HeldChestWallPhase {
                airway: air(airway, Airway)?,
                muscle: air(muscle, Muscle)?,
                external_b: parse_finite(external_b)
                    .and_then(|value| GaugePressurePa::from_pa(value).ok())
                    .ok_or(Error::Pressure {
                        line,
                        field: ExternalB,
                    })?,
            };
            let return_ml_per_s = positive_part(
                parse_finite(return_flow)
                    .filter(|value| (0.0..=MAX_PAIR_RETURN_ML_PER_S).contains(value))
                    .ok_or(Error::ReturnFlow { line })?,
            );
            total_duration_ms = total_duration_ms
                .checked_add(duration.as_millis())
                .filter(|&value| value <= MAX_AUTHORED_PROGRAM_MS)
                .ok_or(Error::TotalDuration { line })?;
            steps.push(AuthoredReciprocalPhase {
                duration,
                held,
                return_ml_per_s,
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

    /// The validated phases in authored order.
    #[must_use]
    pub fn steps(&self) -> &[AuthoredReciprocalPhase] {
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

fn parse_finite(text: &str) -> Option<f64> {
    if !text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    let value = text.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use AuthoredReciprocalProgramError as Error;
    use ReciprocalPressureField::*;

    fn input(rows: &str) -> String {
        format!("{VERSION}\n{COLUMNS}\n{rows}")
    }

    fn program(rows: &str) -> Result<AuthoredReciprocalProgram, Error> {
        AuthoredReciprocalProgram::parse(input(rows).as_bytes())
    }

    #[test]
    fn exact_typed_phases_allow_signed_pressures_and_bounded_return() {
        let rows = "1\t-0\t-0.125\t3e+2\t-0\n60000\t-4.5e-2\t6\t-7\t1e12";
        let result = program(rows).unwrap();
        assert_eq!(result.total_duration_ms(), 60_001);
        assert_eq!(result.steps().len(), 2);
        let first = result.steps()[0];
        let second = result.steps()[1];
        assert_eq!(first.duration.as_millis(), 1);
        assert_eq!(first.held.airway.get().to_bits(), (-0.0_f64).to_bits());
        assert_eq!(first.held.muscle.get(), -0.125);
        assert_eq!(first.held.external_b.pascals(), 300.0);
        assert_eq!(first.return_ml_per_s.to_bits(), 0);
        assert_eq!(second.held.external_b.pascals(), -7.0);
        assert_eq!(second.return_ml_per_s, MAX_PAIR_RETURN_ML_PER_S);
        let crlf = input(&format!("{rows}\n")).replace('\n', "\r\n");
        assert_eq!(
            AuthoredReciprocalProgram::parse(crlf.as_bytes()).unwrap(),
            result
        );
    }

    #[test]
    fn rejects_late_nonfinite_malformed_or_out_of_range_parameters() {
        for (row, field) in [
            ("1\tNaN\t0\t0\t0", Airway),
            ("1\t0\t1e999\t0\t0", Muscle),
            ("1\t0\t0\t -1\t0", ExternalB),
        ] {
            assert_eq!(
                program(&format!("1\t0\t0\t0\t0\n{row}")),
                Err(Error::Pressure { line: 4, field })
            );
        }
        for flow in ["-1", "inf", "1000000000001", "", " 1"] {
            assert_eq!(
                program(&format!("1\t0\t0\t0\t0\n1\t0\t0\t0\t{flow}")),
                Err(Error::ReturnFlow { line: 4 })
            );
        }
        for ms in ["0", "60001", "+1", "01"] {
            assert_eq!(
                program(&format!("{ms}\t0\t0\t0\t0")),
                Err(Error::Duration { line: 3 })
            );
        }
        assert_eq!(program("1\t0\t0\t0"), Err(Error::Fields { line: 3 }));
        assert_eq!(program("1\t0\t0\t0\t0\t0"), Err(Error::Fields { line: 3 }));
        assert_eq!(program("1\t0\t0\t0\t0\n\n"), Err(Error::Fields { line: 4 }));
        assert_eq!(program(""), Err(Error::Empty));
        assert_eq!(
            AuthoredReciprocalProgram::parse(b"p01-reciprocal-program-v2\n"),
            Err(Error::Version)
        );
        assert_eq!(
            AuthoredReciprocalProgram::parse(b"p01-reciprocal-program-v1\nwrong\n"),
            Err(Error::Columns)
        );
        assert_eq!(
            AuthoredReciprocalProgram::parse(b"\xff"),
            Err(Error::NonAscii)
        );
    }

    #[test]
    fn max_bytes_rows_and_clock_budgets_are_enforced() {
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
            AuthoredReciprocalProgram::parse(&vec![b'0'; MAX_AUTHORED_PROGRAM_BYTES + 1]),
            Err(Error::TooManyBytes)
        );
    }
}
