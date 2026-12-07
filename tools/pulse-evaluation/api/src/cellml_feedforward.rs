//! Explicit, one-way transfer between two reviewed mathematical CellML models.
//! No simultaneous solve, fallback, biology/clinical semantics or hidden state.

use crate::cellml_reviewed_series::{
    self as series, MAX_ABS_MICROS, SCHEMA as SOURCE, SEGMENT_SCHEMA as TARGET, digest,
};

pub const ROUTE_ID: &str = "libopencor-reviewed-feedforward-1.20261113.0";
pub const ROUTE_SCOPE: &str = "two-reviewed-mathematical-models-no-clinical-use";
pub const OPERATOR_ARGUMENTS: usize = 14;
pub const REQUEST: &str = "simumonde-cellml-feedforward-request-v1";
pub const CONTRAST: &str = "simumonde-cellml-feedforward-contrast-request-v1";
pub const MAX_DOCUMENT: usize = 1024;
const UNIT: &str = "dimensionless";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grid {
    pub step_ms: u32,
    pub steps: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Plan<'a> {
    pub source_profile: &'a str,
    pub target_profile: &'a str,
    pub source_grid: Grid,
    pub target_grid: Grid,
    pub handoff_ms: u32,
    pub source_observation: &'a str,
    pub target_initial: &'a str,
    pub target_observation: &'a str,
    pub unlinked_control_micros: Option<i32>,
}

fn unsigned(words: &str) -> Option<u32> {
    if words.is_empty()
        || !words.bytes().all(|b| b.is_ascii_digit())
        || (words.len() > 1 && words.starts_with('0'))
    {
        return None;
    }
    words.parse().ok()
}

fn label(words: &str) -> bool {
    (1..=36).contains(&words.len())
        && words.as_bytes()[0].is_ascii_lowercase()
        && words
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

fn grid(raw: &str) -> Option<Grid> {
    let (a, b) = raw.split_once('\t')?;
    let (step_ms, steps) = (unsigned(a)?, unsigned(b)?);
    if !(1..=series::MAX_STEP_MS).contains(&step_ms)
        || !(1..=series::MAX_STEPS).contains(&steps)
        || step_ms.checked_mul(steps)? > series::MAX_HORIZON_MS
    {
        return None;
    }
    Some(Grid { step_ms, steps })
}

fn selector(raw: &str) -> Option<&str> {
    let (id, unit) = raw.split_once('\t')?;
    (label(id) && unit == UNIT).then_some(id)
}

pub fn parse(input: &[u8]) -> Option<Plan<'_>> {
    if input.len() > MAX_DOCUMENT || !input.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(input).ok()?.strip_suffix('\n')?;
    let mut parts = body.split('\n');
    let contrast = match parts.next()? {
        REQUEST => false,
        CONTRAST => true,
        _ => return None,
    };
    let source_profile = parts.next()?.strip_prefix("source-profile-sha256\t")?;
    let target_profile = parts.next()?.strip_prefix("target-profile-sha256\t")?;
    if !digest(source_profile) || !digest(target_profile) || source_profile == target_profile {
        return None;
    }
    let source_grid = grid(parts.next()?.strip_prefix("source-grid-ms\t")?)?;
    let handoff_ms = unsigned(parts.next()?.strip_prefix("handoff-ms\t")?)?;
    let target_grid = grid(parts.next()?.strip_prefix("target-grid-ms\t")?)?;
    if handoff_ms == 0
        || handoff_ms != source_grid.step_ms * source_grid.steps
        || handoff_ms.checked_add(target_grid.step_ms * target_grid.steps)?
            > series::MAX_ABSOLUTE_MS
    {
        return None;
    }
    let source_observation = selector(parts.next()?.strip_prefix("source-observe\t")?)?;
    let target_initial = selector(parts.next()?.strip_prefix("target-initial\t")?)?;
    let target_observation = selector(parts.next()?.strip_prefix("target-observe\t")?)?;
    let unlinked_control_micros = if contrast {
        Some(series::signed_micros(
            parts.next()?.strip_prefix("unlinked-initial-micro\t")?,
        )?)
    } else {
        None
    };
    (parts.next().is_none()).then_some(Plan {
        source_profile,
        target_profile,
        source_grid,
        target_grid,
        handoff_ms,
        source_observation,
        target_initial,
        target_observation,
        unlinked_control_micros,
    })
}

pub fn source_request(plan: &Plan<'_>) -> String {
    format!(
        "{SOURCE}\nreviewed-profile-sha256\t{}\ngrid-ms\t{}\t{}\nobserve\t{}\t{UNIT}\n",
        plan.source_profile,
        plan.source_grid.step_ms,
        plan.source_grid.steps,
        plan.source_observation,
    )
}

pub fn target_request(plan: &Plan<'_>, micros: i32) -> Option<String> {
    if micros.unsigned_abs() > MAX_ABS_MICROS {
        return None;
    }
    Some(format!(
        "{TARGET}\nreviewed-profile-sha256\t{}\nsegment-start-ms\t{}\ngrid-ms\t{}\t{}\ninitial-micro\t{}\t{UNIT}\t{micros}\nobserve\t{}\t{UNIT}\n",
        plan.target_profile,
        plan.handoff_ms,
        plan.target_grid.step_ms,
        plan.target_grid.steps,
        plan.target_initial,
        plan.target_observation,
    ))
}

pub fn preflight(plan: &Plan<'_>) -> String {
    use std::fmt::Write as _;
    let mut result = format!(
        concat!(
            "simumonde-cellml-feedforward-preflight-v1\tcontract-only-no-native-model-executed\n",
            "source-profile-sha256\t{}\ntarget-profile-sha256\t{}\n",
            "source-grid-ms\t{}\t{}\nhandoff-ms\t{}\ntarget-grid-ms\t{}\t{}\n",
            "transfer\t{}\t{}\tdimensionless\tfixed-micros-both-solvers\n",
            "target-observe\t{}\tdimensionless\n",
            "scope\tone-direction-no-feedback-no-patient-treatment-or-outcomes\n"
        ),
        plan.source_profile,
        plan.target_profile,
        plan.source_grid.step_ms,
        plan.source_grid.steps,
        plan.handoff_ms,
        plan.target_grid.step_ms,
        plan.target_grid.steps,
        plan.source_observation,
        plan.target_initial,
        plan.target_observation,
    );
    if let Some(value) = plan.unlinked_control_micros {
        writeln!(
            result,
            "unlinked-control-micro\t{value}\tsame-target-and-absolute-grid"
        )
        .unwrap();
    }
    result
}

/// Both solvers must independently round into the same signed integer
/// micro-unit bin. An exact tie (or a value within 1e-5 micro-unit of
/// a tie) is refused instead of choosing a rounding side.
pub fn transfer_micros(values: [f64; 2]) -> Option<i32> {
    fn one(value: f64) -> Option<i32> {
        let scaled = value * 1_000_000.0;
        if !scaled.is_finite() || scaled.abs() > f64::from(MAX_ABS_MICROS) {
            return None;
        }
        let abs = scaled.abs();
        if (abs.fract() - 0.5).abs() <= 1e-5 {
            return None;
        }
        Some(scaled.round() as i32)
    }

    let a = one(values[0])?;
    (one(values[1])? == a).then_some(a)
}

/// Read the first and final rows of the single-channel canonical receipt
/// only after full native envelope, order and scope verification.
pub fn endpoints<'a>(
    request: &series::Request<'_>,
    wire: &'a str,
) -> Option<(&'a str, [f64; 2], [f64; 2])> {
    if request.channels.len() != 1 || !series::verify(request, wire.as_bytes()) {
        return None;
    }
    let mut lines = wire.lines();
    let bundle = lines.next()?.split('\t').nth(3)?;
    let skip = usize::from(request.start_ms != 0) + request.initial.len() + 1;
    let mut table = lines.skip(skip);
    fn row(line: &str) -> Option<[f64; 2]> {
        let mut f = line.split('\t').skip(2);
        Some([f.next()?.parse().ok()?, f.next()?.parse().ok()?])
    }
    let first = row(table.next()?)?;
    let last = row(table.nth(usize::try_from(request.steps).ok()?.checked_sub(1)?)?)?;
    Some((bundle, first, last))
}
