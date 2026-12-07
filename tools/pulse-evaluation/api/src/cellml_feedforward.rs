//! Explicit, one-way transfer between two reviewed mathematical CellML models.
//! No simultaneous solve, fallback, biology/clinical semantics or hidden state.

use crate::cellml_reviewed_series::{
    self as series, MAX_ABS_MICROS, SCHEMA as SOURCE, SEGMENT_SCHEMA as TARGET, digest,
};

pub const REQUEST: &str = "simumonde-cellml-feedforward-request-v1";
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
    if parts.next()? != REQUEST {
        return None;
    }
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
    (parts.next().is_none()).then_some(Plan {
        source_profile,
        target_profile,
        source_grid,
        target_grid,
        handoff_ms,
        source_observation,
        target_initial,
        target_observation,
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
    format!(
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
    )
}
