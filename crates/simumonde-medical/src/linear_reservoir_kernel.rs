//! Analytic volume weights for a fictional linear-input, first-order store.
//! Input basis weights are one half each before loss. Each drain weight is
//! computed separately from its storage counterpart for small durations.

pub(crate) struct LinearWeights {
    pub stored: [f64; 2],
    pub drained: [f64; 2],
}

pub(crate) fn linear_weights(x: f64) -> LinearWeights {
    debug_assert!(x.is_finite() && x >= 0.0);
    if x < 0.125 {
        // Integrate the series for (1-exp(-xr)) against r and (1-r).
        // r is the normalized remaining time to the end of the interval.
        let mut term = x;
        let mut drained = [0.0, 0.0];
        for k in 1..=10 {
            let k = f64::from(k);
            drained[0] += term / (k + 2.0);
            drained[1] += term / ((k + 1.0) * (k + 2.0));
            term *= -x / (k + 1.0);
        }
        LinearWeights {
            stored: drained.map(|w| 0.5 - w),
            drained,
        }
    } else {
        let decay = (-x).exp();
        let phi = -(-x).exp_m1() / x;
        let stored = [(phi - decay) / x, (1.0 - phi) / x];
        LinearWeights {
            drained: stored.map(|w| 0.5 - w),
            stored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linear_weights_keep_the_short_time_drain_and_long_time_retention() {
        let short = linear_weights(1e-12);
        assert!(short.drained[0] > short.drained[1] && short.drained[1] > 0.0);
        assert!((short.drained[0] / 1e-12 - 1.0 / 3.0).abs() < 1e-12);
        let long = linear_weights(1e150);
        assert!((long.stored[0] * 1e300 - 1.0).abs() < 1e-12);
        assert!((long.stored[1] * 1e150 - 1.0).abs() < 1e-12);
        for x in [0.0, 1e-12, 0.1249999, 0.125, 1.0, 30.0, 1e150] {
            let w = linear_weights(x);
            for (stored, drained) in w.stored.into_iter().zip(w.drained) {
                assert!((0.0..=0.5).contains(&stored) && (0.0..=0.5).contains(&drained));
                assert!((stored + drained - 0.5).abs() < 1e-15);
            }
        }
    }
}
