//! Independent numerical checks for a fictional shared pressure boundary.
//!
//! The reference integrates differential balances directly with fixed-step
//! RK4. It does not use either production closed form or source parameters.

use simumonde_medical::{
    parallel_respiration::ParallelRespiration,
    pressure_driven_liquid::PressureDrivenLiquid,
    respiratory_mechanics::{PassiveCompartment, PassiveRc},
    shared_gauge_pressure::GaugePressurePa,
    shared_pressure_system::{HeldSharedPressure, SharedPressureSystem},
    units::StepMs,
};

const PA_PER_CMH2O: f64 = 98.0665;
const AIR_R: [f64; 2] = [1.4, 0.8];
const AIR_C: [f64; 2] = [0.7, 1.6];
const LIQUID_C: f64 = 0.18;
const INLET_G: f64 = 0.09;
const OUTLET_G: f64 = 0.06;
const INITIAL: Values = [0.2, -0.1, 2.1, 0.0, 0.0];
// [regional volumes in L, liquid storage in mL, signed entered/exited mL]
type Values = [f64; 5];

#[derive(Clone, Copy)]
struct Phase {
    duration_ms: u64,
    external_pa: f64,
    airway_pa: f64,
    source_pa: f64,
    sink_pa: f64,
}

const PHASES: [Phase; 3] = [
    Phase {
        duration_ms: 500,
        external_pa: 3.0,
        airway_pa: 100.0,
        source_pa: 22.0,
        sink_pa: 8.0,
    },
    Phase {
        duration_ms: 950,
        external_pa: 13.0,
        airway_pa: 90.0,
        source_pa: 22.0,
        sink_pa: 8.0,
    },
    Phase {
        duration_ms: 350,
        external_pa: 1.0,
        airway_pa: -20.0,
        source_pa: 7.0,
        sink_pa: 21.0,
    },
];

fn derivative(state: Values, phase: Phase) -> Values {
    let relative_air = (phase.airway_pa - phase.external_pa) / PA_PER_CMH2O;
    let air_0 = (relative_air - state[0] / AIR_C[0]) / AIR_R[0];
    let air_1 = (relative_air - state[1] / AIR_C[1]) / AIR_R[1];
    let chamber = phase.external_pa + state[2] / LIQUID_C;
    let enters = (phase.source_pa - chamber) * INLET_G;
    let exits = (chamber - phase.sink_pa) * OUTLET_G;
    [air_0, air_1, enters - exits, enters, exits]
}

fn add(state: Values, slope: Values, scale: f64) -> Values {
    core::array::from_fn(|i| state[i] + scale * slope[i])
}

fn integrate(mut initial: Values, phase: Phase, slices: u32) -> Values {
    initial[3] = 0.0;
    initial[4] = 0.0;
    let dt = phase.duration_ms as f64 / (1000.0 * f64::from(slices));
    for _ in 0..slices {
        let a = derivative(initial, phase);
        let b = derivative(add(initial, a, dt / 2.0), phase);
        let c = derivative(add(initial, b, dt / 2.0), phase);
        let d = derivative(add(initial, c, dt), phase);
        initial = core::array::from_fn(|i| {
            initial[i] + dt * (a[i] + 2.0 * b[i] + 2.0 * c[i] + d[i]) / 6.0
        });
    }
    initial
}

fn reference(phases: &[Phase], slices: u32) -> Vec<Values> {
    let mut state = INITIAL;
    phases
        .iter()
        .map(|&phase| {
            state = integrate(state, phase, slices);
            state
        })
        .collect()
}

fn run_actual(phases: &[Phase]) -> Vec<Values> {
    let region = |index: usize| {
        PassiveCompartment::new(
            PassiveRc::new(AIR_R[index], AIR_C[index]).unwrap(),
            INITIAL[index],
        )
        .unwrap()
    };
    let air = ParallelRespiration::new([region(0), region(1)]);
    let liquid = PressureDrivenLiquid::new(LIQUID_C, INLET_G, OUTLET_G, INITIAL[2]).unwrap();
    let mut system = SharedPressureSystem::new(air, liquid).unwrap();
    let gauge = |pa| GaugePressurePa::from_pa(pa).unwrap();
    let mut elapsed = 0;
    phases
        .iter()
        .map(|phase| {
            let row = system
                .advance(
                    StepMs::from_millis(phase.duration_ms).unwrap(),
                    HeldSharedPressure {
                        external: gauge(phase.external_pa),
                        airway: gauge(phase.airway_pa),
                        liquid_source: gauge(phase.source_pa),
                        liquid_sink: gauge(phase.sink_pa),
                    },
                )
                .unwrap();
            elapsed += phase.duration_ms;
            assert_eq!(row.respiratory.elapsed_ms, elapsed);
            assert_eq!(row.liquid.elapsed_ms, elapsed);
            [
                row.respiratory.regions[0].volume_excursion_l,
                row.respiratory.regions[1].volume_excursion_l,
                row.liquid.volume_ml,
                row.liquid.entered_ml,
                row.liquid.exited_ml,
            ]
        })
        .collect()
}

fn difference(a: &[Values], b: &[Values]) -> f64 {
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f64::max)
}

fn assert_matches(actual: &[Values], expected: &[Values]) {
    assert_eq!(actual.len(), expected.len());
    for (time_index, (a, b)) in actual.iter().zip(expected).enumerate() {
        for (quantity_index, (x, y)) in a.iter().zip(b).enumerate() {
            assert!(
                x.is_finite() && y.is_finite() && (x - y).abs() <= 2e-10,
                "phase {time_index} quantity {quantity_index}: {x} vs {y}"
            );
        }
    }
}

#[test]
fn independent_rk4_matches_all_volumes_and_signed_integrated_boundary_flows() {
    let actual = run_actual(&PHASES);
    assert_matches(&actual, &reference(&PHASES, 4096));
    let mut previous_storage = INITIAL[2];
    for row in &actual {
        assert!(row[2] > 0.0);
        let closure = previous_storage + row[3] - row[4] - row[2];
        assert!(closure.abs() < 2e-13);
        previous_storage = row[2];
    }
    assert!(actual[2][4] < 0.0); // Last sink-to-store flow stays signed.
}

#[test]
fn oracle_refinement_and_changing_only_external_pressure_show_material_effect() {
    let coarse = reference(&PHASES, 8);
    let medium = reference(&PHASES, 16);
    let fine = reference(&PHASES, 32);
    let finer_difference = difference(&medium, &fine);
    assert!(finer_difference > 0.0);
    assert!(difference(&coarse, &medium) > 10.0 * finer_difference);
    let baseline_phases = PHASES.map(|phase| Phase {
        external_pa: 0.0,
        ..phase
    });
    let baseline = run_actual(&baseline_phases);
    let loaded = run_actual(&PHASES);
    assert_matches(&baseline, &reference(&baseline_phases, 4096));
    // At the second frontier only the imposed exterior differs. Both
    // regional volumes and the liquid storage respond appreciably in this
    // synthetic exercise, rather than only a reported gauge offset.
    assert!(baseline[1][0] - loaded[1][0] > 0.03);
    assert!(baseline[1][1] - loaded[1][1] > 0.06);
    assert!(baseline[1][2] - loaded[1][2] > 0.9);
}
