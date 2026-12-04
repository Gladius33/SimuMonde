//! Bounded wall-clock samples. Not part of deterministic simulation state.

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SampleSummary {
    pub count: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub avg_ms: f64,
    pub budget_pct_p95: f64,
}

/// The measured p95 cost as a percentage of one configured tick's duration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BudgetObservation {
    NoSamples,
    InvalidTickDuration,
    NumericOverflow,
    FinitePercent(f64),
}

/// Machine-readable wall-clock metrics with no nonfinite numeric fields.
/// An empty window uses zero for elapsed metrics and `NoSamples` for budget.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TelemetryObservation {
    pub count: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub avg_ms: f64,
    pub budget_pct_p95: BudgetObservation,
}

#[derive(Clone)]
pub struct TickSamples {
    values: Vec<f32>,
    cursor: usize,
    count: usize,
    sum: f64,
}

impl TickSamples {
    pub fn new(window: usize) -> Option<Self> {
        if !(1..=65_536).contains(&window) {
            return None;
        }
        Some(Self {
            values: vec![0.0; window],
            cursor: 0,
            count: 0,
            sum: 0.0,
        })
    }

    pub fn clear(&mut self) {
        self.cursor = 0;
        self.count = 0;
        self.sum = 0.0;
    }

    pub fn record(&mut self, ms: f64) -> bool {
        if !ms.is_finite() || ms < 0.0 || ms > f64::from(f32::MAX) {
            return false;
        }
        let value = ms as f32;
        if self.count == self.values.len() {
            self.sum -= f64::from(self.values[self.cursor]);
        } else {
            self.count += 1;
        }
        self.values[self.cursor] = value;
        self.sum += f64::from(value);
        self.cursor = (self.cursor + 1) % self.values.len();
        true
    }

    pub fn summary(&self, tick_ms: f64) -> SampleSummary {
        if self.count == 0 {
            return SampleSummary::default();
        }
        let mut sorted = self.values[..self.count].to_vec();
        sorted.sort_unstable_by(f32::total_cmp);
        let percentile = |p: f64| {
            let i = ((self.count as f64 * p).floor() as usize).min(self.count - 1);
            f64::from(sorted[i])
        };
        let p95 = percentile(0.95);
        SampleSummary {
            count: self.count,
            p50_ms: percentile(0.5),
            p95_ms: p95,
            p99_ms: percentile(0.99),
            avg_ms: self.sum / self.count as f64,
            budget_pct_p95: if tick_ms.is_finite() && tick_ms > 0.0 {
                100.0 * p95 / tick_ms
            } else {
                0.0
            },
        }
    }

    /// Observe the same bounded sample window and percentile ranks as
    /// `summary`, distinguishing unavailable budgets from a measured zero.
    pub fn observation(&self, tick_ms: f64) -> TelemetryObservation {
        use BudgetObservation::{FinitePercent, InvalidTickDuration, NoSamples, NumericOverflow};

        let summary = self.summary(tick_ms);
        let budget_pct_p95 = if summary.count == 0 {
            NoSamples
        } else if !tick_ms.is_finite() || tick_ms <= 0.0 {
            InvalidTickDuration
        } else if !summary.budget_pct_p95.is_finite() {
            NumericOverflow
        } else {
            FinitePercent(summary.budget_pct_p95)
        };
        // Recompute from the bounded live window. A rolling sum can lose
        // small samples when a much larger sample is later evicted; summing
        // at most 65,536 finite f32 values in f64 cannot overflow.
        let avg_ms = if self.count == 0 {
            0.0
        } else {
            self.values[..self.count]
                .iter()
                .map(|&ms| f64::from(ms))
                .sum::<f64>()
                / self.count as f64
        };
        TelemetryObservation {
            count: summary.count,
            p50_ms: summary.p50_ms,
            p95_ms: summary.p95_ms,
            p99_ms: summary.p99_ms,
            avg_ms,
            budget_pct_p95,
        }
    }
}
