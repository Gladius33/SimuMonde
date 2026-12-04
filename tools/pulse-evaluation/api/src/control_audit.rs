//! Native acceptance of timed synthetic controls, not clinical or causal validation.
use std::fmt::Write as _;

use crate::{
    Observation, ProviderCapabilities, SimulationError, conditions::ConditionedProgram,
    decode_pulse_trajectory_with_condition,
};

#[derive(Debug)]
pub struct AcceptedControl {
    pub offset_ms: u32,
    pub normalized_level: f64,
    pub native_clock_seconds: f64,
}

#[derive(Debug)]
pub struct ConditionedControlAudit {
    pub native_revision: String,
    pub observations: Vec<Observation>,
    pub accepted: Vec<AcceptedControl>,
}

pub fn validate(
    request: ConditionedProgram<'_>,
    caps: &ProviderCapabilities,
) -> Result<(), SimulationError> {
    if !caps.conditioned_control_audit {
        return Err(SimulationError::UnsupportedControlAudit);
    }
    request.validate(caps)
}

pub(crate) fn decode(
    raw: &[u8],
    request: ConditionedProgram<'_>,
) -> Result<ConditionedControlAudit, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let text = std::str::from_utf8(raw).map_err(|_| Invalid)?;
    let mut lines = text.strip_suffix('\n').ok_or(Invalid)?.split('\n');
    let header = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
    let [
        protocol,
        version,
        revision,
        count,
        condition,
        model,
        channel,
        events,
    ] = header.as_slice()
    else {
        return Err(Invalid);
    };
    let program = request.program;
    if *channel != program.channel() || events.parse::<usize>() != Ok(program.changes().len()) {
        return Err(Invalid);
    }
    let grid = program.samples();
    let mut sample_wire =
        format!("{protocol}\t{version}\t{revision}\t{count}\t{condition}\t{model}\n");
    for _ in 0..=grid.offsets_ms().len() {
        let row = lines.next().ok_or(Invalid)?;
        writeln!(sample_wire, "{row}").expect("writing to String is infallible");
    }
    let observations = decode_pulse_trajectory_with_condition(
        sample_wire.as_bytes(),
        grid,
        "pulse-conditioned-audit-v1",
        Some(request.initial_condition),
    )?;
    let origin = observations[0].simulation_seconds;
    let mut accepted: Vec<AcceptedControl> = Vec::with_capacity(program.changes().len());
    for planned in program.changes() {
        let row = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
        let ["accepted-control", offset, level, clock] = row.as_slice() else {
            return Err(Invalid);
        };
        let level = level.parse::<f64>().map_err(|_| Invalid)?;
        let clock = clock.parse::<f64>().map_err(|_| Invalid)?;
        if offset.parse::<u32>() != Ok(planned.offset_ms)
            || level.to_bits() != planned.normalized_level.to_bits()
            || !clock.is_finite()
            || (clock - origin - f64::from(planned.offset_ms) / 1000.0).abs() > 1e-8
            || accepted
                .last()
                .is_some_and(|earlier| earlier.native_clock_seconds >= clock)
        {
            return Err(Invalid);
        }
        accepted.push(AcceptedControl {
            offset_ms: planned.offset_ms,
            normalized_level: level,
            native_clock_seconds: clock,
        });
    }
    if lines.next().is_some() {
        return Err(Invalid);
    }
    Ok(ConditionedControlAudit {
        native_revision: revision.to_string(),
        observations,
        accepted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BioGears820, Pulse440, scenario::ConditionedScenario};

    #[test]
    fn native_control_acknowledgment_binds_offsets_values_and_engine_clocks() {
        let document = ConditionedScenario::parse(b"simumonde-synthetic-conditioned-program-v1\nprofile\tmale\t35\t1.78\t75\ncondition\tchronic-anemia\t0.15\ncontrol\texercise\nevent\t0\t0\nevent\t1000\t0.15\nsample\t1000\nsample\t2000\n").unwrap();
        let request = document.request().unwrap();
        validate(request, Pulse440::declared_capabilities()).unwrap();
        assert!(matches!(
            validate(request, BioGears820::declared_capabilities()),
            Err(SimulationError::UnsupportedControlAudit)
        ));
        let good = "pulse-conditioned-audit-v1\t4.4.0\t5e29e5b\t3\tchronic-anemia\t0.15\texercise\t2\n0\t10\t67\t13\n1000\t11\t67\t13\n2000\t12\t69\t15\naccepted-control\t0\t0\t10\naccepted-control\t1000\t0.15\t11\n";
        let result = decode(good.as_bytes(), request).unwrap();
        assert_eq!(result.observations.len(), 3);
        assert_eq!(result.accepted[1].offset_ms, 1000);
        assert_eq!(result.accepted[1].native_clock_seconds, 11.0);
        for bad in [
            good.replace(
                "accepted-control\t1000\t0.15\t11",
                "accepted-control\t1000\t0.15\t11.1",
            ),
            good.replace(
                "accepted-control\t1000\t0.15\t11",
                "accepted-control\t1000\t0.1\t11",
            ),
            good.replace("accepted-control\t1000\t0.15\t11\n", ""),
            good.replace("\texercise\t2\n", "\texercise\t1\n"),
            good.replace("5e29e5b", "0000000"),
        ] {
            assert!(decode(bad.as_bytes(), request).is_err());
        }
    }
}
