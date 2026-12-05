use simumonde_pulse_api_probe::{
    Pulse440,
    cardio_renal_pulmonary::{BOUNDARY, Plan},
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
    let plan = Plan::parse(&raw).map_err(|_| "fictional-multi-condition-input-invalid")?;
    let (onset, stop, effort) = plan.window();
    let [lung, left, right] = plan.coefficients();
    if preflight {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        let mut receipt = format!(
            "simumonde-cardio-renal-pulmonary-preflight-v1\tpulse-4.4.0\tfictional-model-only\tnot-executed\ninitial-model\t{lung}\t{left}\t{right}\nexercise-window\t{onset}\t{stop}\t{effort}\nsamples\t{}\n",
            plan.grid().len()
        );
        if plan.projection().is_some() {
            for (_, id, unit) in plan.selected_signals() {
                writeln!(receipt, "selected\t{id}\t{unit}").unwrap();
            }
        }
        return Ok(receipt);
    }
    let [probe, data] = args else {
        return Err("expected-two-operator-paths");
    };
    let (probe, data) = (Path::new(probe), Path::new(data));
    run_study(probe, data, &plan)
}

/// One formatter and native runner for dedicated and standard API entry points.
pub(crate) fn run_study(probe: &Path, data: &Path, plan: &Plan) -> Result<String, &'static str> {
    if !(probe.is_absolute() && data.is_absolute()) {
        return Err("absolute-operator-path-required");
    }
    let (onset, stop, effort) = plan.window();
    let [lung, left, right] = plan.coefficients();
    let pulse =
        Pulse440::from_local_install(probe, data).map_err(|_| "native-install-unavailable")?;
    let study = pulse
        .run_cardio_renal_pulmonary(plan)
        .map_err(|_| "native-multi-condition-evidence-invalid")?;
    let preset = plan.preset_at();
    let schema = if preset.is_some() {
        "simumonde-cardio-renal-preset-result-v1"
    } else {
        "simumonde-cardio-renal-pulmonary-result-v1"
    };
    let arms = plan.arm_names();
    let mut out = format!(
        "{schema}\tpulse-4.4.0\t{}\t{BOUNDARY}\tfictional-model-only\ninitial-model\t{lung}\t{left}\t{right}\nexercise-window\t{onset}\t{stop}\t{effort}\n",
        study.revision
    );
    if let Some(at) = preset {
        writeln!(
            out,
            "virtual-preset\t{at}\tfixed-model-only-no-care-settings"
        )
        .unwrap();
    }
    writeln!(out, "arms\t{}", arms.join("\t")).unwrap();
    out.push_str("clock\tmatched-elapsed-not-identical-initial-state\n");
    out.push_str("renal-output-scope\tnative-signed-path-and-average-diagnostics-not-observed-kidney-function\n");
    if let Some(selected) = plan.projection() {
        writeln!(out, "projection\trequest-selected\t{}", selected.len()).unwrap();
        for (i, signal, _) in plan.selected_signals() {
            if i >= 7 {
                for (name, arm) in arms.into_iter().zip(&study.arms) {
                    let negative = arm.iter().filter(|row| row.values[i] < 0.).count();
                    writeln!(
                        out,
                        "negative-selected-native-renal-samples\t{name}\t{signal}\t{negative}"
                    )
                    .unwrap();
                }
            }
        }
    } else {
        for (name, arm) in arms.into_iter().zip(&study.arms) {
            let filter = arm.iter().filter(|row| row.values[7] < 0.0).count();
            let ureter = arm.iter().filter(|row| row.values[8] < 0.0).count();
            writeln!(
                out,
                "negative-native-renal-samples\t{name}\t{filter}\t{ureter}"
            )
            .unwrap();
        }
    }
    if preset.is_some() {
        writeln!(
            out,
            "columns\tms\tsignal\tunit\t{}\tpreset-by-model-interaction",
            arms.join("\t")
        )
        .unwrap();
    } else {
        out.push_str("columns\tms\tsignal\tunit\treference\tpulmonary-only\trenal-only\tcombined\tcombined-minus-pulmonary-minus-renal-plus-reference\n");
    }
    for (sample, at) in plan.grid().iter().enumerate() {
        for (i, name, unit) in plan.selected_signals() {
            let [a, b, c, d] = std::array::from_fn(|arm| study.arms[arm][sample].values[i]);
            let contrast = if preset.is_some() {
                (d - c) - (b - a)
            } else {
                (d - b) - (c - a)
            };
            if !contrast.is_finite() {
                return Err("native-multi-condition-evidence-invalid");
            }
            writeln!(
                out,
                "observed\t{at}\t{name}\t{unit}\t{a}\t{b}\t{c}\t{d}\t{contrast}"
            )
            .unwrap();
        }
    }
    writeln!(
        out,
        "complete\t{}\tno-patient-treatment-or-outcomes-inferred",
        plan.grid().len()
    )
    .unwrap();
    Ok(out)
}
