//! Offline structural arithmetic verification only: no simulation or
//! attestation that the submitted native-looking trace came from any solver.
use crate::{cellml_feedforward as transfer, cellml_reviewed_series as series, local_study_router};

pub const AUDIT: &str = "simumonde-cellml-feedforward-audit-v1";
const FRAME: &str = "simumonde-cellml-feedforward-result-v1\tone-direction-no-feedback-no-patient-treatment-or-outcomes";
const ALLOWED_ROUTE: &str = "no-fallback-explicit-scalar-feedforward";
pub const MAX_DOCUMENT: usize = transfer::MAX_DOCUMENT + 3 * series::MAX_REPLY + 2048;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Evidence<'a> {
    pub source_bundle: &'a str,
    pub target_bundle: &'a str,
    pub source_samples: u32,
    pub target_samples: u32,
    pub handoff_ms: u32,
    pub micros: i32,
    pub unit: transfer::Unit,
    pub control_micros: Option<i32>,
}

fn contrast(
    line: &str,
    output: &str,
    label: &str,
    unit: &str,
    applied: [f64; 2],
    reference: [f64; 2],
) -> bool {
    let a = applied[0] - reference[0];
    let b = applied[1] - reference[1];
    a.is_finite()
        && b.is_finite()
        && line == format!("observed-contrast\t{output}\t{unit}\t{label}\t{a:e}\t{b:e}")
}

fn result_text(text: &str) -> Option<&str> {
    if text.starts_with(FRAME) {
        return Some(text);
    }
    let (outer, inner) = text.split_once('\n')?;
    let mut fields = outer.split('\t');
    if fields.next()? == "simumonde-fictional-study-route-v1"
        && fields.next()? == transfer::ROUTE_ID
        && fields.next()? == transfer::ROUTE_SCOPE
        && fields.next()? == "native-result"
        && fields.next()? == ALLOWED_ROUTE
        && fields.next().is_none()
    {
        Some(inner)
    } else {
        None
    }
}

pub fn audit(input: &[u8]) -> Option<Evidence<'_>> {
    if input.len() > MAX_DOCUMENT || !input.is_ascii() {
        return None;
    }
    let (intro, rest) = std::str::from_utf8(input)
        .ok()?
        .split_once("\nrequest-begin\n")?;
    let mut header = intro.split('\n');
    if header.next()? != AUDIT {
        return None;
    }
    let source_pin = header.next()?.strip_prefix("source-bundle-sha256\t")?;
    let target_pin = header.next()?.strip_prefix("target-bundle-sha256\t")?;
    if !series::digest(source_pin)
        || !series::digest(target_pin)
        || source_pin == target_pin
        || header.next().is_some()
    {
        return None;
    }
    let (document, text) = rest.split_once("result-begin\n")?;
    let inner = if document.starts_with(local_study_router::ROUTER_SCHEMA) {
        let routed = local_study_router::parse(document.as_bytes()).ok()?;
        if routed.engine != local_study_router::Engine::LibOpenCorFeedforward {
            return None;
        }
        routed.payload
    } else {
        document.as_bytes()
    };
    let plan = transfer::parse(inner)?;
    let unit = plan.unit.as_str();

    let (head, text) = result_text(text)?.split_once("\nsource-begin\n")?;
    let (header, transfer_line) = head.split_once('\n')?;
    if header != FRAME {
        return None;
    }
    let (source, text) = text.split_once("source-end\ntarget-begin\n")?;
    let (target, mut tail) = text.split_once("target-end\n")?;
    let source_req = transfer::source_request(&plan);
    let source_req = series::parse(source_req.as_bytes())?;
    let (source_bundle, _, source_last) = transfer::endpoints(&source_req, source)?;
    let micros = transfer::transfer_micros(source_last)?;
    if source_bundle != source_pin
        || transfer_line
            != format!(
                "transfer\t{}\t{}\t{}\t{unit}\t{micros}",
                plan.handoff_ms, plan.source_observation, plan.target_initial,
            )
    {
        return None;
    }
    let target_req = transfer::target_request(&plan, micros)?;
    let target_req = series::parse(target_req.as_bytes())?;
    let (target_bundle, target_first, target_last) = transfer::endpoints(&target_req, target)?;
    if target_bundle != target_pin {
        return None;
    }
    if let Some(control) = plan.unlinked_control_micros {
        let (mode, remainder) = tail.split_once("\ncontrol-begin\n")?;
        if control == micros
            || mode != format!("unlinked-control-micro\t{control}\tsame-target-and-absolute-grid")
        {
            return None;
        }
        let (control_wire, result) = remainder.split_once("control-end\n")?;
        let ctrl_req = transfer::target_request(&plan, control)?;
        let ctrl_req = series::parse(ctrl_req.as_bytes())?;
        let (ctrl_bundle, control_first, control_last) =
            transfer::endpoints(&ctrl_req, control_wire)?;
        if ctrl_bundle != target_bundle {
            return None;
        }
        let (start, remaining) = result.split_once('\n')?;
        let (end, remainder) = remaining.split_once('\n')?;
        if !contrast(
            start,
            plan.target_observation,
            "start",
            unit,
            target_first,
            control_first,
        ) || !contrast(
            end,
            plan.target_observation,
            "end",
            unit,
            target_last,
            control_last,
        ) {
            return None;
        }
        tail = remainder;
    }
    if !tail.is_empty() {
        return None;
    }
    Some(Evidence {
        source_bundle,
        target_bundle,
        source_samples: plan.source_grid.steps + 1,
        target_samples: plan.target_grid.steps + 1,
        handoff_ms: plan.handoff_ms,
        micros,
        unit: plan.unit,
        control_micros: plan.unlinked_control_micros,
    })
}

pub fn report(e: &Evidence<'_>) -> String {
    format!(
        concat!(
            "simumonde-cellml-feedforward-audit-result-v1\tstructure-and-arithmetic-only\t",
            "no-native-execution-no-authentication\n",
            "bundles\t{}\t{}\n",
            "handoff\t{}\t{}-micros\t{}\n",
            "samples\t{}\t{}\t{}\n"
        ),
        e.source_bundle,
        e.target_bundle,
        e.handoff_ms,
        e.unit.as_str(),
        e.micros,
        e.source_samples,
        e.target_samples,
        if e.control_micros.is_some() {
            e.target_samples
        } else {
            0
        },
    )
}
