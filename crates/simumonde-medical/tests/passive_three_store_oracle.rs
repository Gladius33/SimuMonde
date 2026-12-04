//! An independent numerical oracle for a fictional, nonreacting tracer.

use simumonde_medical::{passive_three_store::ThreeStore, units::StepMs};

type Amounts = [f64; 3];

/// Equal conductance on the edges 0–1 and 1–2. Evaluate the conserved
/// flux balance directly; no analytic coefficients or eigenmodes are used.
fn derivative([left, middle, right]: Amounts, conductance: f64) -> Amounts {
    let edge_01 = conductance * (left - middle);
    let edge_12 = conductance * (middle - right);
    [-edge_01, edge_01 - edge_12, edge_12]
}

fn add_scaled(state: Amounts, slope: Amounts, offset: f64) -> Amounts {
    core::array::from_fn(|i| state[i] + offset * slope[i])
}

fn integrate(initial: Amounts, conductance: f64, duration_ms: u64, slices: u32) -> Amounts {
    let h = duration_ms as f64 / (1000.0 * f64::from(slices));
    let mut state = initial;
    for _ in 0..slices {
        let k1 = derivative(state, conductance);
        let k2 = derivative(add_scaled(state, k1, h / 2.0), conductance);
        let k3 = derivative(add_scaled(state, k2, h / 2.0), conductance);
        let k4 = derivative(add_scaled(state, k3, h), conductance);
        state = core::array::from_fn(|i| {
            let weighted = k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i];
            state[i] + h * weighted / 6.0
        });
    }
    state
}

fn actual(initial: Amounts, conductance: f64, duration_ms: u64) -> Amounts {
    ThreeStore::new(initial)
        .unwrap()
        .advance(conductance, StepMs::from_millis(duration_ms).unwrap())
        .unwrap()
        .amounts()
}

fn max_distance(a: Amounts, b: Amounts) -> f64 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f64::max)
}

fn assert_close(observed: Amounts, expected: Amounts, tolerance: f64) {
    for (store, (a, b)) in observed.into_iter().zip(expected).enumerate() {
        assert!(
            a.is_finite() && b.is_finite() && (a - b).abs() <= tolerance,
            "store {store}: {a} differs from {b} (absolute tolerance {tolerance})"
        );
    }
}

#[test]
fn analytical_engine_matches_refined_rk4_for_independent_gradients() {
    for (initial, conductance, milliseconds) in [
        ([9.0, 0.0, 0.0], 0.5, 1),
        ([0.0, 6.0, 0.0], 1.0, 1000),
        ([8.0, 5.0, 1.0], 1.3, 1250),
        ([1.0, 0.0, 10.0], 4.0, 4000),
        ([0.0, 0.0, 0.0], 0.5, 5000),
        ([2.0, 2.0, 2.0], 0.5, 1000),
        ([7.0, 2.0, 1.0], 0.0, 5000),
    ] {
        let mass: f64 = initial.iter().sum();
        let observed = actual(initial, conductance, milliseconds);
        let expected = integrate(initial, conductance, milliseconds, 4096);
        assert!(observed.iter().all(|&amount| amount >= 0.0));
        assert_close(observed, expected, 2e-10 * mass.max(1.0));
        let final_mass: f64 = observed.iter().sum();
        assert!((mass - final_mass).abs() <= 2e-13 * mass.max(1.0));
    }
}

#[test]
fn oracle_converges_with_refinement_and_preserves_mirror_symmetry() {
    let initial = [9.0, 0.5, 1.0];
    let mirrored = [initial[2], initial[1], initial[0]];
    let conductance = 1.7;
    let duration_ms = 2300;
    let coarse = integrate(initial, conductance, duration_ms, 16);
    let medium = integrate(initial, conductance, duration_ms, 32);
    let fine = integrate(initial, conductance, duration_ms, 64);
    assert!(max_distance(coarse, medium) > 10.0 * max_distance(medium, fine));

    let actual_a = actual(initial, conductance, duration_ms);
    let actual_b = actual(mirrored, conductance, duration_ms);
    let reference = integrate(initial, conductance, duration_ms, 4096);
    let reference_mirror = integrate(mirrored, conductance, duration_ms, 4096);
    let reflect = |x: Amounts| [x[2], x[1], x[0]];
    assert_close(actual_a, reference, 2e-10);
    assert_close(actual_a, reflect(actual_b), 2e-13);
    assert_close(reference, reflect(reference_mirror), 2e-13);
}
