//! Offline structural arithmetic validation. The record is not a native
//! execution attestation and cannot authenticate the recorded source.
use crate::{
    cellml_feedforward, cellml_reviewed_series as series, cross_provider_volume as bridge,
    local_study_router,
};

pub const SCHEMA: &str = "simumonde-pulse-cellml-volume-transfer-audit-v1";
pub const MAX_DOCUMENT: usize = series::MAX_REPLY + bridge::MAX_DOCUMENT + 2048;

pub fn audit(payload: &[u8]) -> Option<String> {
    if payload.len() > MAX_DOCUMENT || !payload.is_ascii() {
        return None;
    }
    let wire = std::str::from_utf8(payload).ok()?;
    let (meta, remainder) = wire.split_once("\nrequest-begin\n")?;
    let mut fields = meta.split('\n');
    if fields.next()? != SCHEMA {
        return None;
    }
    let expected_bundle = fields.next()?.strip_prefix("target-bundle-sha256\t")?;
    if !series::digest(expected_bundle) || fields.next().is_some() {
        return None;
    }
    let (request, record) = remainder.split_once("result-begin\n")?;
    let route = local_study_router::parse(request.as_bytes()).ok()?;
    if route.engine != local_study_router::Engine::PulseCellmlVolume {
        return None;
    }
    let plan = bridge::parse(route.payload)?;
    let (header, content) = record.split_once('\n')?;
    let expected_header = format!(
        "simumonde-fictional-study-route-v1\t{}\t{}\tnative-result\tno-fallback-explicit-cross-provider-volume",
        bridge::ROUTE_ID,
        bridge::SCOPE,
    );
    if header != expected_header {
        return None;
    }
    let (meta, frames) = content.split_once("\nsource-begin\n")?;
    let (result_header, transfer) = meta.split_once('\n')?;
    if result_header
        != "simumonde-pulse-cellml-volume-transfer-result-v1\tone-way-inert-receiver-no-clinical-use"
    {
        return None;
    }
    let (source, target) = frames.split_once("source-end\ntarget-begin\n")?;
    let target = target.strip_suffix("target-end\n")?;
    let sample = bridge::inspect_pulse(&plan, source)?;
    let expected_transfer = format!(
        "transfer\t{}\ttidal-volume\tmL\t{}\tmicrolitres\t{}\tnearest-ties-even",
        plan.boundary_ms, sample.ml, sample.microlitres
    );
    if transfer != expected_transfer {
        return None;
    }
    let target_document = bridge::cellml_request(&plan, sample);
    let parsed = series::parse(target_document.as_bytes())?;
    let (bundle, _, _) = cellml_feedforward::endpoints(&parsed, target)?;
    if bundle != expected_bundle {
        return None;
    }
    Some(format!(
        concat!(
            "simumonde-pulse-cellml-volume-transfer-audit-result-v1\tstructure-and-arithmetic-only\t",
            "no-native-execution-no-authentication\n",
            "source\tpulse-4.4.0\t5e29e5b\t{}\ttidal-volume\tmL\t{}\n",
            "target\t{}\t{}\tmicrolitres\t{}\n"
        ),
        plan.boundary_ms,
        sample.ml,
        bundle,
        sample.microlitres,
        plan.steps + 1,
    ))
}
