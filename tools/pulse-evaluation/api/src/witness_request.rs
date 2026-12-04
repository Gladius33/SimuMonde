//! Stateless, bounded input for capture or observed-prefix recomputation.
use crate::{
    scenario::{ConditionedScenario, MAX_SCENARIO_BYTES, ScenarioError},
    witness::ConditionedWitness,
};

pub enum WitnessOperation {
    Capture { count: usize },
    Recompute(ConditionedWitness),
}

pub struct WitnessRequest<'a> {
    pub program: ConditionedScenario<'a>,
    pub operation: WitnessOperation,
}

impl<'a> WitnessRequest<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ScenarioError> {
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(ScenarioError::TooLarge);
        }
        if !bytes.is_ascii() {
            return Err(ScenarioError::BadEncoding);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| ScenarioError::BadEncoding)?;
        let (header, contents) = text.split_once('\n').ok_or(ScenarioError::BadSchema)?;
        if header.strip_suffix('\r').unwrap_or(header)
            != "simumonde-synthetic-conditioned-witness-request-v1"
        {
            return Err(ScenarioError::BadSchema);
        }
        let (operation, rest) = contents.split_once('\n').ok_or(ScenarioError::BadSchema)?;
        let columns = operation
            .strip_suffix('\r')
            .unwrap_or(operation)
            .split('\t')
            .collect::<Vec<_>>();
        let (program, operation) = match columns.as_slice() {
            ["operation", "capture", count]
                if !count.is_empty() && count.bytes().all(|c| c.is_ascii_digit()) =>
            {
                let program = ConditionedScenario::parse(rest.as_bytes())?;
                let count = count.parse().map_err(|_| ScenarioError::BadValue)?;
                let max = program.request()?.program.samples().offsets_ms().len();
                if !(2..=max).contains(&count) {
                    return Err(ScenarioError::BadValue);
                }
                (program, WitnessOperation::Capture { count })
            }
            ["operation", "recompute"] => {
                let (program, witness) = rest
                    .split_once("\n--witness--\n")
                    .ok_or(ScenarioError::BadSchema)?;
                let program = ConditionedScenario::parse(&rest.as_bytes()[..program.len() + 1])?;
                let witness = ConditionedWitness::decode(witness.as_bytes())
                    .map_err(|_| ScenarioError::BadValue)?;
                (program, WitnessOperation::Recompute(witness))
            }
            _ => return Err(ScenarioError::BadSchema),
        };
        Ok(Self { program, operation })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NativeProbeInfo, Observation};

    const HEADER: &str = "simumonde-synthetic-conditioned-witness-request-v1\n";
    const PROGRAM: &str = "simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.15\ncontrol\texercise\nevent\t0\t0\nevent\t400\t0.15\nsample\t200\nsample\t400\nsample\t1000\n";

    #[test]
    fn capture_counts_and_nested_recomputation_boundaries_are_explicit() {
        let c = format!("{HEADER}operation\tcapture\t2\n{PROGRAM}");
        assert!(matches!(
            WitnessRequest::parse(c.as_bytes()).unwrap().operation,
            WitnessOperation::Capture { count: 2 }
        ));
        let all_rows = format!("{HEADER}operation\tcapture\t4\n{PROGRAM}");
        assert!(matches!(
            WitnessRequest::parse(all_rows.as_bytes()),
            Err(ScenarioError::BadValue)
        ));
        let scheme = ConditionedScenario::parse(PROGRAM.as_bytes()).unwrap();
        let info = NativeProbeInfo {
            provider: "pulse-4.4.0",
            version: "4.4.0",
            revision: "5e29e5b".into(),
            operations: &[],
            checked_local_layout: "data-layout-checked",
        };
        let row = Observation {
            simulation_seconds: 10.0,
            heart_rate_per_min: 67.0,
            breaths_per_min: 11.0,
        };
        let witness = ConditionedWitness::from_prefix(
            &info,
            scheme.request().unwrap(),
            &[
                row,
                Observation {
                    simulation_seconds: 10.2,
                    ..row
                },
            ],
        )
        .unwrap()
        .encode()
        .unwrap();
        let valid = format!("{HEADER}operation\trecompute\n{PROGRAM}--witness--\n{witness}");
        assert!(matches!(
            WitnessRequest::parse(valid.as_bytes()).unwrap().operation,
            WitnessOperation::Recompute(_)
        ));
        let edited = valid.replace("event\t400\t0.15", "event\t400\t0.14");
        let p = WitnessRequest::parse(edited.as_bytes()).unwrap();
        assert!(matches!(
            p.preflight(crate::Pulse440::declared_capabilities()),
            Err(WitnessRequestError::Witness(
                crate::witness::WitnessError::WrongRecipe
            ))
        ));
        assert!(matches!(
            p.preflight(crate::BioGears820::declared_capabilities()),
            Err(WitnessRequestError::Native(
                crate::SimulationError::UnsupportedConditionedProgram
            ))
        ));
        for bad in [
            valid.replace("simumonde-conditioned-program-witness-v1", "other"),
            valid.replace("--witness--", "--file--"),
            valid.replace("operation\trecompute", "operation\trecompute\t/path"),
            valid + "--witness--\n",
        ] {
            assert!(WitnessRequest::parse(bad.as_bytes()).is_err());
        }
    }
}

#[derive(Debug)]
pub enum WitnessRequestError {
    Source(ScenarioError),
    Native(crate::SimulationError),
    Witness(crate::witness::WitnessError),
}

impl WitnessRequest<'_> {
    /// A declaration-only check; actual provider version and observations
    /// are checked after reaching the configured native adapter.
    pub fn preflight(
        &self,
        caps: &crate::ProviderCapabilities,
    ) -> Result<&'static str, WitnessRequestError> {
        let request = self
            .program
            .request()
            .map_err(WitnessRequestError::Source)?;
        request
            .validate(caps)
            .map_err(WitnessRequestError::Native)?;
        match &self.operation {
            WitnessOperation::Capture { .. } => Ok("conditioned-witness-capture"),
            WitnessOperation::Recompute(witness) => {
                witness
                    .check_input(caps.provider, request)
                    .map_err(WitnessRequestError::Witness)?;
                Ok("conditioned-witness-recompute")
            }
        }
    }
}

pub fn capture_prefix(
    provider: &(impl crate::SimulationProvider + ?Sized),
    identity: &crate::NativeProbeInfo,
    request: crate::conditions::ConditionedProgram<'_>,
    count: usize,
) -> Result<ConditionedWitness, WitnessRequestError> {
    use crate::{program::ControlProgram, series::SampleGrid, witness::WitnessError};
    request
        .validate(provider.capabilities())
        .map_err(WitnessRequestError::Native)?;
    if identity.provider != provider.capabilities().provider {
        return Err(WitnessRequestError::Witness(WitnessError::WrongProvider));
    }
    let program = request.program;
    let grid = program.samples();
    if !(2..=grid.offsets_ms().len()).contains(&count) {
        return Err(WitnessRequestError::Witness(WitnessError::BadCount));
    }
    let prefix = SampleGrid::new(&grid.offsets_ms()[..count - 1])
        .map_err(|_| WitnessRequestError::Witness(WitnessError::BadCount))?;
    let limit = program
        .changes()
        .partition_point(|c| c.offset_ms < prefix.horizon_ms());
    let partial = ControlProgram::new(
        program.profile(),
        program.channel(),
        &program.changes()[..limit],
        prefix,
    )
    .map_err(|_| WitnessRequestError::Witness(WitnessError::BadTrace))?;
    let trace = provider
        .sample_conditioned_program(crate::conditions::ConditionedProgram {
            program: partial,
            ..request
        })
        .map_err(WitnessRequestError::Native)?;
    ConditionedWitness::from_prefix(identity, request, &trace).map_err(WitnessRequestError::Witness)
}

pub fn recompute_suffix(
    provider: &(impl crate::SimulationProvider + ?Sized),
    identity: &crate::NativeProbeInfo,
    request: crate::conditions::ConditionedProgram<'_>,
    witness: &ConditionedWitness,
) -> Result<Vec<(u32, crate::Observation)>, WitnessRequestError> {
    use crate::witness::WitnessError;
    request
        .validate(provider.capabilities())
        .map_err(WitnessRequestError::Native)?;
    if identity.provider != provider.capabilities().provider {
        return Err(WitnessRequestError::Witness(WitnessError::WrongProvider));
    }
    witness
        .check_identity(identity, request)
        .map_err(WitnessRequestError::Witness)?;
    let full = provider
        .sample_conditioned_program(request)
        .map_err(WitnessRequestError::Native)?;
    let suffix = witness
        .suffix_after_checked_prefix(identity, request, &full)
        .map_err(WitnessRequestError::Witness)?;
    Ok(
        request.program.samples().offsets_ms()[witness.count() - 1..]
            .iter()
            .copied()
            .zip(suffix.iter().copied())
            .collect(),
    )
}
