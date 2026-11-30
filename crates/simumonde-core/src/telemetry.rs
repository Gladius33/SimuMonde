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
}
