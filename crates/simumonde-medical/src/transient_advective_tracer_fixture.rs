//! Demonstrate changing liquid volumes and inert transport in both
//! directions, with the amount loaded from the actual donating store.
use crate::{
    closed_compliant_pair::{ClosedCompliantPair, ClosedCompliantPairError},
    shared_gauge_pressure::{GaugeError, GaugePressurePa},
    steady_inert_circulation::{SteadyInertCirculation, SteadyInertCirculationError},
    transient_advective_tracer::{TransientAdvectiveTracer, TransientAdvectiveTracerError},
    units::StepMs,
};
use std::{f64::consts::LN_2, fmt::Write as _};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransientTracerFixtureError {
    Duration,
    Gauge(GaugeError),
    Liquid(ClosedCompliantPairError),
    Tracer(SteadyInertCirculationError),
    Assembly(TransientAdvectiveTracerError),
}

/// Two held phases reverse the sole hydraulic connection.
pub fn run_transient_tracer_fixture() -> Result<String, TransientTracerFixtureError> {
    use TransientTracerFixtureError as E;
    let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, LN_2 / 2.0).map_err(E::Liquid)?;
    let tracer = SteadyInertCirculation::new(100.0, 0.0).map_err(E::Tracer)?;
    let mut system = TransientAdvectiveTracer::new(liquid, tracer).map_err(E::Assembly)?;
    let step = StepMs::from_millis(1000).ok_or(E::Duration)?;
    let zero = GaugePressurePa::from_pa(0.0).map_err(E::Gauge)?;
    let mut record = String::from(concat!(
        "schema=1\nmodel=transient-advective-inert-tracer\n",
        "intended_use=fictional-simulation\nclinical_use=unsupported\n",
        "elapsed_ms\tliquid_a_ml\tliquid_b_ml\tliquid_a_to_b_ml\tinert_a\tinert_b\tinert_a_to_b\n"
    ));
    for raw in [8.0, -8.0] {
        let gauge = GaugePressurePa::from_pa(raw).map_err(E::Gauge)?;
        let o = system.advance(step, gauge, zero).map_err(E::Assembly)?;
        writeln!(
            record,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            o.liquid.elapsed_ms,
            o.liquid.a_ml,
            o.liquid.b_ml,
            o.liquid.transferred_a_to_b_ml,
            o.tracer.a_amount,
            o.tracer.b_amount,
            o.tracer.transfer_a_to_b
        )
        .expect("writing to a String is infallible");
    }
    Ok(record)
}
