//! Numerical comparison of fictional passive-compartment observations.
//!
//! The supplied traces must share an exact increasing simulation-time grid.
//! At the common release sample, the excursions must agree. Each score is
//! computed from that sample through the last endpoint, inclusive. The area
//! is the trapezoidal sum of the **absolute sampled values**, not an analytic
//! integral of the underlying model or of a signed curve through zero.
//! The units are L for peak and L·s for area. A lower score only describes
//! this input trace and does not establish real-world outcomes or usefulness.

pub const MAX_COMPARISON_SAMPLES: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub elapsed_ms: u64,
    pub excursion_l: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceScore {
    pub peak_abs_excursion_l: f64,
    pub integrated_abs_excursion_l_s: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedbackComparison {
    pub release_ms: u64,
    pub end_ms: u64,
    /// Number of scored samples, including the release sample.
    pub sample_count: usize,
    pub open: TraceScore,
    pub corrected: TraceScore,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScoreTrace {
    Open,
    Corrected,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScoreError {
    Empty,
    TooManySamples,
    LengthMismatch,
    TimelineMismatch { index: usize },
    NonIncreasingTime { index: usize },
    NonFiniteExcursion { trace: ScoreTrace, index: usize },
    MissingRelease,
    NoPostRelease,
    DifferentReleaseValue,
    NumericRange { trace: ScoreTrace, index: usize },
}

/// Compare two aligned traces without allocating or resampling either one.
/// An error returns no partial scores.
pub fn compare(
    open: &[Sample],
    corrected: &[Sample],
    release_ms: u64,
) -> Result<FeedbackComparison, ScoreError> {
    if open.len() > MAX_COMPARISON_SAMPLES || corrected.len() > MAX_COMPARISON_SAMPLES {
        return Err(ScoreError::TooManySamples);
    }
    if open.len() != corrected.len() {
        return Err(ScoreError::LengthMismatch);
    }
    if open.is_empty() {
        return Err(ScoreError::Empty);
    }
    let mut previous = None;
    let mut release = None;
    for (index, (a, b)) in open.iter().zip(corrected).enumerate() {
        let now = a.elapsed_ms;
        if now != b.elapsed_ms {
            return Err(ScoreError::TimelineMismatch { index });
        }
        if previous.is_some_and(|earlier| now <= earlier) {
            return Err(ScoreError::NonIncreasingTime { index });
        }
        for (sample, trace) in [(a, ScoreTrace::Open), (b, ScoreTrace::Corrected)] {
            if !sample.excursion_l.is_finite() {
                return Err(ScoreError::NonFiniteExcursion { trace, index });
            }
        }
        if now == release_ms {
            release = Some(index);
        }
        previous = Some(now);
    }

    let release = release.ok_or(ScoreError::MissingRelease)?;
    let end = open.len() - 1;
    if release == end {
        return Err(ScoreError::NoPostRelease);
    }
    if open[release].excursion_l != corrected[release].excursion_l {
        return Err(ScoreError::DifferentReleaseValue);
    }
    Ok(FeedbackComparison {
        release_ms,
        end_ms: open[end].elapsed_ms,
        sample_count: open.len() - release,
        open: measure(open, release, ScoreTrace::Open)?,
        corrected: measure(corrected, release, ScoreTrace::Corrected)?,
    })
}

fn measure(
    samples: &[Sample],
    release: usize,
    trace: ScoreTrace,
) -> Result<TraceScore, ScoreError> {
    let mut previous = samples[release];
    let mut peak = previous.excursion_l.abs();
    let mut area = 0.0;
    for (index, &next) in samples.iter().enumerate().skip(release + 1) {
        let a = previous.excursion_l.abs();
        let b = next.excursion_l.abs();
        let low = a.min(b);
        // Algebraically (a + b)/2, without adding two very large magnitudes.
        let mean = low + (a.max(b) - low) * 0.5;
        let seconds = (next.elapsed_ms - previous.elapsed_ms) as f64 / 1000.0;
        area = mean.mul_add(seconds, area);
        if !area.is_finite() {
            return Err(ScoreError::NumericRange { trace, index });
        }
        peak = peak.max(b);
        previous = next;
    }
    Ok(TraceScore {
        peak_abs_excursion_l: peak,
        integrated_abs_excursion_l_s: area,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn row(elapsed_ms: u64, excursion_l: f64) -> Sample {
        Sample {
            elapsed_ms,
            excursion_l,
        }
    }

    #[test]
    fn compares_hand_calculated_nonuniform_grid_after_exact_release() {
        let open = [
            row(100, 40.0),
            row(1000, -2.0),
            row(1500, 4.0),
            row(3500, -6.0),
        ];
        let corrected = [
            row(100, -90.0),
            row(1000, -2.0),
            row(1500, 1.0),
            row(3500, 0.0),
        ];
        let scores = compare(&open, &corrected, 1000).unwrap();
        assert_eq!(
            (scores.release_ms, scores.end_ms, scores.sample_count),
            (1000, 3500, 3)
        );
        assert_eq!(
            scores.open,
            TraceScore {
                peak_abs_excursion_l: 6.0,
                integrated_abs_excursion_l_s: 11.5,
            }
        );
        assert_eq!(
            scores.corrected,
            TraceScore {
                peak_abs_excursion_l: 2.0,
                integrated_abs_excursion_l_s: 1.75,
            }
        );
    }

    #[test]
    fn rejects_bad_grid_invalid_release_and_nonfinite_samples_even_before_release() {
        let good = [row(0, 0.0), row(1000, 1.0), row(2000, 1.0)];
        assert_eq!(compare(&[], &[], 0), Err(ScoreError::Empty));
        assert_eq!(
            compare(&good, &good[..2], 0),
            Err(ScoreError::LengthMismatch)
        );
        assert_eq!(compare(&good, &good, 1), Err(ScoreError::MissingRelease));
        assert_eq!(compare(&good, &good, 2000), Err(ScoreError::NoPostRelease));
        let mut bad = good;
        bad[1].elapsed_ms = 900;
        assert_eq!(
            compare(&good, &bad, 0),
            Err(ScoreError::TimelineMismatch { index: 1 })
        );
        for invalid in [0, 999] {
            bad = good;
            bad[0].elapsed_ms = invalid;
            bad[1].elapsed_ms = invalid;
            assert_eq!(
                compare(&bad, &bad, invalid),
                Err(ScoreError::NonIncreasingTime { index: 1 })
            );
        }
        bad = good;
        bad[1].excursion_l = 0.0;
        assert_eq!(
            compare(&good, &bad, 1000),
            Err(ScoreError::DifferentReleaseValue)
        );
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            bad[0].excursion_l = value;
            assert_eq!(
                compare(&good, &bad, 1000),
                Err(ScoreError::NonFiniteExcursion {
                    trace: ScoreTrace::Corrected,
                    index: 0,
                })
            );
        }
    }

    #[test]
    fn uses_exact_integer_time_differences_and_checks_capacity_and_overflow() {
        let mut last = [row(0, 0.0); MAX_COMPARISON_SAMPLES];
        for (index, s) in last.iter_mut().enumerate() {
            *s = row(u64::MAX - 127 + index as u64, 1.0);
        }
        let score = compare(&last, &last, u64::MAX - 1).unwrap();
        assert_eq!(score.sample_count, 2);
        assert_eq!(score.open.integrated_abs_excursion_l_s, 0.001);
        let too_many = [row(0, 0.0); MAX_COMPARISON_SAMPLES + 1];
        assert_eq!(
            compare(&too_many, &too_many, 0),
            Err(ScoreError::TooManySamples)
        );

        let large = [row(0, f64::MAX), row(1, f64::MAX)];
        assert!(
            compare(&large, &large, 0)
                .unwrap()
                .open
                .integrated_abs_excursion_l_s
                .is_finite()
        );
        let ordinary = [row(0, 0.0), row(3000, 0.0)];
        let overflowing = [row(0, 0.0), row(3000, f64::MAX)];
        assert_eq!(
            compare(&ordinary, &overflowing, 0),
            Err(ScoreError::NumericRange {
                trace: ScoreTrace::Corrected,
                index: 1,
            })
        );
    }
}
