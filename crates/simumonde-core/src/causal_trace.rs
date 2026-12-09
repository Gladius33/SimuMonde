//! Bounded, renderer- and domain-independent native causal traces.
//!
//! A capability is an explicit producer/kind contract, not authentication.
//! The trace stores observations of already applied decisions; it does not
//! itself replay side effects or replace a command receipt store.
use crate::{command_checkpoint, command_receipts::CommandReceipts};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMCAUSE1";
const HEADER_BYTES: usize = MAGIC.len() + 8 + 2 + 4;
const CAPABILITY_BYTES: usize = 4 + 2;
const EVENT_BYTES: usize = 8 * 5 + 4 + 2 + 2;
pub const CAPABILITY_LIMIT: usize = 64;
pub const EVENT_LIMIT: usize = 4_096;
pub const PAYLOAD_LIMIT: usize = 128;
const MAX_FRAME: usize = HEADER_BYTES
    + CAPABILITY_LIMIT * CAPABILITY_BYTES
    + EVENT_LIMIT * (EVENT_BYTES + PAYLOAD_LIMIT);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Capability {
    pub producer: u32,
    pub kind: u16,
}

/// Integral clock coordinates: no rounding during encode/replay.
/// The hosting simulation supplies the tick and simulated time in nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceTime {
    pub tick: u64,
    pub simulation_ns: u64,
}

/// Stream-local positive event IDs are consecutive, starting at one.
/// IDs of subjects are supplied by producers and must also be positive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CausalEvent {
    pub id: u64,
    pub at: TraceTime,
    pub capability: Capability,
    pub subject: u64,
    pub caused_by: Option<u64>,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
pub struct EventInput<'a> {
    pub kind: u16,
    pub subject: u64,
    pub caused_by: Option<u64>,
    pub payload: &'a [u8],
}

/// The last fully consumed event position, in one named stream.
/// Persisting a consumer's own state and watermark is outside this API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceCursor {
    pub stream: u64,
    pub through: u64,
}

/// A page's unfiltered frontier. Advance only after persisting delivered effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TracePage {
    pub next: TraceCursor,
    pub horizon: TraceCursor,
}

impl TracePage {
    pub fn is_complete(self) -> bool {
        self.next == self.horizon
    }
}

#[derive(Debug)]
pub enum TraceError {
    UnsupportedVersion,
    Frame,
    Capacity,
    Capability,
    TimeOrder,
    Causality,
    Cursor,
    UnexpectedReceipts,
    Storage(command_checkpoint::CheckpointError),
}

impl From<command_checkpoint::CheckpointError> for TraceError {
    fn from(error: command_checkpoint::CheckpointError) -> Self {
        Self::Storage(error)
    }
}

/// A resumption is meaningful only on the same stream and consumed prefix.
#[derive(Debug)]
pub enum TraceResumeError {
    DifferentStreamOrContract,
    PrefixChanged,
    Replay(TraceError),
}

/// The shared consumed interval actually verified, in absolute ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraceWindowOverlap {
    pub first_tick: u64,
    pub through_tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceWindowResumeError {
    DifferentStreamOrContract,
    InvalidPreviousSegment,
    InvalidCurrentSegment,
    CursorOutsideOverlap,
    OverlapChanged,
    InvalidSubscriptions,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CausalTrace {
    stream: u64,
    capabilities: Vec<Capability>,
    events: Vec<CausalEvent>,
}

/// Binds append operations to a single producer. Producers use independent
/// handles and cannot accidentally emit another producer's permitted kind.
pub struct TraceProducer<'a> {
    trace: &'a mut CausalTrace,
    producer: u32,
}

impl CausalTrace {
    pub fn new(stream: u64, mut capabilities: Vec<Capability>) -> Result<Self, TraceError> {
        if stream == 0 {
            return Err(TraceError::Frame);
        }
        if capabilities.len() > CAPABILITY_LIMIT {
            return Err(TraceError::Capacity);
        }
        capabilities.sort_unstable();
        check_capabilities(&capabilities)?;
        Ok(Self {
            stream,
            capabilities,
            events: Vec::new(),
        })
    }

    pub fn capabilities(&self) -> &[Capability] {
        &self.capabilities
    }

    pub fn start(&self) -> TraceCursor {
        TraceCursor {
            stream: self.stream,
            through: 0,
        }
    }

    pub fn tail(&self) -> TraceCursor {
        TraceCursor {
            stream: self.stream,
            through: self.events.len() as u64,
        }
    }

    pub fn producer(&mut self, producer: u32) -> Result<TraceProducer<'_>, TraceError> {
        if !self.capabilities.iter().any(|c| c.producer == producer) {
            return Err(TraceError::Capability);
        }
        Ok(TraceProducer {
            trace: self,
            producer,
        })
    }

    /// Replay authorized observation classes after a cursor, in event-ID
    /// order. A filtered consumer may see a reference to a prior event it
    /// didn't subscribe to. Take the new tail only after successful replay.
    pub fn replay<'a>(
        &'a self,
        after: TraceCursor,
        subscriptions: &'a [Capability],
    ) -> Result<impl Iterator<Item = &'a CausalEvent> + 'a, TraceError> {
        if after.stream != self.stream || after.through > self.events.len() as u64 {
            return Err(TraceError::Cursor);
        }
        self.check_subscriptions(subscriptions)?;
        Ok(self.events[after.through as usize..]
            .iter()
            .filter(move |e| subscriptions.contains(&e.capability)))
    }

    /// Scan at most `budget` raw events up to a caller-pinned horizon.
    /// Filtered-out events advance the cursor as well, so an empty page can
    /// be incomplete. No events after the horizon can appear.
    pub fn replay_page<'a>(
        &'a self,
        after: TraceCursor,
        horizon: TraceCursor,
        budget: usize,
        subscriptions: &'a [Capability],
    ) -> Result<(TracePage, impl Iterator<Item = &'a CausalEvent> + 'a), TraceError> {
        if after.stream != self.stream
            || horizon.stream != self.stream
            || after.through > horizon.through
            || horizon.through > self.tail().through
        {
            return Err(TraceError::Cursor);
        }
        if !(1..=EVENT_LIMIT).contains(&budget) {
            return Err(TraceError::Capacity);
        }
        self.check_subscriptions(subscriptions)?;
        let through = horizon.through.min(after.through + budget as u64);
        Ok((
            TracePage {
                next: TraceCursor {
                    stream: self.stream,
                    through,
                },
                horizon,
            },
            self.events[after.through as usize..through as usize]
                .iter()
                .filter(move |event| subscriptions.contains(&event.capability)),
        ))
    }

    fn check_subscriptions(&self, subscriptions: &[Capability]) -> Result<(), TraceError> {
        if subscriptions.len() > CAPABILITY_LIMIT || subscriptions.is_empty() {
            return Err(TraceError::Capability);
        }
        for (i, cap) in subscriptions.iter().enumerate() {
            if self.capabilities.binary_search(cap).is_err() || subscriptions[..i].contains(cap) {
                return Err(TraceError::Capability);
            }
        }
        Ok(())
    }

    /// Scan a page from an exact pinned history even after append or reopen.
    /// Verify the entire pinned interval, including filtered and unread rows.
    /// An appended suffix may differ; prefix comparison is not authentication.
    pub fn replay_verified_page<'a>(
        &'a self,
        pinned: &Self,
        after: TraceCursor,
        horizon: TraceCursor,
        budget: usize,
        subscriptions: &'a [Capability],
    ) -> Result<(TracePage, impl Iterator<Item = &'a CausalEvent> + 'a), TraceResumeError> {
        if pinned.stream != self.stream || pinned.capabilities != self.capabilities {
            return Err(TraceResumeError::DifferentStreamOrContract);
        }
        let page = self
            .replay_page(after, horizon, budget, subscriptions)
            .map_err(TraceResumeError::Replay)?;
        let end = horizon.through as usize;
        let reference = pinned
            .events
            .get(..end)
            .ok_or(TraceResumeError::Replay(TraceError::Cursor))?;
        if self.events[..end] != *reference {
            return Err(TraceResumeError::PrefixChanged);
        }
        Ok(page)
    }

    /// Replay after a cursor only if both traces contain the same complete
    /// consumed prefix in the same stream and capabilities. An unconsumed
    /// suffix may differ. The trusted previous trace is supplied by the
    /// caller; this is neither provenance verification nor cursor storage.
    pub fn replay_verified<'a>(
        &'a self,
        previous: &Self,
        after: TraceCursor,
        subscriptions: &'a [Capability],
    ) -> Result<impl Iterator<Item = &'a CausalEvent> + 'a, TraceResumeError> {
        if previous.stream != self.stream || previous.capabilities != self.capabilities {
            return Err(TraceResumeError::DifferentStreamOrContract);
        }
        let count = usize::try_from(after.through)
            .map_err(|_| TraceResumeError::Replay(TraceError::Cursor))?;
        if after.stream != self.stream || count > previous.events.len() || count > self.events.len()
        {
            return Err(TraceResumeError::Replay(TraceError::Cursor));
        }
        if previous.events[..count] != self.events[..count] {
            return Err(TraceResumeError::PrefixChanged);
        }
        self.replay(after, subscriptions)
            .map_err(TraceResumeError::Replay)
    }

    /// Resume across two independently rebased linear, one-event-per-tick
    /// windows at an absolute tick already consumed in both snapshots.
    ///
    /// Both whole windows must have consecutive positive ticks, increasing
    /// simulated time and canonical local parent chains. Compare all shared
    /// consumed observations regardless of filter. Returned IDs and parents
    /// are local to the current window; neither earlier lineage, authenticity
    /// nor persistence of a consumer's cursor is established.
    pub fn replay_verified_window<'a>(
        &'a self,
        previous: &Self,
        through_tick: u64,
        subscriptions: &'a [Capability],
    ) -> Result<
        (
            TraceWindowOverlap,
            impl Iterator<Item = &'a CausalEvent> + 'a,
        ),
        TraceWindowResumeError,
    > {
        use TraceWindowResumeError as Failure;

        if previous.stream != self.stream || previous.capabilities != self.capabilities {
            return Err(Failure::DifferentStreamOrContract);
        }
        let (old_first, old_last) =
            linear_window(&previous.events).ok_or(Failure::InvalidPreviousSegment)?;
        let (new_first, new_last) =
            linear_window(&self.events).ok_or(Failure::InvalidCurrentSegment)?;
        let first_tick = old_first.max(new_first);
        if !(first_tick..=old_last.min(new_last)).contains(&through_tick) {
            return Err(Failure::CursorOutsideOverlap);
        }
        if subscriptions.len() > CAPABILITY_LIMIT
            || subscriptions.is_empty()
            || subscriptions.windows(2).any(|pair| pair[0] >= pair[1])
            || subscriptions
                .iter()
                .any(|cap| self.capabilities.binary_search(cap).is_err())
        {
            return Err(Failure::InvalidSubscriptions);
        }
        // Each difference is bounded by the validated contiguous window's
        // length (EVENT_LIMIT); no arithmetic on through_tick + 1 is needed.
        let old_overlap = &previous.events
            [(first_tick - old_first) as usize..=(through_tick - old_first) as usize];
        let last_consumed = (through_tick - new_first) as usize;
        let new_overlap = &self.events[(first_tick - new_first) as usize..=last_consumed];
        if old_overlap.iter().zip(new_overlap).any(|(old, new)| {
            old.at != new.at
                || old.capability != new.capability
                || old.subject != new.subject
                || old.payload != new.payload
        }) {
            return Err(Failure::OverlapChanged);
        }
        Ok((
            TraceWindowOverlap {
                first_tick,
                through_tick,
            },
            self.events[last_consumed + 1..]
                .iter()
                .filter(move |event| subscriptions.binary_search(&event.capability).is_ok()),
        ))
    }

    /// Wire V1: little-endian magic/stream/counts, ordered capability rows,
    /// then event rows with explicit bounded payload lengths. No trailing
    /// padding or unknown classes are accepted by the decoder.
    pub fn encode_v1(&self) -> Vec<u8> {
        let size = HEADER_BYTES
            + self.capabilities.len() * CAPABILITY_BYTES
            + self
                .events
                .iter()
                .map(|event| EVENT_BYTES + event.payload.len())
                .sum::<usize>();
        let mut bytes = Vec::with_capacity(size);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&self.stream.to_le_bytes());
        bytes.extend_from_slice(&(self.capabilities.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&(self.events.len() as u32).to_le_bytes());
        for cap in &self.capabilities {
            put_capability(&mut bytes, *cap);
        }
        for event in &self.events {
            for number in [
                event.id,
                event.at.tick,
                event.at.simulation_ns,
                event.subject,
                event.caused_by.unwrap_or(0),
            ] {
                bytes.extend_from_slice(&number.to_le_bytes());
            }
            put_capability(&mut bytes, event.capability);
            bytes.extend_from_slice(&(event.payload.len() as u16).to_le_bytes());
            bytes.extend_from_slice(&event.payload);
        }
        bytes
    }

    pub fn decode_v1(bytes: &[u8]) -> Result<Self, TraceError> {
        if bytes.len() > MAX_FRAME {
            return Err(TraceError::Capacity);
        }
        let mut rest = bytes
            .strip_prefix(MAGIC)
            .ok_or(TraceError::UnsupportedVersion)?;
        let stream = u64::from_le_bytes(read(&mut rest)?);
        if stream == 0 {
            return Err(TraceError::Frame);
        }
        let cap_count = usize::from(u16::from_le_bytes(read(&mut rest)?));
        let event_count = usize::try_from(u32::from_le_bytes(read(&mut rest)?))
            .map_err(|_| TraceError::Capacity)?;
        if cap_count > CAPABILITY_LIMIT || event_count > EVENT_LIMIT {
            return Err(TraceError::Capacity);
        }
        if rest.len() < cap_count * CAPABILITY_BYTES + event_count * EVENT_BYTES {
            return Err(TraceError::Frame);
        }
        let mut capabilities = Vec::with_capacity(cap_count);
        for _ in 0..cap_count {
            capabilities.push(get_capability(&mut rest)?);
        }
        check_capabilities(&capabilities)?;
        let mut events = Vec::with_capacity(event_count);
        let mut previous = None;
        for ordinal in 1..=event_count {
            let id = u64::from_le_bytes(read(&mut rest)?);
            let at = TraceTime {
                tick: u64::from_le_bytes(read(&mut rest)?),
                simulation_ns: u64::from_le_bytes(read(&mut rest)?),
            };
            let subject = u64::from_le_bytes(read(&mut rest)?);
            let parent = u64::from_le_bytes(read(&mut rest)?);
            let capability = get_capability(&mut rest)?;
            let length = usize::from(u16::from_le_bytes(read(&mut rest)?));
            if length > PAYLOAD_LIMIT {
                return Err(TraceError::Capacity);
            }
            let (body, remaining) = rest.split_at_checked(length).ok_or(TraceError::Frame)?;
            rest = remaining;
            if id != ordinal as u64 {
                return Err(TraceError::Frame);
            }
            let caused_by = (parent != 0).then_some(parent);
            check_event(id, subject, caused_by, capability, &capabilities)?;
            check_time(previous, at)?;
            events.push(CausalEvent {
                id,
                at,
                capability,
                subject,
                caused_by,
                payload: body.to_vec(),
            });
            previous = Some(at);
        }
        if !rest.is_empty() {
            return Err(TraceError::Frame);
        }
        Ok(Self {
            stream,
            capabilities,
            events,
        })
    }

    /// Single-writer checkpoint replacement via the normal CRC container.
    /// No power-loss durability, authentication, or consumer state is implied.
    pub fn save_file(&self, path: &Path) -> Result<(), TraceError> {
        command_checkpoint::save(path, &self.encode_v1(), &CommandReceipts::default())?;
        Ok(())
    }

    pub fn open_file(path: &Path) -> Result<Self, TraceError> {
        let checkpoint = command_checkpoint::load(path)?;
        if !checkpoint.receipts.is_empty() {
            return Err(TraceError::UnexpectedReceipts);
        }
        Self::decode_v1(&checkpoint.state)
    }

    /// Atomically replace only this stream and its exact capability contract.
    /// An error leaves the existing readable trace unchanged.
    pub fn restore_file(&mut self, path: &Path) -> Result<(), TraceError> {
        let next = Self::open_file(path)?;
        if self.stream != next.stream || self.capabilities != next.capabilities {
            return Err(TraceError::Capability);
        }
        *self = next;
        Ok(())
    }
}

impl TraceProducer<'_> {
    /// Append a producer's same-tick block atomically. Causal references
    /// may target earlier IDs in this stream, including earlier block rows.
    pub fn append(
        &mut self,
        at: TraceTime,
        inputs: &[EventInput<'_>],
    ) -> Result<TraceCursor, TraceError> {
        if inputs.is_empty() || inputs.len() > EVENT_LIMIT - self.trace.events.len() {
            return Err(TraceError::Capacity);
        }
        check_time(self.trace.events.last().map(|e| e.at), at)?;
        let start = self.trace.events.len() as u64 + 1;
        for (offset, input) in inputs.iter().enumerate() {
            if input.payload.len() > PAYLOAD_LIMIT {
                return Err(TraceError::Capacity);
            }
            check_event(
                start + offset as u64,
                input.subject,
                input.caused_by,
                Capability {
                    producer: self.producer,
                    kind: input.kind,
                },
                &self.trace.capabilities,
            )?;
        }
        self.trace
            .events
            .extend(inputs.iter().enumerate().map(|(offset, item)| CausalEvent {
                id: start + offset as u64,
                at,
                capability: Capability {
                    producer: self.producer,
                    kind: item.kind,
                },
                subject: item.subject,
                caused_by: item.caused_by,
                payload: item.payload.to_vec(),
            }));
        Ok(self.trace.tail())
    }
}

fn linear_window(events: &[CausalEvent]) -> Option<(u64, u64)> {
    let first = events.first()?.at.tick;
    if first == 0 {
        return None;
    }
    let mut before = None;
    for (index, event) in events.iter().enumerate() {
        let local = index as u64;
        if event.id != local + 1
            || event.caused_by != (local > 0).then_some(local)
            || before.is_some_and(|time: TraceTime| {
                time.tick.checked_add(1) != Some(event.at.tick)
                    || time.simulation_ns >= event.at.simulation_ns
            })
        {
            return None;
        }
        before = Some(event.at);
    }
    Some((first, before?.tick))
}

fn check_capabilities(caps: &[Capability]) -> Result<(), TraceError> {
    if caps.is_empty()
        || caps.windows(2).any(|p| p[0] >= p[1])
        || caps.iter().any(|c| c.kind == 0 || c.producer == 0)
    {
        return Err(TraceError::Capability);
    }
    Ok(())
}

fn check_event(
    id: u64,
    subject: u64,
    parent: Option<u64>,
    cap: Capability,
    caps: &[Capability],
) -> Result<(), TraceError> {
    if subject == 0 || parent.is_some_and(|p| p == 0 || p >= id) {
        return Err(TraceError::Causality);
    }
    if caps.binary_search(&cap).is_err() {
        return Err(TraceError::Capability);
    }
    Ok(())
}

fn check_time(before: Option<TraceTime>, at: TraceTime) -> Result<(), TraceError> {
    if before.is_some_and(|b| {
        at.tick < b.tick
            || at.simulation_ns < b.simulation_ns
            || (at.tick == b.tick && at.simulation_ns != b.simulation_ns)
    }) {
        return Err(TraceError::TimeOrder);
    }
    Ok(())
}

fn put_capability(bytes: &mut Vec<u8>, value: Capability) {
    bytes.extend_from_slice(&value.producer.to_le_bytes());
    bytes.extend_from_slice(&value.kind.to_le_bytes());
}

fn get_capability(bytes: &mut &[u8]) -> Result<Capability, TraceError> {
    Ok(Capability {
        producer: u32::from_le_bytes(read(bytes)?),
        kind: u16::from_le_bytes(read(bytes)?),
    })
}

fn read<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], TraceError> {
    let (field, rest) = bytes.split_first_chunk().ok_or(TraceError::Frame)?;
    *bytes = rest;
    Ok(*field)
}
