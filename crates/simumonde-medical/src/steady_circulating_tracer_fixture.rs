//! Verify that opposing nonzero currents mix inert stock despite zero
//! net volume transfer. The fixed quantities are arbitrary test values.

use crate::{
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    steady_circulating_tracer::{SteadyCirculatingTracer, SteadyCirculatingTracerError},
    steady_inert_circulation::{SteadyInertCirculation, SteadyInertCirculationError},
    units::StepMs,
};
use std::{f64::consts::LN_2, fmt::Write as _};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SteadyTracerFixtureError {
    Duration,
    Gauge(GaugeError),
    Liquid(ClosedCompliantPairError),
    Tracer(SteadyInertCirculationError),
    Assembly(SteadyCirculatingTracerError),
}

/// Two periods of a fixture with tracer half-time 2400 ms.
pub fn run_steady_tracer_fixture() -> Result<String, SteadyTracerFixtureError> {
    use SteadyTracerFixtureError as E;
    let liquid = ClosedCompliantPair::new(120.0, 80.0, 1.0, 1.0, LN_2 / 2.0).map_err(E::Liquid)?;
    let tracer = SteadyInertCirculation::new(100.0, 0.0).map_err(E::Tracer)?;
    let mut system = SteadyCirculatingTracer::new(liquid, tracer).map_err(E::Assembly)?;
    let step = StepMs::from_millis(2400).ok_or(E::Duration)?;
    let zero = GaugePressurePa::from_pa(0.0).map_err(E::Gauge)?;
    let mut trace = String::from(concat!(
        "schema=1\nmodel=steady-circulating-inert-tracer\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "elapsed_ms\tliquid_a_ml\tliquid_b_ml\tliquid_net_a_to_b_ml\tliquid_return_b_to_a_ml\tinert_a\tinert_b\tinert_net_a_to_b\n"
    ));
    for _ in 0..2 {
        let o = system
            .advance(step, zero, zero, 20.0 * LN_2)
            .map_err(E::Assembly)?;
        writeln!(
            trace,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            o.liquid.state.elapsed_ms,
            o.liquid.state.a_ml,
            o.liquid.state.b_ml,
            o.liquid.net_transferred_a_to_b_ml,
            o.liquid.returned_b_to_a_ml,
            o.tracer.a_amount,
            o.tracer.b_amount,
            o.tracer.transfer_a_to_b,
        )
        .expect("writing to a String is infallible");
    }
    Ok(trace)
}
