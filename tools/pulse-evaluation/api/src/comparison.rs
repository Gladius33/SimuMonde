//! Counterfactual technical controls on the same initial input, not treatments.
use crate::{
    Observation, ProviderCapabilities, SimulationError, SimulationProvider,
    conditions::ConditionedProgram, program::ControlChange, series::SeriesError,
};

#[derive(Debug)]
pub enum ComparisonError {
    IncompatibleInputs,
    IdenticalControls,
    Unsupported(SimulationError),
    Native(SimulationError),
    InvalidTrace(SeriesError),
    ObservablePrefixMismatch,
}

pub struct ConditionedComparison<'a> {
    reference: ConditionedProgram<'a>,
    alternate: ConditionedProgram<'a>,
    boundary_ms: u32,
}

#[derive(Debug)]
pub struct ComparedSample {
    pub offset_ms: u32,
    pub reference: Observation,
    pub alternate: Observation,
}

fn first_effective_difference(a: &[ControlChange], b: &[ControlChange]) -> Option<u32> {
    // At most eight control changes per branch, already ordered and finite.
    let mut offsets: Vec<_> = a.iter().chain(b).map(|event| event.offset_ms).collect();
    offsets.sort_unstable();
    offsets.dedup();
    for offset in offsets {
        let active = |changes: &[ControlChange]| {
            changes
                .iter()
                .rev()
                .find(|c| c.offset_ms <= offset)
                .map(|c| c.normalized_level)
        };
        if active(a) != active(b) {
            return Some(offset);
        }
    }
    None
}

fn exact(a: Observation, b: Observation) -> bool {
    a.simulation_seconds.to_bits() == b.simulation_seconds.to_bits()
        && a.heart_rate_per_min.to_bits() == b.heart_rate_per_min.to_bits()
        && a.breaths_per_min.to_bits() == b.breaths_per_min.to_bits()
}

impl<'a> ConditionedComparison<'a> {
    /// Fully check both requests and their compatibility before any native work.
    pub fn new(
        reference: ConditionedProgram<'a>,
        alternate: ConditionedProgram<'a>,
        caps: &ProviderCapabilities,
    ) -> Result<Self, ComparisonError> {
        reference
            .validate(caps)
            .map_err(ComparisonError::Unsupported)?;
        alternate
            .validate(caps)
            .map_err(ComparisonError::Unsupported)?;
        let r = reference.program;
        let a = alternate.program;
        let p = r.profile();
        let q = a.profile();
        if p.sex_model != q.sex_model
            || p.age_years.to_bits() != q.age_years.to_bits()
            || p.height_m.to_bits() != q.height_m.to_bits()
            || p.weight_kg.to_bits() != q.weight_kg.to_bits()
            || reference.initial_condition.kind != alternate.initial_condition.kind
            || reference.initial_condition.model_parameter.to_bits()
                != alternate.initial_condition.model_parameter.to_bits()
            || r.channel() != a.channel()
            || r.samples().offsets_ms() != a.samples().offsets_ms()
        {
            return Err(ComparisonError::IncompatibleInputs);
        }
        let boundary_ms = first_effective_difference(r.changes(), a.changes())
            .ok_or(ComparisonError::IdenticalControls)?;
        Ok(Self {
            reference,
            alternate,
            boundary_ms,
        })
    }

    pub fn boundary_ms(&self) -> u32 {
        self.boundary_ms
    }

    /// The result is a pair of observed trajectories. Exact observed prefix
    /// agreement is not a statement about hidden state equality or real effects.
    pub fn run(
        &self,
        provider: &(impl SimulationProvider + ?Sized),
    ) -> Result<Vec<ComparedSample>, ComparisonError> {
        // A caller can pass a different provider than the preflight provider.
        self.reference
            .validate(provider.capabilities())
            .map_err(ComparisonError::Unsupported)?;
        self.alternate
            .validate(provider.capabilities())
            .map_err(ComparisonError::Unsupported)?;
        let grid = self.reference.program.samples();
        let reference = provider
            .sample_conditioned_program(self.reference)
            .map_err(ComparisonError::Native)?;
        grid.check_observations(&reference)
            .map_err(ComparisonError::InvalidTrace)?;
        let alternate = provider
            .sample_conditioned_program(self.alternate)
            .map_err(ComparisonError::Native)?;
        grid.check_observations(&alternate)
            .map_err(ComparisonError::InvalidTrace)?;
        let mut rows = Vec::with_capacity(reference.len());
        for ((&offset_ms, reference), alternate) in [0]
            .iter()
            .chain(grid.offsets_ms())
            .zip(reference)
            .zip(alternate)
        {
            if offset_ms <= self.boundary_ms && !exact(reference, alternate) {
                return Err(ComparisonError::ObservablePrefixMismatch);
            }
            rows.push(ComparedSample {
                offset_ms,
                reference,
                alternate,
            });
        }
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pulse440, SimulationRequest, Trace, scenario::ConditionedScenario};
    use std::cell::Cell;

    const REQUEST: &str = "simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.15\ncontrol\texercise\nevent\t0\t0\nevent\t1000\t0.1\nsample\t1000\nsample\t2000\n";

    struct Mock {
        calls: Cell<usize>,
        change_prefix: bool,
    }

    impl SimulationProvider for Mock {
        fn capabilities(&self) -> &'static ProviderCapabilities {
            Pulse440::declared_capabilities()
        }
        fn simulate(&self, _: SimulationRequest<'_>) -> Result<Trace, SimulationError> {
            panic!("must not substitute the simple mode for a conditioned program")
        }
        fn sample_conditioned_program(
            &self,
            _: ConditionedProgram<'_>,
        ) -> Result<Vec<Observation>, SimulationError> {
            let call = self.calls.get();
            self.calls.set(call + 1);
            let before = Observation {
                simulation_seconds: 0.0,
                heart_rate_per_min: 70.0,
                breaths_per_min: 15.0,
            };
            Ok(vec![
                before,
                Observation {
                    simulation_seconds: 1.0,
                    heart_rate_per_min: if self.change_prefix && call > 0 {
                        71.0
                    } else {
                        70.0
                    },
                    ..before
                },
                Observation {
                    simulation_seconds: 2.0,
                    heart_rate_per_min: 71.0 + call as f64,
                    ..before
                },
            ])
        }
    }

    #[test]
    fn rejects_different_inputs_or_equivalent_controls_and_compares_through_boundary() {
        let r = ConditionedScenario::parse(REQUEST.as_bytes()).unwrap();
        let same = REQUEST.replace("event\t1000\t0.1", "event\t400\t0\nevent\t1000\t0.1");
        let s = ConditionedScenario::parse(same.as_bytes()).unwrap();
        let caps = Pulse440::declared_capabilities();
        assert!(matches!(
            ConditionedComparison::new(r.request().unwrap(), s.request().unwrap(), caps),
            Err(ComparisonError::IdenticalControls)
        ));
        let different_profile = REQUEST.replace("male\t35", "male\t36");
        let d = ConditionedScenario::parse(different_profile.as_bytes()).unwrap();
        assert!(matches!(
            ConditionedComparison::new(r.request().unwrap(), d.request().unwrap(), caps),
            Err(ComparisonError::IncompatibleInputs)
        ));
        let alt = REQUEST.replace("1000\t0.1", "1000\t0.2");
        let a = ConditionedScenario::parse(alt.as_bytes()).unwrap();
        let pair =
            ConditionedComparison::new(r.request().unwrap(), a.request().unwrap(), caps).unwrap();
        assert_eq!(pair.boundary_ms(), 1000);
        let same_prefix = Mock {
            calls: Cell::new(0),
            change_prefix: false,
        };
        let row = pair.run(&same_prefix).unwrap();
        assert_eq!(same_prefix.calls.get(), 2);
        assert!(exact(row[1].reference, row[1].alternate));
        assert_ne!(row[2].reference, row[2].alternate);
        let bad_prefix = Mock {
            calls: Cell::new(0),
            change_prefix: true,
        };
        assert!(matches!(
            pair.run(&bad_prefix),
            Err(ComparisonError::ObservablePrefixMismatch)
        ));
    }
}
