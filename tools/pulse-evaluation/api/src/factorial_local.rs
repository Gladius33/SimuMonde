use simumonde_pulse_api_probe::{
    Pulse440, SimulationError,
    fictional_factorial::{ArmExecution, CHANNELS, Plan},
    scenario::MAX_SCENARIO_BYTES,
};
use std::{ffi::OsString, fmt::Write as _, io::Read as _, path::Path};

pub fn run(
    args: &[OsString],
    preflight: bool,
    execution: ArmExecution,
) -> Result<String, &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_SCENARIO_BYTES as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "input-read-failed")?;
    let plan = Plan::parse(&raw).map_err(|_| "fictional-factorial-input-invalid")?;
    let (primary_at, level) = plan.primary();
    let mode = plan.factor();
    let label = mode.label();
    let support_at = plan.support_ms();
    if preflight {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        let mut body = format!(
            "{}\tpulse-4.4.0\tfictional-model-only\tnot-executed\n{label}\t{primary_at}\t{level}\nfixed-virtual-support\t{support_at}\nsamples\t{}\n",
            mode.preflight_schema(),
            plan.grid().len()
        );
        if let Some(stop) = plan.withdrawal_ms() {
            writeln!(
                body,
                "{label}-withdrawal\t{stop}\tsupport-command-not-withdrawn"
            )
            .unwrap();
        }
        return Ok(body);
    }
    let [probe, data] = args else {
        return Err("expected-two-operator-paths");
    };
    run_with_execution(Path::new(probe), Path::new(data), &plan, execution)
}

pub(crate) fn run_configured(
    probe: &Path,
    data: &Path,
    plan: &Plan,
) -> Result<String, &'static str> {
    run_with_execution(probe, data, plan, ArmExecution::Serial)
}

fn run_with_execution(
    probe: &Path,
    data: &Path,
    plan: &Plan,
    execution: ArmExecution,
) -> Result<String, &'static str> {
    let (primary_at, level) = plan.primary();
    let support_at = plan.support_ms();
    let mode = plan.factor();
    let label = mode.label();
    if !(probe.is_absolute() && data.is_absolute()) {
        return Err("absolute-operator-path-required");
    }
    let model =
        Pulse440::from_local_install(probe, data).map_err(|_| "native-install-unavailable")?;
    let comparison = model
        .run_factorial_with_execution(plan, execution)
        .map_err(|error| match error {
            SimulationError::Timeout => "native-factorial-timeout",
            SimulationError::UnsupportedAction => "native-factorial-driver-unavailable",
            _ => "native-factorial-evidence-invalid",
        })?;
    let mut output = format!(
        "{}\tpulse-4.4.0\t{}\t{}\tsample-before-command\tfictional-model-only\n",
        mode.result_schema(),
        comparison.revision,
        comparison.step_ms,
    );
    writeln!(
        &mut output,
        "controls\t{}\t{primary_at}\t{level}\t{support_at}",
        plan.condition()
    )
    .unwrap();
    if let Some(stop) = plan.withdrawal_ms() {
        writeln!(
            &mut output,
            "{label}-withdrawal\t{stop}\tsupport-command-not-withdrawn"
        )
        .unwrap();
    }
    writeln!(&mut output, "arms\t{}", mode.arms().join("\t")).unwrap();
    output.push_str("attribution\tmatched-model-contrast-not-clinical-effect\n");
    writeln!(
        output,
        "columns\tms\tsignal\tunit\t{}\t{label}-without-support\t{label}-with-support\tsupport-without-{label}\tsupport-with-{label}\tdifference-of-differences",
        mode.arms().join("\t"),
    )
    .unwrap();
    for row in comparison.contrasts {
        let (_, name, unit) = CHANNELS[row.signal_index];
        let [a, b, c, d] = row.values;
        writeln!(
            &mut output,
            "observed\t{}\t{name}\t{unit}\t{a}\t{b}\t{c}\t{d}\t{}\t{}\t{}\t{}\t{}",
            row.at_ms,
            row.primary_without_support,
            row.primary_with_support,
            row.support_without_primary,
            row.support_with_primary,
            row.difference_of_differences,
        )
        .unwrap();
    }
    writeln!(
        &mut output,
        "complete\t{}\tno-patient-treatment-or-outcomes-inferred",
        plan.grid().len(),
    )
    .unwrap();
    Ok(output)
}
