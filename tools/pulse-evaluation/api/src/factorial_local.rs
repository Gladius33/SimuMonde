use simumonde_pulse_api_probe::{
    Pulse440,
    fictional_factorial::{ARMS, CHANNELS, Plan},
    scenario::MAX_SCENARIO_BYTES,
};
use std::{ffi::OsString, fmt::Write as _, io::Read as _, path::Path};

pub fn run(args: &[OsString], preflight: bool) -> Result<String, &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_SCENARIO_BYTES as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "input-read-failed")?;
    let plan = Plan::parse(&raw).map_err(|_| "fictional-factorial-input-invalid")?;
    let (exercise_at, level) = plan.exercise();
    let support_at = plan.support_ms();
    if preflight {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        let mut body = format!(
            "simumonde-factorial-preflight-v1\tpulse-4.4.0\tfictional-model-only\tnot-executed\nexercise\t{exercise_at}\t{level}\nfixed-virtual-support\t{support_at}\nsamples\t{}\n",
            plan.grid().len()
        );
        if let Some(stop) = plan.withdrawal_ms() {
            writeln!(
                body,
                "exercise-withdrawal\t{stop}\tsupport-command-not-withdrawn"
            )
            .unwrap();
        }
        return Ok(body);
    }
    let [probe, data] = args else {
        return Err("expected-two-operator-paths");
    };
    let (probe, data) = (Path::new(probe), Path::new(data));
    if !(probe.is_absolute() && data.is_absolute()) {
        return Err("absolute-operator-path-required");
    }
    let model =
        Pulse440::from_local_install(probe, data).map_err(|_| "native-install-unavailable")?;
    let comparison = model
        .run_fictional_factorial(&plan)
        .map_err(|_| "native-factorial-evidence-invalid")?;
    let mut output = format!(
        "simumonde-factorial-result-v1\tpulse-4.4.0\t{}\t{}\tsample-before-command\tfictional-model-only\n",
        comparison.revision, comparison.step_ms,
    );
    writeln!(
        &mut output,
        "controls\t{}\t{exercise_at}\t{level}\t{support_at}",
        plan.condition()
    )
    .unwrap();
    if let Some(stop) = plan.withdrawal_ms() {
        writeln!(
            &mut output,
            "exercise-withdrawal\t{stop}\tsupport-command-not-withdrawn"
        )
        .unwrap();
    }
    writeln!(&mut output, "arms\t{}", ARMS.join("\t")).unwrap();
    output.push_str("attribution\tmatched-model-contrast-not-clinical-effect\n");
    output.push_str("columns\tms\tsignal\tunit\treference\texercise-only\tvirtual-support-only\tboth\texercise-without-support\texercise-with-support\tsupport-without-exercise\tsupport-with-exercise\tdifference-of-differences\n");
    for row in comparison.contrasts {
        let (_, name, unit) = CHANNELS[row.signal_index];
        let [a, b, c, d] = row.values;
        writeln!(
            &mut output,
            "observed\t{}\t{name}\t{unit}\t{a}\t{b}\t{c}\t{d}\t{}\t{}\t{}\t{}\t{}",
            row.at_ms,
            row.exercise_without_support,
            row.exercise_with_support,
            row.support_without_exercise,
            row.support_with_exercise,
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
