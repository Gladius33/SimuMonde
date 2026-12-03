use std::{collections::VecDeque, time::Duration};

const SAMPLE_LIMIT: usize = 128;

/// Recent engine-step wall durations. Empty samples report no quantiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavigationTiming {
    pub sample_count: usize,
    pub sample_limit: usize,
    pub p95: Option<Duration>,
    pub p99: Option<Duration>,
}

#[derive(Default)]
pub(super) struct TimingWindow(VecDeque<Duration>);

impl TimingWindow {
    pub(super) fn extend(&mut self, values: impl IntoIterator<Item = Duration>) {
        for value in values {
            if self.0.len() == SAMPLE_LIMIT {
                self.0.pop_front();
            }
            self.0.push_back(value);
        }
    }

    pub(super) fn summary(&self) -> NavigationTiming {
        let mut values: Vec<_> = self.0.iter().copied().collect();
        values.sort_unstable();
        let percentile = |p: usize| {
            ((values.len() * p).div_ceil(100))
                .checked_sub(1)
                .map(|index| values[index])
        };
        NavigationTiming {
            sample_count: values.len(),
            sample_limit: SAMPLE_LIMIT,
            p95: percentile(95),
            p99: percentile(99),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_rank_ignores_evicted_values_and_empty_windows() {
        let mut window = TimingWindow::default();
        assert_eq!(window.summary().p95, None);
        assert_eq!(window.summary().p99, None);
        window.extend((0..256).map(Duration::from_micros));
        let result = window.summary();
        assert_eq!(result.sample_count, 128);
        assert_eq!(result.p95, Some(Duration::from_micros(249)));
        assert_eq!(result.p99, Some(Duration::from_micros(254)));
    }
}
