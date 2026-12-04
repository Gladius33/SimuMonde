//! Verify both gross passive directions across one internal reversal,
//! then expose the two old-donor inert fluxes. Values are invented.

use crate::{
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    directional_advective_tracer::{DirectionalAdvectiveTracer, DirectionalAdvectiveTracerError},
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    steady_inert_circulation::{SteadyInertCirculation, SteadyInertCirculationError},
    units::StepMs,
};
use std::fmt::Write as _;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectionalTracerFixtureError {
    Duration,
    Gauge(GaugeError),
    Liquid(ClosedCompliantPairError),
    Tracer(SteadyInertCirculationError),
    Assembly(DirectionalAdvectiveTracerError),
}

/// At fixed return and exterior load the passive link reverses within one interval.
pub fn run_directional_tracer_fixture() -> Result<String, DirectionalTracerFixtureError> {
    use DirectionalTracerFixtureError as E;
    let liquid = ClosedCompliantPair::new(99.0, 101.0, 1.0, 1.0, 0.5).map_err(E::Liquid)?;
    let tracer = SteadyInertCirculation::new(99.0, 0.0).map_err(E::Tracer)?;
    let mut system = DirectionalAdvectiveTracer::new(liquid, tracer).map_err(E::Assembly)?;
    let step = StepMs::from_millis(1000).ok_or(E::Duration)?;
    let zero = GaugePressurePa::from_pa(0.0).map_err(E::Gauge)?;
    let o = system.advance(step, zero, zero, 1.0).map_err(E::Assembly)?;
    let mut record = String::from(concat!(
        "schema=1\nmodel=directional-inert-advection\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "mixing=explicit-old-donor-per-held-phase\n",
        "elapsed_ms\tliquid_a_ml\tliquid_b_ml\tpassive_a_to_b_ml\tpassive_b_to_a_ml\treturn_b_to_a_ml\tnet_a_to_b_ml\tinert_a_to_b\tinert_b_to_a\tinert_a\tinert_b\n"
    ));
    writeln!(
        record,
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        o.liquid.liquid.state.elapsed_ms,
        o.liquid.liquid.state.a_ml,
        o.liquid.liquid.state.b_ml,
        o.liquid.forward_a_to_b_ml,
        o.liquid.reverse_b_to_a_ml,
        o.liquid.liquid.returned_b_to_a_ml,
        o.liquid.liquid.net_transferred_a_to_b_ml,
        o.tracer.moved_a_to_b_amount,
        o.tracer.moved_b_to_a_amount,
        o.tracer.state.a_amount,
        o.tracer.state.b_amount,
    )
    .expect("writing to a String is infallible");
    Ok(record)
}
