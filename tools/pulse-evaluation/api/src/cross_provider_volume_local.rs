use crate::{RequestPlan, cellml_reviewed_local, osp_local::trusted_path};
use simumonde_pulse_api_probe::{
    cellml_feedforward, cellml_reviewed_series, cross_provider_volume as bridge,
};
use std::ffi::OsString;

pub(crate) fn examine(
    args: &[OsString],
    checking: bool,
    input: &[u8],
) -> Result<String, &'static str> {
    let plan = bridge::parse(input).ok_or("invalid-cross-provider-volume")?;
    if checking {
        return if args.is_empty() {
            Ok(bridge::preflight(&plan))
        } else {
            Err("preflight-takes-no-native-paths")
        };
    }
    if args.len() != bridge::OPERATOR_ARGUMENTS {
        return Err("wrong-cross-provider-volume-runtime-arguments");
    }
    let (pulse, cellml) = args.split_at(2);
    if cellml[5].to_str() != Some(plan.target_profile) {
        return Err("cross-provider-volume-target-profile-pin-mismatch");
    }
    let binary = trusted_path(&pulse[0], false)?;
    let data = trusted_path(&pulse[1], true)?;
    let source = RequestPlan::new("pulse-4.4.0")?.respond(
        Some((
            binary.to_str().ok_or("operator-path-invalid")?,
            data.to_str().ok_or("operator-path-invalid")?,
        )),
        plan.source.as_bytes(),
    )?;
    let sample = bridge::inspect_pulse(&plan, &source)
        .ok_or("cross-provider-volume-native-observation-did-not-verify")?;
    let request = bridge::cellml_request(&plan, sample);
    let native_plan = cellml_reviewed_series::parse(request.as_bytes())
        .ok_or("invalid-derived-cellml-volume-start")?;
    let target = cellml_reviewed_local::examine(cellml, false, request.as_bytes())?;
    cellml_feedforward::endpoints(&native_plan, &target)
        .ok_or("cross-provider-volume-target-receipt-did-not-verify")?;
    Ok(format!(
        concat!(
            "simumonde-pulse-cellml-volume-transfer-result-v1\tone-way-inert-receiver-no-clinical-use\n",
            "transfer\t{}\ttidal-volume\tmL\t{}\tmicrolitres\t{}\tnearest-ties-even\n",
            "source-begin\n{}source-end\ntarget-begin\n{}target-end\n"
        ),
        plan.boundary_ms, sample.ml, sample.microlitres, source, target,
    ))
}

pub(crate) fn audit() -> Result<String, &'static str> {
    use simumonde_pulse_api_probe::cross_provider_volume_audit as check;
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(check::MAX_DOCUMENT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cross-provider-volume-audit-input-unavailable")?;
    check::audit(&bytes).ok_or("cross-provider-volume-record-did-not-verify")
}
