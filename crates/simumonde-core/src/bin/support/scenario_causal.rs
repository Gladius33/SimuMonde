use super::{COMMAND, MAX_OPS, Operation, REGISTERS, Scenario, fail, plan_index};
use simumonde_core::{
    causal_trace::{Capability, CausalEvent, CausalTrace, EventInput, TraceCursor, TraceTime},
    command_checkpoint::{self, CommandSession},
};
use std::path::Path;

#[path = "scenario_causal_window_meta.rs"]
mod window_meta;

pub(super) fn inspect(path: &Path) -> Result<String, String> {
    window_meta::inspect(path)
}

const PRODUCER: u32 = 1;
const PAYLOAD_VERSION: u8 = 1;
const PAYLOAD_SIZE: usize = 15;

pub(super) struct StepEvent {
    pub tick: u64,
    pub index: u8,
    pub op: Operation,
    pub register: u8,
    pub value: i64,
    pub rng_state: u32,
}

impl StepEvent {
    pub fn json(&self) -> String {
        format!(
            r#"{{"tick":{},"instruction":{},"op":"{}","register":{},"value":"{}","rng_state":{}}}"#,
            self.tick,
            self.index,
            self.op.name(),
            self.register,
            self.value,
            self.rng_state
        )
    }

    pub(super) fn parse(json: &str) -> Result<Self, String> {
        let invalid = "invalid scenario receipt event";
        let rest = json.strip_prefix(r#"{"tick":"#).ok_or(invalid)?;
        let (tick, rest) = rest.split_once(r#","instruction":"#).ok_or(invalid)?;
        let (index, rest) = rest.split_once(r#","op":""#).ok_or(invalid)?;
        let (op, rest) = rest.split_once(r#"","register":"#).ok_or(invalid)?;
        let (register, rest) = rest.split_once(r#","value":""#).ok_or(invalid)?;
        let (value, rest) = rest.split_once(r#"","rng_state":"#).ok_or(invalid)?;
        let event = Self {
            tick: tick.parse().map_err(fail)?,
            index: index.parse().map_err(fail)?,
            op: Operation::from_name(op).ok_or(invalid)?,
            register: register.parse().map_err(fail)?,
            value: value.parse().map_err(fail)?,
            rng_state: rest
                .strip_suffix('}')
                .ok_or(invalid)?
                .parse()
                .map_err(fail)?,
        };
        // Accept precisely the canonical records emitted by this CLI, also
        // covering existing V1 receipts without modifying their JSON or format.
        if event.json() != json || !event.valid() {
            return Err(invalid.into());
        }
        Ok(event)
    }

    fn valid(&self) -> bool {
        self.tick > 0
            && self.rng_state > 0
            && usize::from(self.register) < REGISTERS
            && usize::from(self.index) < MAX_OPS
    }

    fn wire(&self) -> [u8; PAYLOAD_SIZE] {
        let mut bytes = [0; PAYLOAD_SIZE];
        bytes[..3].copy_from_slice(&[PAYLOAD_VERSION, self.index, self.register]);
        bytes[3..11].copy_from_slice(&self.value.to_le_bytes());
        bytes[11..].copy_from_slice(&self.rng_state.to_le_bytes());
        bytes
    }

    fn from_causal(row: &CausalEvent) -> Result<Self, String> {
        let invalid = "incompatible scenario event payload";
        let [version, index, register, tail @ ..] =
            <[u8; PAYLOAD_SIZE]>::try_from(row.payload.as_slice()).map_err(|_| invalid)?;
        if version != PAYLOAD_VERSION || row.subject != u64::from(register) + 1 {
            return Err(invalid.into());
        }
        let event = Self {
            tick: row.at.tick,
            index,
            op: u8::try_from(row.capability.kind)
                .ok()
                .and_then(Operation::from_code)
                .ok_or(invalid)?,
            register,
            value: i64::from_le_bytes(tail[..8].try_into().map_err(|_| invalid)?),
            rng_state: u32::from_le_bytes(tail[8..].try_into().map_err(|_| invalid)?),
        };
        if !event.valid() {
            return Err(invalid.into());
        }
        Ok(event)
    }
}

fn capabilities() -> Vec<Capability> {
    (1..=5)
        .map(|kind| Capability {
            producer: PRODUCER,
            kind,
        })
        .collect()
}

fn build(checkpoint: &Path, stream: u64) -> Result<CausalTrace, String> {
    // A trace binds to one stopped, published V2 scenario, not an orphan
    // stage or a separately reopened source. Validate the entire retained
    // command chain before projecting events. A full bounded window can
    // omit earlier receipts: this binds the retained suffix, not ancestry.
    let (_, source) = command_checkpoint::read_published_v2(checkpoint).map_err(fail)?;
    super::validate_fork_source(&source)?;
    let scenario = Scenario::decode(&source.state)?;
    let mut trace = CausalTrace::new(stream, capabilities()).map_err(fail)?;
    let mut previous_tick: Option<u64> = None;
    for receipt in source.receipts.snapshot() {
        if !receipt.digest.starts_with(COMMAND) {
            return Err("invalid scenario receipt".into());
        }
        let result = std::str::from_utf8(&receipt.response).map_err(fail)?;
        let events = result
            .rsplit_once(r#","events":["#)
            .and_then(|(_, tail)| tail.strip_suffix("]}"))
            .ok_or("invalid scenario receipt trace")?;
        if events.is_empty() {
            continue;
        }
        if events.ends_with(',') {
            return Err("invalid scenario receipt trace".into());
        }
        let records = events.split_inclusive("},");
        for (index, raw) in records.enumerate() {
            if index >= 4 {
                return Err("scenario receipt exceeds scheduler batch limit".into());
            }
            let event = StepEvent::parse(raw.strip_suffix(',').unwrap_or(raw))?;
            if previous_tick.is_some_and(|prior| prior.checked_add(1) != Some(event.tick))
                || event.tick > scenario.counters.ticks
                || usize::from(event.index) != plan_index(event.tick - 1, scenario.plan.len())
            {
                return Err("scenario history is inconsistent".into());
            }
            let instruction = scenario.plan[usize::from(event.index)];
            if instruction.op.code() != event.op.code() || instruction.reg != event.register {
                return Err("scenario history differs from the step plan".into());
            }
            let simulation_ns = event
                .tick
                .checked_mul(u64::from(scenario.tick_ms) * 1_000_000)
                .ok_or("simulation nanoseconds exceed causal trace range")?;
            let parent = trace.tail().through;
            trace
                .producer(PRODUCER)
                .map_err(fail)?
                .append(
                    TraceTime {
                        tick: event.tick,
                        simulation_ns,
                    },
                    &[EventInput {
                        kind: u16::from(event.op.code()),
                        subject: u64::from(event.register) + 1,
                        caused_by: (parent != 0).then_some(parent),
                        payload: &event.wire(),
                    }],
                )
                .map_err(fail)?;
            previous_tick = Some(event.tick);
        }
    }
    if previous_tick.is_some_and(|tick| tick != scenario.counters.ticks) {
        return Err("scenario history does not reach the current tick".into());
    }
    Ok(trace)
}

fn open(path: &Path) -> Result<CausalTrace, String> {
    let trace = CausalTrace::open_file(path).map_err(fail)?;
    if trace.capabilities() != capabilities() {
        return Err("incompatible scenario capability contract".into());
    }
    Ok(trace)
}

pub(super) fn export(source: &Path, target: &Path, stream: u64) -> Result<String, String> {
    let trace = build(source, stream)?;
    CommandSession::create(target, trace.encode_v1()).map_err(fail)?;
    Ok(format!(
        r#"{{"stream":{stream},"events":{}}}"#,
        trace.tail().through
    ))
}

pub(super) fn replay(path: &Path, filter: Option<Operation>) -> Result<String, String> {
    let trace = open(path)?;
    let subscriptions = filter.map_or_else(capabilities, |op| {
        vec![Capability {
            producer: PRODUCER,
            kind: u16::from(op.code()),
        }]
    });
    let events = trace
        .replay(trace.start(), &subscriptions)
        .map_err(fail)?
        .map(|row| StepEvent::from_causal(row).map(|event| event.json()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!("[{}]", events.join(",")))
}

pub(super) fn verify(source: &Path, path: &Path) -> Result<String, String> {
    let trace = open(path)?;
    let stream = trace.start().stream;
    if trace != build(source, stream)? {
        return Err("causal trace differs from authoritative scenario history".into());
    }
    Ok(format!(
        r#"{{"verified":true,"stream":{stream},"events":{}}}"#,
        trace.tail().through
    ))
}

fn open_published(path: &Path) -> Result<CausalTrace, String> {
    let (_, record) = command_checkpoint::read_published_v2(path).map_err(fail)?;
    if !record.receipts.is_empty() {
        return Err("published trace cannot contain command receipts".into());
    }
    let trace = CausalTrace::decode_v1(&record.state).map_err(fail)?;
    if trace.capabilities() != capabilities() {
        return Err("incompatible scenario capability contract".into());
    }
    Ok(trace)
}

/// Compare two stopped, published exports without treating either as truth.
pub(super) fn compare(left: &Path, right: &Path) -> Result<String, String> {
    fn reason(
        left: &CausalEvent,
        a: &StepEvent,
        right: &CausalEvent,
        b: &StepEvent,
    ) -> Option<&'static str> {
        [
            (left.at.tick != right.at.tick, "tick"),
            (
                left.at.simulation_ns != right.at.simulation_ns,
                "simulation-time",
            ),
            (left.caused_by != right.caused_by, "causal-parent"),
            (a.op != b.op, "operation"),
            (a.index != b.index, "plan-index"),
            (a.register != b.register, "register"),
            (a.value != b.value, "value"),
            (a.rng_state != b.rng_state, "rng-state"),
        ]
        .into_iter()
        .find_map(|(different, label)| different.then_some(label))
    }

    let left = open_published(left).map_err(|e| format!("left trace: {e}"))?;
    let right = open_published(right).map_err(|e| format!("right trace: {e}"))?;
    let allowed = capabilities();
    let mut a = left.replay(left.start(), &allowed).map_err(fail)?;
    let mut b = right.replay(right.start(), &allowed).map_err(fail)?;
    let mut first = None;
    for ordinal in 1..=left.tail().through.max(right.tail().through) {
        let le = a.next();
        let re = b.next();
        // Validate both entire typed traces before returning a report, even
        // after divergence or when the other trace has no further events.
        let av = le
            .map(StepEvent::from_causal)
            .transpose()
            .map_err(|e| format!("left trace event {ordinal}: {e}"))?;
        let bv = re
            .map(StepEvent::from_causal)
            .transpose()
            .map_err(|e| format!("right trace event {ordinal}: {e}"))?;
        let changed = match (le, av, re, bv) {
            (Some(l), Some(x), Some(r), Some(y)) => reason(l, &x, r, &y),
            (None, None, Some(_), Some(_)) => Some("left-ended"),
            (Some(_), Some(_), None, None) => Some("right-ended"),
            _ => return Err("invalid scenario trace position".into()),
        };
        if let (None, Some(field)) = (first, changed) {
            first = Some((ordinal, field));
        }
    }

    let difference = first.map_or_else(
        || "null".to_owned(),
        |(ordinal, field)| format!(r#"{{"ordinal":{ordinal},"field":"{field}"}}"#),
    );
    let matching_prefix = first.map_or(left.tail().through, |(ordinal, _)| ordinal - 1);
    Ok(format!(
        concat!(
            r#"{{"scope":"neutral-published-causal-comparison-v1","same_stream":{},"same_events":{},"#,
            r#""left_events":{},"right_events":{},"matching_prefix":{},"first_difference":{}}}"#,
        ),
        left.start().stream == right.start().stream,
        first.is_none(),
        left.tail().through,
        right.tail().through,
        matching_prefix,
        difference
    ))
}

pub(super) fn resume(
    previous: &Path,
    current: &Path,
    after: u64,
    filter: Option<Operation>,
) -> Result<String, String> {
    let previous = open_published(previous).map_err(|e| format!("previous trace: {e}"))?;
    let current = open_published(current).map_err(|e| format!("new trace: {e}"))?;
    resume_open_prefix(
        previous,
        current,
        after,
        filter,
        "neutral-verified-causal-resume-v1",
    )
}

/// Rebuild the current side from one authoritative committed checkpoint.
/// Only a trace with the entire prefix from tick 1 can authorize this mode.
pub(super) fn resume_checkpoint_prefix(
    source: &Path,
    previous: &Path,
    through: u64,
    filter: Option<Operation>,
) -> Result<String, String> {
    let previous = open_published(previous).map_err(|e| format!("previous trace: {e}"))?;
    let current = build(source, previous.start().stream)?;
    require_complete_history(&previous)?;
    require_complete_history(&current)?;
    if through == 0 {
        return Err("a nonempty consumed prefix is required".into());
    }
    resume_open_prefix(
        previous,
        current,
        through,
        filter,
        "neutral-checkpoint-causal-prefix-v1",
    )
}

fn require_complete_history(trace: &CausalTrace) -> Result<(), String> {
    let all = capabilities();
    let mut events = trace.replay(trace.start(), &all).map_err(fail)?;
    if trace.tail().through == 0 {
        return Err("a nonempty consumed prefix is required".into());
    }
    for tick in 1..=trace.tail().through {
        if events.next().map(|event| event.at.tick) != Some(tick) {
            return Err("causal history does not contain a complete prefix from tick 1".into());
        }
    }
    Ok(())
}

/// Verify from two independently opened, stopped native checkpoints. The
/// consumption cursor is the entire older event history, never a caller-
/// selected subset that could redeliver already consumed observations.
pub(super) fn resume_paired_checkpoints(
    older: &Path,
    newer: &Path,
    stream: u64,
    consumed: u64,
    filter: Option<Operation>,
) -> Result<String, String> {
    let previous = build(older, stream).map_err(|e| format!("older checkpoint: {e}"))?;
    require_complete_history(&previous)?;
    if consumed != previous.tail().through {
        return Err("consumed tick must match the complete older checkpoint".into());
    }
    let current = build(newer, stream).map_err(|e| format!("newer checkpoint: {e}"))?;
    require_complete_history(&current)?;
    resume_open_prefix(
        previous,
        current,
        consumed,
        filter,
        "neutral-paired-checkpoint-causal-v1",
    )
}

fn resume_open_prefix(
    previous: CausalTrace,
    current: CausalTrace,
    after: u64,
    filter: Option<Operation>,
    scope: &str,
) -> Result<String, String> {
    let all = capabilities();
    for (name, trace) in [("previous", &previous), ("new", &current)] {
        for event in trace.replay(trace.start(), &all).map_err(fail)? {
            StepEvent::from_causal(event)
                .map_err(|e| format!("{name} trace event {}: {e}", event.id))?;
        }
    }
    let subscriptions = filter.map_or(all, |op| {
        vec![Capability {
            producer: PRODUCER,
            kind: u16::from(op.code()),
        }]
    });
    let cursor = simumonde_core::causal_trace::TraceCursor {
        stream: previous.start().stream,
        through: after,
    };
    let rows = current
        .replay_verified(&previous, cursor, &subscriptions)
        .map_err(fail)?
        .map(|event| StepEvent::from_causal(event).map(|event| event.json()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!(
        concat!(
            r#"{{"scope":"{}","stream":{},"#,
            r#""verified_prefix":{after},"through":{},"delivered":{},"events":[{}]}}"#,
        ),
        scope,
        cursor.stream,
        current.tail().through,
        rows.len(),
        rows.join(","),
        after = after
    ))
}

pub(super) fn page(
    pinned: &Path,
    current: &Path,
    after: u64,
    horizon: u64,
    budget: usize,
    filter: Option<Operation>,
) -> Result<String, String> {
    let pinned = open_published(pinned).map_err(|e| format!("pinned trace: {e}"))?;
    let current = open_published(current).map_err(|e| format!("current trace: {e}"))?;
    let stream = pinned.start().stream;
    let all = capabilities();
    for row in pinned
        .replay(pinned.start(), &all)
        .map_err(fail)?
        .take_while(|row| row.id <= horizon)
    {
        StepEvent::from_causal(row)?;
    }
    let subscriptions = filter.map_or(all, |op| {
        vec![Capability {
            producer: PRODUCER,
            kind: u16::from(op.code()),
        }]
    });
    let (page, rows) = current
        .replay_verified_page(
            &pinned,
            TraceCursor {
                stream,
                through: after,
            },
            TraceCursor {
                stream,
                through: horizon,
            },
            budget,
            &subscriptions,
        )
        .map_err(fail)?;
    let rows = rows
        .map(|row| StepEvent::from_causal(row).map(|event| event.json()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!(
        concat!(
            r#"{{"scope":"neutral-pinned-causal-page-v1","stream":{},"after":{},"next":{},"#,
            r#""horizon":{},"complete":{},"delivered":{},"events":[{}]}}"#
        ),
        stream,
        after,
        page.next.through,
        horizon,
        page.is_complete(),
        rows.len(),
        rows.join(",")
    ))
}

fn retained_window(trace: &CausalTrace, first: u64) -> Result<(CausalTrace, u64), String> {
    let allowed = capabilities();
    let mut result = CausalTrace::new(trace.start().stream, allowed.clone()).map_err(fail)?;
    let mut last = None;
    for event in trace.replay(trace.start(), &allowed).map_err(fail)? {
        if event.at.tick < first {
            continue;
        }
        if last.is_none() && event.at.tick != first {
            return Err("requested first tick is before retained scenario history".into());
        }
        let parent = result.tail().through;
        result
            .producer(PRODUCER)
            .map_err(fail)?
            .append(
                event.at,
                &[EventInput {
                    kind: event.capability.kind,
                    subject: event.subject,
                    caused_by: (parent != 0).then_some(parent),
                    payload: &event.payload,
                }],
            )
            .map_err(fail)?;
        last = Some(event.at.tick);
    }
    let last = last.ok_or("requested first tick is after retained history or history is empty")?;
    Ok((result, last))
}

pub(super) fn export_window(
    source: &Path,
    destination: &Path,
    stream: u64,
    first: u64,
) -> Result<String, String> {
    // build validates the whole committed scenario, including retained
    // history before the first event requested in the exported suffix.
    let complete = build(source, stream)?;
    let (window, last) = retained_window(&complete, first)?;
    CommandSession::create(destination, window.encode_v1()).map_err(fail)?;
    Ok(window_range(&window, first, last))
}

pub(super) fn verify_window(source: &Path, path: &Path) -> Result<String, String> {
    let actual = open_published(path)?;
    let allowed = capabilities();
    let first = actual
        .replay(actual.start(), &allowed)
        .map_err(fail)?
        .next()
        .ok_or("published suffix window cannot be empty")?
        .at
        .tick;
    let complete = build(source, actual.start().stream)?;
    let (expected, last) = retained_window(&complete, first)?;
    if actual != expected {
        return Err("causal suffix differs from the verified retained scenario history".into());
    }
    Ok(window_range(&actual, first, last))
}

fn window_range(window: &CausalTrace, first: u64, last: u64) -> String {
    format!(
        r#"{{"scope":"neutral-published-causal-suffix-v1","stream":{},"first_tick":{first},"last_tick":{last},"events":{}}}"#,
        window.start().stream,
        window.tail().through,
    )
}

pub(super) fn resume_window(
    previous: &Path,
    current: &Path,
    through: u64,
    filter: Option<Operation>,
) -> Result<String, String> {
    let previous = open_published(previous).map_err(|e| format!("previous trace: {e}"))?;
    let current = open_published(current).map_err(|e| format!("new trace: {e}"))?;
    resume_open_window(&previous, &current, through, filter, false)
}

pub(super) fn resume_checkpoint_window(
    checkpoint: &Path,
    previous: &Path,
    through: u64,
    first: u64,
    filter: Option<Operation>,
) -> Result<String, String> {
    if first > through {
        return Err("consumed tick must be retained by the new window".into());
    }
    let previous = open_published(previous).map_err(|e| format!("previous trace: {e}"))?;
    // One read of the committed checkpoint authorizes the new suffix for
    // this observation. No intermediate trace is written or reopened.
    let complete = build(checkpoint, previous.start().stream)?;
    let (current, _) = retained_window(&complete, first)?;
    resume_open_window(&previous, &current, through, filter, true)
}

fn resume_open_window(
    previous: &CausalTrace,
    current: &CausalTrace,
    through: u64,
    filter: Option<Operation>,
    from_checkpoint: bool,
) -> Result<String, String> {
    let allowed = capabilities();
    // Validate typed events and the scenario's exact whole-ms timing scale
    // everywhere, even before overlap and outside the subscription.
    window_meta::validate(previous).map_err(|e| format!("previous trace: {e}"))?;
    window_meta::validate(current).map_err(|e| format!("new trace: {e}"))?;
    let last = current
        .replay(current.start(), &allowed)
        .map_err(fail)?
        .last()
        .ok_or("new causal window is empty")?
        .at
        .tick;
    let subscriptions = filter.map_or(allowed, |op| {
        vec![Capability {
            producer: PRODUCER,
            kind: u16::from(op.code()),
        }]
    });
    let (overlap, rows) = current
        .replay_verified_window(previous, through, &subscriptions)
        .map_err(fail)?;
    let rows = rows
        .map(|row| StepEvent::from_causal(row).map(|event| event.json()))
        .collect::<Result<Vec<_>, _>>()?;
    let scope = if from_checkpoint {
        "neutral-checkpoint-causal-window-resume-v1"
    } else {
        "neutral-verified-causal-window-resume-v1"
    };
    Ok(format!(
        concat!(
            r#"{{"scope":"{scope}","stream":{},"#,
            r#""verified_overlap_first_tick":{},"verified_overlap_through_tick":{},"#,
            r#""new_tail_tick":{last},"delivered":{},"events":[{}]}}"#,
        ),
        current.start().stream,
        overlap.first_tick,
        overlap.through_tick,
        rows.len(),
        rows.join(","),
        last = last,
        scope = scope
    ))
}
