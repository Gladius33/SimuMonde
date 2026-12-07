//! A one-way numerical adapter from an owned synthetic observation into a
//! separately reviewed CellML model. It does not compose physiology owners.
use crate::{
    Pulse440, cellml_reviewed_series as series, scenario::ObservationScenario, signals::Signal,
};

pub const ROUTE_ID: &str = "pulse-4.4.0-to-libopencor-reviewed-volume";
pub const SCOPE: &str = "fictional-observation-to-inert-volume-no-clinical-use";
pub const SCHEMA: &str = "simumonde-pulse-cellml-volume-transfer-request-v1";
pub const OPERATOR_ARGUMENTS: usize = 9;
pub const MAX_DOCUMENT: usize = 1500;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Plan<'a> {
    pub source: &'a str,
    pub boundary_ms: u32,
    pub target_profile: &'a str,
    pub step_ms: u32,
    pub steps: u32,
    pub target_initial: &'a str,
    pub target_observe: &'a str,
}

fn positive(raw: &str) -> Option<u32> {
    if !matches!(raw.as_bytes().first(), Some(b'1'..=b'9'))
        || !raw.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    raw.parse().ok()
}

fn label(raw: &str) -> Option<&str> {
    let (alias, unit) = raw.split_once('\t')?;
    ((1..=36).contains(&alias.len())
        && alias.as_bytes()[0].is_ascii_lowercase()
        && alias
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
        && unit == "l")
        .then_some(alias)
}

pub fn parse(input: &[u8]) -> Option<Plan<'_>> {
    if input.len() > MAX_DOCUMENT || !input.is_ascii() {
        return None;
    }
    let (fields, source) = std::str::from_utf8(input)
        .ok()?
        .split_once("\nsource-begin\n")?;
    let mut lines = fields.split('\n');
    if lines.next()? != SCHEMA {
        return None;
    }
    let boundary_ms = positive(lines.next()?.strip_prefix("boundary-ms\t")?)?;
    let target_profile = lines.next()?.strip_prefix("target-profile-sha256\t")?;
    let (step, count) = lines
        .next()?
        .strip_prefix("target-grid-ms\t")?
        .split_once('\t')?;
    let (step_ms, steps) = (positive(step)?, positive(count)?);
    let target_initial = label(lines.next()?.strip_prefix("target-initial\t")?)?;
    let target_observe = label(lines.next()?.strip_prefix("target-observe\t")?)?;
    if lines.next().is_some()
        || !series::digest(target_profile)
        || boundary_ms > series::MAX_HORIZON_MS
        || step_ms > series::MAX_STEP_MS
        || steps > series::MAX_STEPS
        || step_ms.checked_mul(steps)? > series::MAX_HORIZON_MS
    {
        return None;
    }
    let source = source.strip_suffix("source-end\n")?;
    let observed = ObservationScenario::parse(source.as_bytes()).ok()?;
    let request = observed.request();
    let select = observed.selection();
    if request.duration_ms != boundary_ms
        || request.action.id != "none"
        || request.action.normalized_level != 0.
        || select.selected() != [Signal::TidalVolume]
    {
        return None;
    }
    select
        .validate(request, Pulse440::declared_capabilities())
        .ok()?;
    Some(Plan {
        source,
        boundary_ms,
        target_profile,
        step_ms,
        steps,
        target_initial,
        target_observe,
    })
}

pub fn preflight(plan: &Plan<'_>) -> String {
    format!(
        concat!(
            "simumonde-pulse-cellml-volume-transfer-preflight-v1\tno-native-model-executed\n",
            "source\tpulse-4.4.0\ttidal-volume\tmL\t{}\n",
            "target\t{}\t{}\t{}\tl\t{}\t{}\n",
            "conversion\tone-mL-is-1000-microlitres\tno-feedback-no-clinical-use\n"
        ),
        plan.boundary_ms,
        plan.target_profile,
        plan.target_initial,
        plan.target_observe,
        plan.step_ms,
        plan.steps,
    )
}
