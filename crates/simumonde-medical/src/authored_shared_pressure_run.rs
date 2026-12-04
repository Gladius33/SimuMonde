//! Transactional execution of a bounded artificial shared-pressure program.
use crate::{
    authored_shared_pressure::AuthoredSharedPressureProgram,
    shared_pressure_system::{
        HeldSharedPressure, SharedPressureError, SharedPressureStep, SharedPressureSystem,
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuthoredSharedPressureFrame {
    pub start_ms: u64,
    pub end_ms: u64,
    pub held: HeldSharedPressure,
    pub observation: SharedPressureStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuthoredSharedPressureRunError {
    /// Zero-based index of the phase that failed.
    pub index: usize,
    pub source: SharedPressureError,
}

/// Traverse every phase on a private copy. Publish neither state nor rows
/// until the entire bounded program succeeds. Times are absolute model times.
pub fn run_authored_shared_pressure(
    model: &mut SharedPressureSystem,
    program: &AuthoredSharedPressureProgram,
) -> Result<Vec<AuthoredSharedPressureFrame>, AuthoredSharedPressureRunError> {
    let mut staged = *model;
    let mut frames = Vec::with_capacity(program.steps().len());
    for (index, phase) in program.steps().iter().enumerate() {
        let start_ms = staged.elapsed_ms();
        let observation = staged
            .advance(phase.duration, phase.held)
            .map_err(|source| AuthoredSharedPressureRunError { index, source })?;
        frames.push(AuthoredSharedPressureFrame {
            start_ms,
            end_ms: staged.elapsed_ms(),
            held: phase.held,
            observation,
        });
    }
    *model = staged;
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        pressure_driven_liquid::PressureDrivenLiquidError,
        shared_pressure_system::demo_shared_pressure_state,
    };

    fn input(rows: &str) -> AuthoredSharedPressureProgram {
        AuthoredSharedPressureProgram::parse(format!(
            "p01-shared-pressure-program-v1\nduration_ms\texternal_pa\tairway_pa\tliquid_source_pa\tliquid_sink_pa\n{rows}"
        ).as_bytes()).unwrap()
    }

    #[test]
    fn exact_boundaries_advance_already_initialized_model_and_preserve_order() {
        let mut model = demo_shared_pressure_state().unwrap();
        let p = input("1000\t0\t392.266\t400\t200\n1000\t98.0665\t392.266\t400\t200\n");
        let trace = run_authored_shared_pressure(&mut model, &p).unwrap();
        assert_eq!((trace[0].start_ms, trace[0].end_ms), (0, 1000));
        assert_eq!((trace[1].start_ms, trace[1].end_ms), (1000, 2000));
        assert!((trace[1].observation.liquid.volume_ml - 250.96675).abs() <= 1e-12);
        let before = model;
        let continuation = run_authored_shared_pressure(&mut model, &p).unwrap();
        assert_eq!(
            (continuation[0].start_ms, continuation[1].end_ms),
            (2000, 4000)
        );
        assert_ne!(before, model);
    }

    #[test]
    fn late_unsupported_equilibrium_does_not_publish_any_prefix_or_mutation() {
        let mut model = demo_shared_pressure_state().unwrap();
        let before = model;
        let p = input("1000\t0\t392.266\t400\t200\n1000\t500\t392.266\t400\t200\n");
        assert_eq!(
            run_authored_shared_pressure(&mut model, &p),
            Err(AuthoredSharedPressureRunError {
                index: 1,
                source: SharedPressureError::Liquid(PressureDrivenLiquidError::NegativeEquilibrium),
            }),
        );
        assert_eq!(model, before);
    }
}
