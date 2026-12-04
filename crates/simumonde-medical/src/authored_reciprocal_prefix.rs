//! Exact authored-prefix agreement for a fictional alternate continuation.
//!
//! The two header lines, completed phase rows, and their terminators must
//! match byte for byte. Only the future suffix can change. This does not
//! replace exact ordinary resume or prove that a saved model was produced
//! by the common prefix; a checkpoint consumer still verifies that state.

use crate::authored_reciprocal_program::{
    AuthoredReciprocalProgram, AuthoredReciprocalProgramError,
};

/// An invalid source, absent continuation, or byte-distinct common prefix.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReciprocalPrefixError {
    Original(AuthoredReciprocalProgramError),
    Alternate(AuthoredReciprocalProgramError),
    CompletedOrdinal,
    PrefixMismatch,
}

/// Return the parsed alternate only after verifying exact prefix bytes.
///
/// Both inputs must be valid bounded programs containing at least one
/// remaining row after the designated nonempty completed prefix. A
/// different count, timing, or command is permitted only in the suffix.
pub fn validate_reciprocal_continuation_prefix(
    original: &[u8],
    alternate: &[u8],
    completed: usize,
) -> Result<AuthoredReciprocalProgram, ReciprocalPrefixError> {
    use ReciprocalPrefixError as Error;

    let original_rows = AuthoredReciprocalProgram::parse(original).map_err(Error::Original)?;
    let alternate_rows = AuthoredReciprocalProgram::parse(alternate).map_err(Error::Alternate)?;
    if completed == 0
        || completed >= original_rows.steps().len()
        || completed >= alternate_rows.steps().len()
    {
        return Err(Error::CompletedOrdinal);
    }
    // With an interior ordinal all required rows have a terminator. Split
    // inclusively so CRLF vs LF and the delimiter at the exact boundary
    // aren't accidentally normalized away by the typed parser.
    let prefix_rows = completed + 2;
    let original_lines = original
        .split_inclusive(|&byte| byte == b'\n')
        .take(prefix_rows);
    let alternate_lines = alternate
        .split_inclusive(|&byte| byte == b'\n')
        .take(prefix_rows);
    if !original_lines.eq(alternate_lines) {
        return Err(Error::PrefixMismatch);
    }
    Ok(alternate_rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ReciprocalPrefixError as Error;

    const HEADER: &str = "p01-reciprocal-program-v1\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n";
    const FIRST: &str = "100\t1.0\t-0\t0\t0\n";
    const SECOND: &str = "250\t0\t0\t1\t2e0\n";
    const THIRD: &str = "40\t1\t0\t0\t0";

    fn source(phases: &str) -> String {
        format!("{HEADER}{phases}")
    }

    fn validate(
        original: &str,
        alternate: &str,
        count: usize,
    ) -> Result<AuthoredReciprocalProgram, Error> {
        validate_reciprocal_continuation_prefix(original.as_bytes(), alternate.as_bytes(), count)
    }

    #[test]
    fn exact_common_bytes_allow_changed_suffix_timing_inputs_and_count() {
        let baseline = source(&format!("{FIRST}{SECOND}{THIRD}"));
        let shorter = source(&format!("{FIRST}33\t-2\t0\t3\t0"));
        let alternate = validate(&baseline, &shorter, 1).unwrap();
        assert_eq!(alternate.steps().len(), 2);
        assert_eq!(alternate.total_duration_ms(), 133);
        assert_eq!(alternate.steps()[1].held.airway.get(), -2.0);
        let longer = source(&format!("{FIRST}{SECOND}600\t0\t0\t0\t0\n150\t0\t1\t0\t1"));
        let alternate = validate(&baseline, &longer, 2).unwrap();
        assert_eq!(alternate.steps().len(), 4);
        assert_eq!(alternate.total_duration_ms(), 1100);
        // Only the future terminator style can change.
        let future_crlf = source(&format!("{FIRST}{SECOND}{THIRD}\r\n"));
        assert!(validate(&baseline, &future_crlf, 2).is_ok());
    }

    #[test]
    fn semantic_equivalence_does_not_match_header_rows_or_boundary_delimiter() {
        let baseline = source(&format!("{FIRST}{SECOND}{THIRD}"));
        for changed in [
            baseline.replacen("1.0", "1", 1),
            baseline.replacen("-0", "0", 1),
            baseline.replacen('\n', "\r\n", 1),
            baseline.replace(FIRST, &FIRST.replace('\n', "\r\n")),
            baseline.replace(SECOND, &SECOND.replace('\n', "\r\n")),
            baseline.replace(SECOND, &SECOND.replace("2e0", "2")),
        ] {
            assert!(AuthoredReciprocalProgram::parse(changed.as_bytes()).is_ok());
            assert_eq!(validate(&baseline, &changed, 2), Err(Error::PrefixMismatch));
        }
        let crlf = baseline.replace('\n', "\r\n");
        assert!(validate(&crlf, &crlf, 2).is_ok());
    }

    #[test]
    fn validates_both_whole_programs_and_requires_an_interior_boundary() {
        let baseline = source(&format!("{FIRST}{SECOND}{THIRD}"));
        let shorter = source(&format!("{FIRST}{SECOND}"));
        for count in [0, 2, 3, usize::MAX] {
            assert_eq!(
                validate(&baseline, &shorter, count),
                Err(Error::CompletedOrdinal)
            );
        }
        assert_eq!(
            validate(&shorter, &baseline, 2),
            Err(Error::CompletedOrdinal)
        );
        let bad_future = format!("{baseline}\n1\t0\t0\t0\t-1");
        assert!(matches!(
            validate(&baseline, &bad_future, 1),
            Err(Error::Alternate(_))
        ));
        assert!(matches!(
            validate(&bad_future, &baseline, 1),
            Err(Error::Original(_))
        ));
    }
}
