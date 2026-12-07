//! Strict bounded authored reference rows for a synthetic numeric benchmark.
//! These are mathematical fixtures only, not patient records or targets
//! for treatment. Only explicitly authored end times are present.

use crate::authored_program::{
    MAX_AUTHORED_PROGRAM_BYTES, MAX_AUTHORED_PROGRAM_MS, MAX_AUTHORED_PROGRAM_ROWS,
};
use crate::units::positive_part;

const VERSION: &str = "p01-reciprocal-benchmark-v1";
const COLUMNS: &str = "end_ms\tair_region_0_l\tair_region_1_l\tliquid_a_ml\theld_a_pa";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReciprocalBenchmarkRow {
    pub end_ms: u64,
    pub air_l: [f64; 2],
    pub liquid_a_ml: f64,
    pub held_a_pa: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReciprocalBenchmarkTolerances {
    pub air_l: f64,
    pub liquid_a_ml: f64,
    pub held_a_pa: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReciprocalBenchmarkParseError {
    TooManyBytes,
    NonAscii,
    Version,
    Tolerances,
    Columns,
    Empty,
    TooManyRows { line: usize },
    Fields { line: usize },
    Time { line: usize },
    Value { line: usize, column: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReciprocalBenchmarkReference {
    tolerances: ReciprocalBenchmarkTolerances,
    rows: Vec<ReciprocalBenchmarkRow>,
}

impl ReciprocalBenchmarkReference {
    /// Parse one complete ASCII TSV, accepting LF or CRLF and an optional final newline.
    /// Errors never expose partial rows. Error line and column numbers are one-based.
    pub fn parse(bytes: &[u8]) -> Result<Self, ReciprocalBenchmarkParseError> {
        use ReciprocalBenchmarkParseError as Error;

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

        let mut tolerance = lines.next().ok_or(Error::Tolerances)?.split('\t');
        let (Some("tolerances"), Some(air), Some(liquid), Some(held), None) = (
            tolerance.next(),
            tolerance.next(),
            tolerance.next(),
            tolerance.next(),
            tolerance.next(),
        ) else {
            return Err(Error::Tolerances);
        };
        let positive = |text| {
            finite_decimal(text)
                .filter(|&value| value > 0.0)
                .ok_or(Error::Tolerances)
        };
        let tolerances = ReciprocalBenchmarkTolerances {
            air_l: positive(air)?,
            liquid_a_ml: positive(liquid)?,
            held_a_pa: positive(held)?,
        };
        if lines.next() != Some(COLUMNS) {
            return Err(Error::Columns);
        }
        let mut rows = Vec::new();
        let mut previous = 0;
        for (index, row) in lines.enumerate() {
            let line = index + 4;
            if index >= MAX_AUTHORED_PROGRAM_ROWS {
                return Err(Error::TooManyRows { line });
            }
            let mut fields = row.split('\t');
            let (Some(time), Some(air_a), Some(air_b), Some(liquid), Some(held), None) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            ) else {
                return Err(Error::Fields { line });
            };
            let end_ms = canonical_time(time)
                .filter(|&value| value > previous)
                .ok_or(Error::Time { line })?;
            let value = |text, column| finite_decimal(text).ok_or(Error::Value { line, column });
            let air_l = [value(air_a, 2)?, value(air_b, 3)?];
            let liquid_a_ml = value(liquid, 4)?;
            if liquid_a_ml < 0.0 {
                return Err(Error::Value { line, column: 4 });
            }
            let held_a_pa = value(held, 5)?;
            rows.push(ReciprocalBenchmarkRow {
                end_ms,
                air_l,
                liquid_a_ml: positive_part(liquid_a_ml),
                held_a_pa,
            });
            previous = end_ms;
        }
        if rows.is_empty() {
            return Err(Error::Empty);
        }
        Ok(Self { tolerances, rows })
    }

    /// The validated rows in exact strictly increasing time order.
    #[must_use]
    pub fn rows(&self) -> &[ReciprocalBenchmarkRow] {
        &self.rows
    }

    /// Explicit absolute tolerance in each column's units.
    #[must_use]
    pub const fn tolerances(&self) -> ReciprocalBenchmarkTolerances {
        self.tolerances
    }
}

fn canonical_time(text: &str) -> Option<u64> {
    if text.starts_with('0') || !text.bytes().all(|value| value.is_ascii_digit()) {
        return None;
    }
    let elapsed = text.parse::<u64>().ok()?;
    (1..=MAX_AUTHORED_PROGRAM_MS)
        .contains(&elapsed)
        .then_some(elapsed)
}

fn finite_decimal(text: &str) -> Option<f64> {
    if !text
        .bytes()
        .all(|value| value.is_ascii_digit() || matches!(value, b'-' | b'+' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    let value = text.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ReciprocalBenchmarkParseError as Error;

    fn input(tolerance: &str, rows: &str) -> String {
        format!("{VERSION}\n{tolerance}\n{COLUMNS}\n{rows}")
    }

    fn program(rows: &str) -> Result<ReciprocalBenchmarkReference, Error> {
        ReciprocalBenchmarkReference::parse(input("tolerances\t1e-4\t0.25\t2", rows).as_bytes())
    }

    #[test]
    fn exact_typed_rows_keep_signed_inputs_and_time_boundaries() {
        let rows = "1\t-0\t-0.125\t0\t-3e+2\n600000\t2\t3\t4\t5";
        let record = program(rows).unwrap();
        assert_eq!(
            record.tolerances(),
            ReciprocalBenchmarkTolerances {
                air_l: 1e-4,
                liquid_a_ml: 0.25,
                held_a_pa: 2.0
            }
        );
        assert_eq!(record.rows()[0].end_ms, 1);
        assert_eq!(record.rows()[0].air_l[0].to_bits(), (-0.0_f64).to_bits());
        assert_eq!(record.rows()[0].air_l[1], -0.125);
        assert_eq!(record.rows()[0].held_a_pa, -300.0);
        assert_eq!(record.rows()[1].end_ms, 600_000);
        let crlf = input("tolerances\t1e-4\t0.25\t2", &format!("{rows}\n")).replace('\n', "\r\n");
        assert_eq!(
            ReciprocalBenchmarkReference::parse(crlf.as_bytes()).unwrap(),
            record
        );
    }

    #[test]
    fn rejects_bad_headers_tolerances_numeric_values_and_strict_late_times() {
        for tolerance in [
            "tolerances\t0\t1\t1",
            "tolerances\t1\t-1\t1",
            "tolerances\t1\t1\tNaN",
            "tolerances\t1\t1\t1e999",
            "tolerances\t1\t1\t1\textra",
            "wrong\t1\t1\t1",
        ] {
            assert_eq!(
                ReciprocalBenchmarkReference::parse(input(tolerance, "1\t0\t0\t0\t0").as_bytes()),
                Err(Error::Tolerances)
            );
        }
        let valid_first = "2\t0\t0\t0\t0\n";
        for time in ["0", "1", "2", "+3", "03", "600001"] {
            assert_eq!(
                program(&format!("{valid_first}{time}\t0\t0\t0\t0")),
                Err(Error::Time { line: 5 })
            );
        }
        for (row, column) in [
            ("3\tNaN\t0\t0\t0", 2),
            ("3\t0\tinf\t0\t0", 3),
            ("3\t0\t0\t-1\t0", 4),
            ("3\t0\t0\t0\t 1", 5),
        ] {
            assert_eq!(
                program(&format!("{valid_first}{row}")),
                Err(Error::Value { line: 5, column })
            );
        }
        assert_eq!(program(""), Err(Error::Empty));
        assert_eq!(
            program("1\t0\t0\t0\t0\textra"),
            Err(Error::Fields { line: 4 })
        );
        assert_eq!(
            ReciprocalBenchmarkReference::parse(b"p01-reciprocal-benchmark-v2\n"),
            Err(Error::Version)
        );
        let bad_columns = format!("{VERSION}\ntolerances\t1\t1\t1\nwrong\n");
        assert_eq!(
            ReciprocalBenchmarkReference::parse(bad_columns.as_bytes()),
            Err(Error::Columns)
        );
        assert_eq!(
            ReciprocalBenchmarkReference::parse(b"\xff"),
            Err(Error::NonAscii)
        );
    }

    #[test]
    fn enforces_maximum_bytes_and_rows_without_returning_partial_data() {
        let max_rows: String = (1..=128)
            .map(|time| format!("{time}\t0\t0\t0\t0\n"))
            .collect();
        assert_eq!(program(&max_rows).unwrap().rows().len(), 128);
        assert_eq!(
            program(&format!("{max_rows}129\t0\t0\t0\t0")),
            Err(Error::TooManyRows { line: 132 })
        );
        let oversized = vec![b'x'; MAX_AUTHORED_PROGRAM_BYTES + 1];
        assert_eq!(
            ReciprocalBenchmarkReference::parse(&oversized),
            Err(Error::TooManyBytes)
        );
    }
}
