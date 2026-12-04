//! Verification-only analytic reference for one fixed fictional wall/pair
//! fixture with continuous coupling (not the discrete held-gauge solver).

use crate::units::StepMs;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReferenceState {
    /// Per-region excursion, in L.
    pub air_l: f64,
    pub liquid_a_ml: f64,
}

/// Time is measured from the zero-air, 100 mL chamber-A initial state.
/// The constant toy airway is 1 cmH₂O, with muscle and B gauges zero.
pub fn continuous_wall_fixture_reference(step: StepMs) -> ReferenceState {
    let t = step.as_millis() as f64 / 1000.0;
    let k = core::f64::consts::LN_2;
    let b = 2.0;
    let air_l = -0.5 * (-b * t).exp_m1();
    // Normalized deficit z satisfies z' = k(1-exp(-b*t)-z), z(0)=0.
    let z = if t < 0.01 {
        // Accumulate powers from the Taylor recurrence, retaining O(t²).
        let mut forcing_term = b * t;
        let mut deficit_term = 0.0;
        let mut sum = 0.0;
        for n in 2..=10 {
            deficit_term = (k * t / f64::from(n)) * (forcing_term - deficit_term);
            sum += deficit_term;
            forcing_term *= -b * t / f64::from(n);
        }
        sum
    } else {
        -(-k * t).exp_m1() + k / (b - k) * (-k * t).exp() * (-(b - k) * t).exp_m1()
    };
    ReferenceState {
        air_l,
        liquid_a_ml: 100.0 - (98.0665 / 4.0) * z,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::LN_2;

    #[test]
    fn exact_fixture_matches_independent_quadrature_at_one_second() {
        let n = 4096;
        let h = 1.0 / f64::from(n);
        let mut integral = 0.0;
        for i in 0..n {
            let at = (f64::from(i) + 0.5) * h;
            integral += h * LN_2 * (-LN_2 * (1.0 - at)).exp() * -(-2.0 * at).exp_m1();
        }
        let state = continuous_wall_fixture_reference(StepMs::from_millis(1000).unwrap());
        assert!((state.liquid_a_ml - (100.0 - integral * 98.0665 / 4.0)).abs() <= 1e-6);
        assert!((state.air_l - (1.0 - (-2.0_f64).exp()) / 2.0).abs() <= 1e-15);
    }
    #[test]
    fn short_delay_and_saturation_are_finite() {
        let early = continuous_wall_fixture_reference(StepMs::from_millis(1).unwrap());
        let dominant = (98.0665 / 4.0) * LN_2 * 1e-6;
        assert!(((100.0 - early.liquid_a_ml) / dominant - 1.0).abs() < 0.001);
        let limit = continuous_wall_fixture_reference(StepMs::from_millis(u64::MAX).unwrap());
        assert_eq!(limit.air_l, 0.5);
        assert_eq!(limit.liquid_a_ml, 100.0 - 98.0665 / 4.0);
    }
}
