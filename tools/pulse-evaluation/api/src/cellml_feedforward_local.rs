use crate::cellml_reviewed_local;
use simumonde_pulse_api_probe::{cellml_feedforward as transfer, cellml_reviewed_series as series};
use std::ffi::OsString;
use std::io::Read as _;

const ARGUMENTS_PER_MODEL: usize = 7;

pub(crate) fn serve(args: &[OsString], checking: bool) -> Result<String, &'static str> {
    let mut body = Vec::new();
    std::io::stdin()
        .lock()
        .take(transfer::MAX_DOCUMENT as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| "feedforward-input-unavailable")?;
    examine(args, checking, &body)
}

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    input: &[u8],
) -> Result<String, &'static str> {
    let plan = transfer::parse(input).ok_or("invalid-reviewed-cellml-feedforward-plan")?;
    if checking {
        return if args.is_empty() {
            Ok(transfer::preflight(&plan))
        } else {
            Err("feedforward-preflight-takes-no-native-paths")
        };
    }
    if args.len() != transfer::OPERATOR_ARGUMENTS {
        return Err("wrong-reviewed-cellml-feedforward-runtime-arguments");
    }
    let (a, b) = args.split_at(ARGUMENTS_PER_MODEL);
    if a[5].to_str() != Some(plan.source_profile) || b[5].to_str() != Some(plan.target_profile) {
        return Err("feedforward-operator-profile-pin-mismatch");
    }

    let source_request = transfer::source_request(&plan);
    let source_plan =
        series::parse(source_request.as_bytes()).ok_or("invalid-derived-source-plan")?;
    let from = cellml_reviewed_local::examine(a, false, source_request.as_bytes())?;
    let (source_model, _, handoff_values) =
        transfer::endpoints(&source_plan, &from).ok_or("invalid-native-source-endpoint")?;
    let unit = plan.unit.as_str();
    let fixed = transfer::transfer_micros(handoff_values)
        .ok_or("feedforward-native-solvers-do-not-agree-on-a-fixed-bin")?;

    let target_request =
        transfer::target_request(&plan, fixed).ok_or("invalid-derived-target-setting")?;
    let target_plan =
        series::parse(target_request.as_bytes()).ok_or("invalid-derived-target-plan")?;
    let into = cellml_reviewed_local::examine(b, false, target_request.as_bytes())?;
    let (target_model, target_first, target_last) =
        transfer::endpoints(&target_plan, &into).ok_or("invalid-native-target-endpoint")?;
    if source_model == target_model {
        return Err("feedforward-requires-two-distinct-model-snapshots");
    }
    use std::fmt::Write as _;
    let mut output = format!(
        concat!(
            "simumonde-cellml-feedforward-result-v1\tone-direction-no-feedback-no-patient-treatment-or-outcomes\n",
            "transfer\t{}\t{}\t{}\t{unit}\t{}\n",
            "source-begin\n{}source-end\ntarget-begin\n{}target-end\n"
        ),
        plan.handoff_ms,
        plan.source_observation,
        plan.target_initial,
        fixed,
        from,
        into,
        unit = unit,
    );
    if let Some(control) = plan.unlinked_control_micros {
        if fixed == control {
            return Err("unlinked-control-must-differ-from-real-transferred-value");
        }
        let doc =
            transfer::target_request(&plan, control).ok_or("invalid-derived-control-setting")?;
        let ctrl = series::parse(doc.as_bytes()).ok_or("invalid-derived-control-plan")?;
        let unlinked = cellml_reviewed_local::examine(b, false, doc.as_bytes())?;
        let (control_model, control_first, control_last) =
            transfer::endpoints(&ctrl, &unlinked).ok_or("invalid-native-control-endpoint")?;
        if control_model != target_model {
            return Err("unlinked-control-changed-target-model");
        }
        fn difference(a: [f64; 2], b: [f64; 2]) -> Result<[f64; 2], &'static str> {
            let d = [a[0] - b[0], a[1] - b[1]];
            d.iter()
                .all(|v| v.is_finite())
                .then_some(d)
                .ok_or("nonfinite-control-contrast")
        }
        let start = difference(target_first, control_first)?;
        let end = difference(target_last, control_last)?;
        write!(
            output,
            concat!(
                "unlinked-control-micro\t{}\tsame-target-and-absolute-grid\n",
                "control-begin\n{}control-end\n",
                "observed-contrast\t{}\t{unit}\tstart\t{:e}\t{:e}\n",
                "observed-contrast\t{}\t{unit}\tend\t{:e}\t{:e}\n"
            ),
            control,
            unlinked,
            plan.target_observation,
            start[0],
            start[1],
            plan.target_observation,
            end[0],
            end[1],
            unit = unit,
        )
        .map_err(|_| "cannot-format-feedforward-contrast")?;
    }
    Ok(output)
}

pub(crate) fn audit() -> Result<String, &'static str> {
    use simumonde_pulse_api_probe::cellml_feedforward_audit as check;
    let mut body = Vec::new();
    std::io::stdin()
        .lock()
        .take(check::MAX_DOCUMENT as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| "feedforward-audit-input-unavailable")?;
    let evidence = check::audit(&body).ok_or("feedforward-receipt-did-not-verify")?;
    Ok(check::report(&evidence))
}
