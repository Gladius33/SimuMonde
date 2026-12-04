//! Metadata-only inspection of a stopped, single published causal window.
use super::{StepEvent, fail, open_published};
use simumonde_core::causal_trace::{CausalTrace, TraceTime};
use std::path::Path;

pub(super) struct WindowMetadata {
    first: Option<TraceTime>,
    last: Option<TraceTime>,
    tick_ms: Option<u64>,
}

pub(super) fn validate(trace: &CausalTrace) -> Result<WindowMetadata, String> {
    let (mut first, mut last) = (None::<TraceTime>, None::<TraceTime>);
    let mut tick_ms = None;
    for event in trace
        .replay(trace.start(), trace.capabilities())
        .map_err(fail)?
    {
        StepEvent::from_causal(event)?;
        let at = event.at;
        if last.is_some_and(|prior| prior.tick.checked_add(1) != Some(at.tick)) {
            return Err("published scenario window has noncontiguous absolute ticks".into());
        }
        if event.caused_by != event.id.checked_sub(1).filter(|parent| *parent != 0) {
            return Err("published scenario window has an incompatible causal chain".into());
        }
        // A scenario clock starts at absolute tick zero; each event must be
        // exactly tick * a fixed integral quantum of 1..=1000 ms, even if
        // the retained window does not start at one.
        let nanos_per_tick = at.simulation_ns / at.tick;
        if at.simulation_ns % at.tick != 0
            || nanos_per_tick % 1_000_000 != 0
            || !(1..=1000).contains(&(nanos_per_tick / 1_000_000))
        {
            return Err("published scenario window has invalid absolute time scaling".into());
        }
        let quantum = nanos_per_tick / 1_000_000;
        if tick_ms.is_some_and(|prior| prior != quantum) {
            return Err("published scenario window changes its tick duration".into());
        }
        tick_ms = Some(quantum);
        first.get_or_insert(at);
        last = Some(at);
    }

    Ok(WindowMetadata {
        first,
        last,
        tick_ms,
    })
}

pub(super) fn inspect(path: &Path) -> Result<String, String> {
    let trace = open_published(path)?;
    let WindowMetadata {
        first,
        last,
        tick_ms,
    } = validate(&trace)?;
    // Coverage describes only observed retained events, not their provenance,
    // a complete command history, or any larger simulation world.
    let coverage = match first {
        None => "empty",
        Some(at) if at.tick == 1 => "starts-at-tick-one",
        Some(_) => "retained-suffix",
    };
    let number = |value: Option<u64>| value.map_or_else(|| "null".into(), |n| n.to_string());
    Ok(format!(
        concat!(
            r#"{{"scope":"scenario-causal-window-v1","stream":{},"events":{},"coverage":"{}","#,
            r#""first_tick":{},"last_tick":{},"first_elapsed_ns":{},"last_elapsed_ns":{},"tick_ms":{}}}"#,
        ),
        trace.start().stream,
        trace.tail().through,
        coverage,
        number(first.map(|t| t.tick)),
        number(last.map(|t| t.tick)),
        number(first.map(|t| t.simulation_ns)),
        number(last.map(|t| t.simulation_ns)),
        number(tick_ms),
    ))
}
