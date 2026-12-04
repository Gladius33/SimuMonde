//! Causal index selection on a discrete synthetic observation timeline.
//!
//! The first uniform tick is one period after zero; the last tick is the
//! greatest exact period multiple at or before the final source timestamp.
//! A tick uses the latest source index known at that tick, including exact
//! timestamp matches. If none exists, the result records the absence instead
//! of filling or interpolating with a future observation. No model dynamics
//! or measurements are calculated here.

pub const MAX_SOURCE_ROWS: usize = 128;
pub const MAX_SAMPLED_ROWS: u64 = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SampleIndex {
    pub elapsed_ms: u64,
    pub source_index: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SamplingError {
    EmptySource,
    TooManySourceRows,
    ZeroPeriod,
    ZeroTimestamp { index: usize },
    NonIncreasingTimestamp { index: usize },
    TooManySampledRows,
}

/// Select source indexes for at most 128 exact positive uniform ticks.
/// A positive period beyond the source horizon returns an empty result.
pub fn sample_indices(
    elapsed_ms: &[u64],
    period_ms: u64,
) -> Result<Vec<SampleIndex>, SamplingError> {
    if period_ms == 0 {
        return Err(SamplingError::ZeroPeriod);
    }
    let Some(&horizon) = elapsed_ms.last() else {
        return Err(SamplingError::EmptySource);
    };
    if elapsed_ms.len() > MAX_SOURCE_ROWS {
        return Err(SamplingError::TooManySourceRows);
    }
    let mut previous = 0;
    for (index, &stamp) in elapsed_ms.iter().enumerate() {
        if stamp == 0 {
            return Err(SamplingError::ZeroTimestamp { index });
        }
        if stamp <= previous {
            return Err(SamplingError::NonIncreasingTimestamp { index });
        }
        previous = stamp;
    }
    let count = horizon / period_ms;
    if count > MAX_SAMPLED_ROWS {
        return Err(SamplingError::TooManySampledRows);
    }
    let mut result = Vec::with_capacity(count as usize);
    let mut cursor = 0;
    for step in 1..=count {
        // step <= floor(horizon / period_ms) proves both exactness and safety
        // of the multiplication even when the horizon is u64::MAX.
        let tick = step * period_ms;
        while elapsed_ms.get(cursor).is_some_and(|&stamp| stamp <= tick) {
            cursor += 1;
        }
        result.push(SampleIndex {
            elapsed_ms: tick,
            source_index: cursor.checked_sub(1),
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(elapsed_ms: u64, source_index: Option<usize>) -> SampleIndex {
        SampleIndex {
            elapsed_ms,
            source_index,
        }
    }

    #[test]
    fn nonuniform_timeline_never_reads_future_or_interpolates() {
        assert_eq!(
            sample_indices(&[15, 20, 33, 75], 10).unwrap(),
            [
                row(10, None),
                row(20, Some(1)),
                row(30, Some(1)),
                row(40, Some(2)),
                row(50, Some(2)),
                row(60, Some(2)),
                row(70, Some(2)),
            ]
        );
        assert_eq!(
            sample_indices(&[5, 10], 5).unwrap(),
            [row(5, Some(0)), row(10, Some(1))]
        );
        assert!(sample_indices(&[5, 10], 11).unwrap().is_empty());
    }

    #[test]
    fn rejects_empty_invalid_or_descending_inputs_before_readback() {
        assert_eq!(sample_indices(&[1], 0), Err(SamplingError::ZeroPeriod));
        assert_eq!(sample_indices(&[], 1), Err(SamplingError::EmptySource));
        assert_eq!(
            sample_indices(&[0, 5], 5),
            Err(SamplingError::ZeroTimestamp { index: 0 })
        );
        assert_eq!(
            sample_indices(&[1, 0], 5),
            Err(SamplingError::ZeroTimestamp { index: 1 })
        );
        for stamps in [[1, 1], [2, 1]] {
            assert_eq!(
                sample_indices(&stamps, 5),
                Err(SamplingError::NonIncreasingTimestamp { index: 1 })
            );
        }
        let mut too_many = [0; MAX_SOURCE_ROWS + 1];
        for (index, row) in too_many.iter_mut().enumerate() {
            *row = index as u64 + 1;
        }
        assert_eq!(
            sample_indices(&too_many, 129),
            Err(SamplingError::TooManySourceRows)
        );
        assert_eq!(
            sample_indices(&[129], 1),
            Err(SamplingError::TooManySampledRows)
        );
    }

    #[test]
    fn exact_capacity_and_u64_boundaries_never_wrap() {
        let stamps = core::array::from_fn::<_, MAX_SOURCE_ROWS, _>(|index| index as u64 + 1);
        let all = sample_indices(&stamps, 1).unwrap();
        assert_eq!(all.len() as u64, MAX_SAMPLED_ROWS);
        assert_eq!(all.last(), Some(&row(128, Some(127))));
        assert_eq!(
            sample_indices(&[u64::MAX], u64::MAX).unwrap(),
            [row(u64::MAX, Some(0))]
        );
        let half = u64::MAX / 2;
        assert_eq!(
            sample_indices(&[u64::MAX - 1, u64::MAX], half).unwrap(),
            [row(half, None), row(u64::MAX - 1, Some(0))]
        );
        assert_eq!(
            sample_indices(&[u64::MAX], 1),
            Err(SamplingError::TooManySampledRows)
        );
    }
}
