//! Native fixed-step expiry phase for one neutral map section.
//! The core never imports or activates this consumer itself.
use super::{AdmissionMap, storage};
use crate::{
    admission::venue::{VenueError, storage::VenueFileError},
    occupancy::CapacityChange,
};
use simumonde_core::extension_checkpoint::{
    ExtensionCheckpointError, ExtensionDraft, ExtensionProcessor, ExtensionSchema,
    ExtensionSnapshot, ExtensionSpec, MAX_SECTION_BYTES,
};
use simumonde_core::render_frame::{ClockedObservation, ObservedAgent};

const INTEGER_MAGIC: &[u8; 8] = b"SMADCT01";
const FRACTIONAL_MAGIC: &[u8; 8] = b"SMADCT02";
const HEADER: usize = INTEGER_MAGIC.len() + 8 + 8 + 4;
pub const MAX_CLOCKED_TTL_SECONDS: u32 = 86_400;
/// Maximum number of positions explicitly exported by one observation.
pub const MAX_CLOCKED_OBSERVED_RESIDENTS: usize = 500;
const MAX_EXACT_SECOND: u64 = 9_007_199_254_740_991;
// Limit fractional clock arithmetic to a domain with sub-millisecond
// binary64 resolution, independently of the integer-only format.
const MAX_FRACTIONAL_SECOND: f64 = (1_u64 << 40) as f64;

pub const CLOCKED_MAP_PHASE: u32 = 7411;
const SCHEMA: ExtensionSchema = ExtensionSchema {
    namespace: "neutral.admission-clock",
    version: 1,
};
const SPEC: [ExtensionSpec; 1] = [ExtensionSpec {
    schema: SCHEMA,
    max_payload: MAX_SECTION_BYTES,
    validate,
}];
static PROCESSORS: [ExtensionProcessor<ClockedMapPhaseError>; 1] = [ExtensionProcessor {
    schema: SCHEMA,
    process: expiry_tick,
}];

#[derive(Debug)]
pub enum ClockedMapPhaseError {
    BadState,
    WrongStep,
    Payload(ExtensionCheckpointError),
    Venue(VenueError),
    Map(VenueFileError),
}

impl From<VenueError> for ClockedMapPhaseError {
    fn from(error: VenueError) -> Self {
        Self::Venue(error)
    }
}
impl From<VenueFileError> for ClockedMapPhaseError {
    fn from(error: VenueFileError) -> Self {
        Self::Map(error)
    }
}
impl From<ExtensionCheckpointError> for ClockedMapPhaseError {
    fn from(error: ExtensionCheckpointError) -> Self {
        Self::Payload(error)
    }
}

struct PhaseState {
    origin: f64,
    tick: u64,
    ttl: u32,
    map: AdmissionMap,
}

impl PhaseState {
    fn validate(&self) -> Result<(), ClockedMapPhaseError> {
        let expected = second(self.origin, self.tick)?;
        if self.ttl > MAX_CLOCKED_TTL_SECONDS || self.map.now.to_bits() != expected.to_bits() {
            return Err(ClockedMapPhaseError::BadState);
        }
        Ok(())
    }

    fn from_map(map: AdmissionMap, ttl: u32) -> Result<Self, ClockedMapPhaseError> {
        let state = Self {
            origin: map.now,
            tick: 0,
            ttl,
            map,
        };
        state.validate()?;
        Ok(state)
    }

    fn encode(&self) -> Result<Vec<u8>, ClockedMapPhaseError> {
        self.validate()?;
        let body = storage::encode(&self.map);
        if body.len() > MAX_SECTION_BYTES - HEADER {
            return Err(ClockedMapPhaseError::BadState);
        }
        let mut bytes = Vec::with_capacity(HEADER + body.len());
        if self.origin.fract() == 0.0 {
            bytes.extend_from_slice(INTEGER_MAGIC);
            bytes.extend_from_slice(&(self.origin as u64).to_le_bytes());
        } else {
            bytes.extend_from_slice(FRACTIONAL_MAGIC);
            bytes.extend_from_slice(&self.origin.to_le_bytes());
        }
        bytes.extend_from_slice(&self.tick.to_le_bytes());
        bytes.extend_from_slice(&self.ttl.to_le_bytes());
        bytes.extend_from_slice(&body);
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, ClockedMapPhaseError> {
        if !(HEADER..=MAX_SECTION_BYTES).contains(&bytes.len()) {
            return Err(ClockedMapPhaseError::BadState);
        }
        let read_u64 = |part: &[u8]| u64::from_le_bytes(part.try_into().expect("fixed field"));
        let origin_word = read_u64(&bytes[8..16]);
        let origin = if bytes.starts_with(INTEGER_MAGIC) && origin_word <= MAX_EXACT_SECOND {
            origin_word as f64
        } else if bytes.starts_with(FRACTIONAL_MAGIC) {
            let origin = f64::from_bits(origin_word);
            if origin.fract() == 0.0 {
                return Err(ClockedMapPhaseError::BadState);
            }
            origin
        } else {
            return Err(ClockedMapPhaseError::BadState);
        };
        let tick = read_u64(&bytes[16..24]);
        let ttl = u32::from_le_bytes(bytes[24..28].try_into().expect("fixed field"));
        let map = storage::decode(&bytes[HEADER..])?;
        let state = Self {
            origin,
            tick,
            ttl,
            map,
        };
        state.validate()?;
        Ok(state)
    }

    fn next_tick(
        &mut self,
        step: simumonde_core::extension_checkpoint::ExtensionStep,
    ) -> Result<(), ClockedMapPhaseError> {
        if self.tick.checked_add(1) != Some(step.tick) || step.delta_seconds != 1.0 {
            return Err(ClockedMapPhaseError::WrongStep);
        }
        let time = second(self.origin, step.tick)?;
        self.map.expire_waits(time, f64::from(self.ttl))?;
        self.tick = step.tick;
        Ok(())
    }
}

fn second(origin: f64, ticks: u64) -> Result<f64, ClockedMapPhaseError> {
    let bad = ClockedMapPhaseError::BadState;
    if !origin.is_finite() || origin.is_sign_negative() || origin > MAX_EXACT_SECOND as f64 {
        return Err(bad);
    }
    if origin.fract() == 0.0 {
        return (origin as u64)
            .checked_add(ticks)
            .filter(|&value| value <= MAX_EXACT_SECOND)
            .map(|value| value as f64)
            .ok_or(bad);
    }
    if ticks > MAX_FRACTIONAL_SECOND as u64 {
        return Err(bad);
    }
    // Compute from the original saved bit pattern, not the result of the
    // preceding tick. Split runs therefore cannot accumulate extra rounding.
    let time = origin + ticks as f64;
    if time > MAX_FRACTIONAL_SECOND {
        return Err(bad);
    }
    Ok(time)
}

fn validate(bytes: &[u8]) -> bool {
    PhaseState::decode(bytes).is_ok()
}

fn expiry_tick(
    view: ExtensionSnapshot<'_>,
    output: &mut ExtensionDraft,
) -> Result<(), ClockedMapPhaseError> {
    let mut state = PhaseState::decode(view.get(SCHEMA).ok_or(ClockedMapPhaseError::BadState)?)?;
    state.next_tick(view.step().ok_or(ClockedMapPhaseError::WrongStep)?)?;
    output.extend(&state.encode()?)?;
    Ok(())
}

use simumonde_core::{
    command_checkpoint::TypedRecoveryInspection,
    command_transaction::CommandOutcome,
    extension_checkpoint::{
        ClockedExtensionCheckpoint, ClockedExtensionCommand, ClockedExtensionError,
        ClockedExtensionReceipt, ClockedExtensionReceiptBatch, ClockedPublicationComparison,
        ClockedSectionEdit, ClockedSectionEditBatch, ClockedSectionEditReceipt, ExtensionSection,
        MAX_CLOCKED_RECEIPT_QUERIES,
    },
    scheduler::{Config, SchedulerSnapshot},
    scheduler_checkpoint::ClockError,
};
use std::path::Path;

pub const MAX_CLOCKED_ELAPSED_MS: u32 = 4_000;
const CONFIG: Config = Config {
    tick_ms: 1_000.0,
    max_catch_up: 2,
    max_gap_ms: 4_000.0,
    max_debt_ms: 8_000.0,
};

#[derive(Debug)]
pub enum ClockedAdmissionError {
    Phase(ClockedMapPhaseError),
    Owner(ClockedExtensionError<ClockedMapPhaseError>),
    Observation(
        simumonde_core::extension_checkpoint::ClockedObservationError<ClockedMapPhaseError>,
    ),
    Clock(ClockError),
    Contract,
}

impl From<ClockedMapPhaseError> for ClockedAdmissionError {
    fn from(error: ClockedMapPhaseError) -> Self {
        Self::Phase(error)
    }
}
impl From<ClockedExtensionError<ClockedMapPhaseError>> for ClockedAdmissionError {
    fn from(error: ClockedExtensionError<ClockedMapPhaseError>) -> Self {
        Self::Owner(error)
    }
}
impl From<ClockError> for ClockedAdmissionError {
    fn from(error: ClockError) -> Self {
        Self::Clock(error)
    }
}

pub struct ClockedAdmissionStatus {
    pub revision: u64,
    pub ticks: u64,
    /// Exact time of the original neutral cut, not native elapsed time.
    pub origin_seconds: f64,
    /// Exact time of the committed map after the last native tick.
    pub committed_seconds: f64,
    pub ttl_seconds: u32,
    pub debt_ms: f64,
    pub map: AdmissionMap,
}

#[derive(Clone, Copy)]
pub struct ClockedAdmissionQuery<'a> {
    pub key: &'a str,
    pub expected_revision: u64,
    pub elapsed_ms: u32,
    pub paused: bool,
}

const TARGET_EIGHTHS_BOUND: i32 = 8_000_000;
const TARGET_COORDINATE_BITS: u32 = 24;

/// An explicit eighth-unit coordinate on the neutral admission map.
/// The bounded numerator translates to f32 exactly, not by rounding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClockedAdmissionTarget([i32; 2]);

impl ClockedAdmissionTarget {
    pub fn from_eighths(x: i32, y: i32) -> Result<Self, ClockedAdmissionError> {
        if [x, y]
            .into_iter()
            .any(|value| !(-TARGET_EIGHTHS_BOUND..=TARGET_EIGHTHS_BOUND).contains(&value))
        {
            return Err(ClockedAdmissionError::Contract);
        }
        Ok(Self([x, y]))
    }

    pub fn position(self) -> [f32; 2] {
        self.0.map(|axis| axis as f32 * 0.125)
    }

    pub fn argument(self, slot: u32) -> Result<u64, ClockedAdmissionError> {
        if u64::from(slot) >= crate::admission::venue::MAX_VENUE_RESIDENTS as u64 {
            return Err(ClockedAdmissionError::Contract);
        }
        let [x, y] = self.0.map(|axis| (axis + TARGET_EIGHTHS_BOUND) as u64);
        Ok((u64::from(slot) << (2 * TARGET_COORDINATE_BITS)) | (x << TARGET_COORDINATE_BITS) | y)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ClockedAdmissionEdit {
    Limit {
        place: u32,
        limit: Option<u32>,
    },
    Cancel {
        slot: u32,
    },
    Attempt {
        slot: u32,
        target: ClockedAdmissionTarget,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct ClockedAdmissionEditQuery<'a> {
    pub key: &'a str,
    pub expected_revision: u64,
    pub edit: ClockedAdmissionEdit,
}

impl<'a> ClockedAdmissionEditQuery<'a> {
    fn command(self) -> Result<ClockedSectionEdit<'a>, ClockedAdmissionError> {
        let (operation, argument) = match self.edit {
            ClockedAdmissionEdit::Limit { place, limit } => (
                if limit.is_some() { 1 } else { 2 },
                (u64::from(place) << 32) | u64::from(limit.unwrap_or(0)),
            ),
            ClockedAdmissionEdit::Cancel { slot } => (3, u64::from(slot)),
            ClockedAdmissionEdit::Attempt { slot, target } => (4, target.argument(slot)?),
        };
        Ok(ClockedSectionEdit {
            key: self.key,
            phase_id: CLOCKED_MAP_PHASE,
            expected_revision: self.expected_revision,
            schema: SCHEMA,
            operation: std::num::NonZeroU16::new(operation).expect("fixed operation"),
            argument,
        })
    }
}

pub struct ClockedAdmissionComparison {
    pub publication: ClockedPublicationComparison,
    pub same_catalogue: bool,
    pub same_ttl: bool,
    pub left_ticks: u64,
    pub right_ticks: u64,
}

pub struct ClockedAdmissionPreview {
    pub receipt: ClockedExtensionReceipt,
    pub would_publish: bool,
    pub status: ClockedAdmissionStatus,
}

/// A standalone admission checkpoint becomes a copy in this single
/// authoritative clock+map publication. The original does not advance.
pub struct ClockedAdmissionMap {
    owner: ClockedExtensionCheckpoint<'static, ClockedMapPhaseError>,
}

impl ClockedAdmissionMap {
    /// Validate the same initial phase section used by a fresh clocked seed.
    /// No checkpoint is opened or published, and the clock is not advanced.
    pub fn preflight_phase(
        map: AdmissionMap,
        ttl_seconds: u32,
    ) -> Result<(f64, usize), ClockedMapPhaseError> {
        let phase = PhaseState::from_map(map, ttl_seconds)?;
        let payload = phase.encode()?;
        let reopened = PhaseState::decode(&payload)?;
        if reopened.encode()? != payload {
            return Err(ClockedMapPhaseError::BadState);
        }
        Ok((reopened.origin, payload.len()))
    }

    pub fn from_publication(
        source: &Path,
        destination: &Path,
        ttl_seconds: u32,
    ) -> Result<Self, ClockedAdmissionError> {
        let map = AdmissionMap::open_file(source).map_err(ClockedMapPhaseError::from)?;
        let payload = PhaseState::from_map(map, ttl_seconds)?.encode()?;
        let sections = [ExtensionSection {
            schema: SCHEMA,
            payload: &payload,
        }];
        let owner = ClockedExtensionCheckpoint::create(
            destination,
            &SPEC,
            &sections,
            CLOCKED_MAP_PHASE,
            &PROCESSORS,
            CONFIG,
        )?;
        Ok(Self { owner })
    }

    pub fn open(path: &Path) -> Result<Self, ClockedAdmissionError> {
        let owner = ClockedExtensionCheckpoint::open(path, &SPEC, CLOCKED_MAP_PHASE, &PROCESSORS)?;
        let state = Self { owner };
        state.status()?;
        Ok(state)
    }

    pub fn inspect_recovery(
        committed: &Path,
        staging: &Path,
    ) -> Result<TypedRecoveryInspection, ClockedAdmissionError> {
        Ok(ClockedExtensionCheckpoint::inspect_recovery_checked(
            committed,
            staging,
            &SPEC,
            CLOCKED_MAP_PHASE,
            &PROCESSORS,
            section_matches_clock,
        )?)
    }

    pub fn backup(source: &Path, destination: &Path) -> Result<(), ClockedAdmissionError> {
        Ok(ClockedExtensionCheckpoint::backup_checked(
            source,
            destination,
            &SPEC,
            CLOCKED_MAP_PHASE,
            &PROCESSORS,
            section_matches_clock,
        )?)
    }

    /// Compute an admission successor without reopening a live publication.
    pub(crate) fn derive_snapshot(
        bytes: &[u8],
        key: &str,
        expected_revision: u64,
        elapsed_ms: u32,
        paused: bool,
    ) -> Result<
        simumonde_core::extension_checkpoint::ClockedSnapshotDerivation,
        ClockedAdmissionError,
    > {
        Ok(ClockedExtensionCheckpoint::derive_snapshot_checked(
            bytes,
            &SPEC,
            CLOCKED_MAP_PHASE,
            &PROCESSORS,
            command(key, expected_revision, elapsed_ms, paused)?,
            |_, clock, view| section_matches_clock(clock, view),
        )?)
    }

    /// Read the same typed status from portable checkpoint bytes.
    pub fn inspect_snapshot(bytes: &[u8]) -> Result<ClockedAdmissionStatus, ClockedAdmissionError> {
        ClockedExtensionCheckpoint::inspect_snapshot(
            bytes,
            &SPEC,
            CLOCKED_MAP_PHASE,
            &PROCESSORS,
            |revision, clock, sections| typed_status(clock, sections.get(SCHEMA), revision),
        )?
    }

    /// Export only stable one-based resident IDs and their committed
    /// coordinates. The map has no motion/goal fields, so both flags are unset.
    /// No positions, queues, receipts or clock values are changed.
    pub fn inspect_positions(
        bytes: &[u8],
        limit: usize,
    ) -> Result<ClockedObservation, ClockedAdmissionError> {
        if !(1..=MAX_CLOCKED_OBSERVED_RESIDENTS).contains(&limit) {
            return Err(ClockedAdmissionError::Contract);
        }
        ClockedExtensionCheckpoint::observe_snapshot(
            bytes,
            &SPEC,
            CLOCKED_MAP_PHASE,
            &PROCESSORS,
            |clock, sections| {
                let state = typed_status(clock, sections.get(SCHEMA), 0)
                    .map_err(|_| ClockedExtensionError::RejectedApplicationState)?;
                Ok(state
                    .map
                    .positions
                    .iter()
                    .take(limit)
                    .enumerate()
                    .map(|(slot, &[x, y])| ObservedAgent {
                        id: (slot + 1) as u32,
                        x,
                        y,
                        moving: false,
                        at_goal: false,
                    })
                    .collect())
            },
        )
        .map_err(ClockedAdmissionError::Observation)
    }

    pub fn status(&self) -> Result<ClockedAdmissionStatus, ClockedAdmissionError> {
        typed_status(
            self.owner.clock_status()?,
            self.owner.get(SCHEMA),
            self.owner.revision(),
        )
    }

    /// Compare only two validated clocked plan publications. The public
    /// catalogue can agree even if the private queue or clock differs.
    pub fn compare(
        left: &Path,
        right: &Path,
    ) -> Result<ClockedAdmissionComparison, ClockedAdmissionError> {
        let left = Self::open(left)?;
        let right = Self::open(right)?;
        let a = left.status()?;
        let b = right.status()?;
        let signature = |row: super::PlaceCatalogueEntry| {
            let r = row.rectangle;
            (
                row.id,
                [r.x, r.y, r.width, r.height].map(f64::to_bits),
                row.default_limit,
                row.active_limit,
            )
        };
        let same_catalogue = a
            .map
            .catalogue()
            .map(signature)
            .eq(b.map.catalogue().map(signature));
        Ok(ClockedAdmissionComparison {
            publication: left.owner.compare_publications(&right.owner)?,
            same_catalogue,
            same_ttl: a.ttl_seconds == b.ttl_seconds,
            left_ticks: a.ticks,
            right_ticks: b.ticks,
        })
    }

    /// Reconcile earlier exact command identities against one committed map.
    /// No waiting entries are exposed or expired and no receipt is refreshed.
    pub fn check_receipts(
        path: &Path,
        queries: &[ClockedAdmissionQuery<'_>],
    ) -> Result<ClockedExtensionReceiptBatch, ClockedAdmissionError> {
        if !(1..=MAX_CLOCKED_RECEIPT_QUERIES).contains(&queries.len()) {
            return Err(ClockedAdmissionError::Contract);
        }
        let commands = queries
            .iter()
            .map(|query| {
                command(
                    query.key,
                    query.expected_revision,
                    query.elapsed_ms,
                    query.paused,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ClockedExtensionCheckpoint::check_receipts_checked(
            path,
            &SPEC,
            CLOCKED_MAP_PHASE,
            &PROCESSORS,
            &commands,
            section_matches_clock,
        )?)
    }

    /// Preview the resulting map and retained receipt, using the same
    /// bound phase/configuration as submit, with no writes or reservation.
    pub fn preview(
        &self,
        key: &str,
        expected_revision: u64,
        elapsed_ms: u32,
        paused: bool,
    ) -> Result<ClockedAdmissionPreview, ClockedAdmissionError> {
        let preview = self
            .owner
            .preview(command(key, expected_revision, elapsed_ms, paused)?)?;
        Ok(ClockedAdmissionPreview {
            receipt: preview.receipt,
            would_publish: preview.would_publish,
            status: typed_status(preview.clock, preview.get(SCHEMA), preview.state_revision)?,
        })
    }

    /// Change one admission limit at the current clock frontier. Closing
    /// clears only that queue; both the edit and its receipt are durable.
    pub fn edit_limit(
        &mut self,
        key: &str,
        expected_revision: u64,
        place: u32,
        limit: Option<u32>,
    ) -> Result<CommandOutcome<ClockedSectionEditReceipt>, ClockedAdmissionError> {
        self.edit(ClockedAdmissionEditQuery {
            key,
            expected_revision,
            edit: ClockedAdmissionEdit::Limit { place, limit },
        })
    }

    /// Cancel one resident's existing requests without advancing the owner.
    /// The receipt means this edit was committed, not that any queue was nonempty.
    pub fn cancel_waits(
        &mut self,
        key: &str,
        expected_revision: u64,
        slot: u32,
    ) -> Result<CommandOutcome<ClockedSectionEditReceipt>, ClockedAdmissionError> {
        self.edit(ClockedAdmissionEditQuery {
            key,
            expected_revision,
            edit: ClockedAdmissionEdit::Cancel { slot },
        })
    }

    /// Attempt exactly one crossing at the committed simulation time. The
    /// receipt confirms the attempt, not a successful admission: if blocked,
    /// the request is queued and coordinates remain unmodified.
    pub fn attempt(
        &mut self,
        key: &str,
        expected_revision: u64,
        slot: u32,
        target: ClockedAdmissionTarget,
    ) -> Result<CommandOutcome<ClockedSectionEditReceipt>, ClockedAdmissionError> {
        self.edit(ClockedAdmissionEditQuery {
            key,
            expected_revision,
            edit: ClockedAdmissionEdit::Attempt { slot, target },
        })
    }

    pub fn check_edits(
        path: &Path,
        queries: &[ClockedAdmissionEditQuery<'_>],
    ) -> Result<ClockedSectionEditBatch, ClockedAdmissionError> {
        if !(1..=MAX_CLOCKED_RECEIPT_QUERIES).contains(&queries.len()) {
            return Err(ClockedAdmissionError::Contract);
        }
        let commands = queries
            .iter()
            .map(|query| query.command())
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ClockedExtensionCheckpoint::check_edits_checked(
            path,
            &SPEC,
            CLOCKED_MAP_PHASE,
            &PROCESSORS,
            &commands,
            section_matches_clock,
        )?)
    }

    fn edit(
        &mut self,
        query: ClockedAdmissionEditQuery<'_>,
    ) -> Result<CommandOutcome<ClockedSectionEditReceipt>, ClockedAdmissionError> {
        Ok(self.owner.edit_section(query.command()?, |bytes| {
            apply_clocked_admission_edit(bytes, query.edit)
                .map_err(|_| ClockedExtensionError::RejectedApplicationState)
        })?)
    }

    /// Derive the exact clocked capacity mutation without opening a second
    /// live owner. The immutable registry revalidates the resulting geometry.
    pub(crate) fn derive_limit_snapshot(
        bytes: &[u8],
        key: &str,
        expected_revision: u64,
        place: u32,
        limit: u32,
    ) -> Result<
        simumonde_core::extension_checkpoint::ClockedSectionEditDerivation,
        ClockedAdmissionError,
    > {
        let edit = ClockedAdmissionEdit::Limit {
            place,
            limit: Some(limit),
        };
        let query = ClockedAdmissionEditQuery {
            key,
            expected_revision,
            edit,
        };
        Ok(ClockedExtensionCheckpoint::derive_section_edit_checked(
            bytes,
            &SPEC,
            CLOCKED_MAP_PHASE,
            &PROCESSORS,
            query.command()?,
            |_, clock, view| section_matches_clock(clock, view),
            |previous| {
                apply_clocked_admission_edit(previous, edit)
                    .map_err(|_| ClockedExtensionError::RejectedApplicationState)
            },
        )?)
    }

    /// Repeating the same retained key verifies and returns its original
    /// receipt. It does not advance the clock or repeat a map expiry.
    pub fn submit(
        &mut self,
        key: &str,
        expected_revision: u64,
        elapsed_ms: u32,
        paused: bool,
    ) -> Result<CommandOutcome<ClockedExtensionReceipt>, ClockedAdmissionError> {
        Ok(self
            .owner
            .submit(command(key, expected_revision, elapsed_ms, paused)?)?)
    }
}

fn apply_clocked_admission_edit(
    bytes: &[u8],
    edit: ClockedAdmissionEdit,
) -> Result<Vec<u8>, ClockedMapPhaseError> {
    let mut state = PhaseState::decode(bytes)?;
    match edit {
        ClockedAdmissionEdit::Limit { place, limit } => {
            let place = usize::try_from(place).map_err(|_| ClockedMapPhaseError::BadState)?;
            let change = match limit {
                Some(limit) => CapacityChange::Set { place, limit },
                None => CapacityChange::Reset { place },
            };
            state.map.change_limits(&[change])?;
        }
        ClockedAdmissionEdit::Cancel { slot } => {
            state.map.cancel_waits(slot, state.map.now)?;
        }
        ClockedAdmissionEdit::Attempt { slot, target } => {
            state.map.attempt(slot, target.position(), state.map.now)?;
        }
    }
    state.encode()
}

fn command(
    key: &str,
    expected_revision: u64,
    elapsed_ms: u32,
    paused: bool,
) -> Result<ClockedExtensionCommand<'_>, ClockedAdmissionError> {
    if elapsed_ms > MAX_CLOCKED_ELAPSED_MS {
        return Err(ClockedAdmissionError::Contract);
    }
    Ok(ClockedExtensionCommand {
        key,
        phase_id: CLOCKED_MAP_PHASE,
        expected_revision,
        elapsed_ms: f64::from(elapsed_ms),
        paused,
    })
}

fn typed_status(
    clock: SchedulerSnapshot,
    payload: Option<&[u8]>,
    revision: u64,
) -> Result<ClockedAdmissionStatus, ClockedAdmissionError> {
    let state = PhaseState::decode(payload.ok_or(ClockedAdmissionError::Contract)?)?;
    if !matches_clock(clock, &state) {
        return Err(ClockedAdmissionError::Contract);
    }
    Ok(ClockedAdmissionStatus {
        revision,
        ticks: state.tick,
        origin_seconds: state.origin,
        committed_seconds: state.map.now,
        ttl_seconds: state.ttl,
        debt_ms: clock.counters.debt_ms,
        map: state.map,
    })
}

fn matches_clock(clock: SchedulerSnapshot, state: &PhaseState) -> bool {
    state.tick == clock.counters.ticks
        && clock.config.tick_ms == CONFIG.tick_ms
        && clock.config.max_catch_up == CONFIG.max_catch_up
        && clock.config.max_gap_ms == CONFIG.max_gap_ms
        && clock.config.max_debt_ms == CONFIG.max_debt_ms
}

fn section_matches_clock(clock: SchedulerSnapshot, view: ExtensionSnapshot<'_>) -> bool {
    view.get(SCHEMA)
        .and_then(|bytes| PhaseState::decode(bytes).ok())
        .is_some_and(|state| matches_clock(clock, &state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admission::venue::map::tests::initial;
    use simumonde_core::extension_checkpoint::ExtensionStep;

    #[test]
    fn clocked_admission_phase_checks_expiry_and_exact_frontier() {
        let mut map = AdmissionMap::from_snapshot(&initial()).unwrap();
        assert!(!map.attempt(1, [45.0, 15.0], 10.0).unwrap());
        let mut state = PhaseState::from_map(map, 1).unwrap();
        assert!(PROCESSORS[0].schema == SPEC[0].schema);
        let invalid = ExtensionStep {
            tick: 2,
            delta_seconds: 1.0,
        };
        assert!(state.next_tick(invalid).is_err());
        let invalid = ExtensionStep {
            tick: 1,
            delta_seconds: 0.1,
        };
        assert!(state.next_tick(invalid).is_err());
        state
            .next_tick(ExtensionStep {
                tick: 1,
                delta_seconds: 1.0,
            })
            .unwrap();
        assert_eq!(state.map.waiting_places(1).collect::<Vec<_>>(), [0, 1]);
        let encoded = state.encode().unwrap();
        assert!(validate(&encoded));
        let mut faulty = encoded.clone();
        faulty[16..24].copy_from_slice(&2u64.to_le_bytes());
        assert!(!validate(&faulty));
        let mut reopened = PhaseState::decode(&encoded).unwrap();
        reopened
            .next_tick(ExtensionStep {
                tick: 2,
                delta_seconds: 1.0,
            })
            .unwrap();
        assert_eq!(reopened.map.waiting_places(1).count(), 0);
        assert_eq!(reopened.map.snapshot().positions[1], [0.0, 15.0]);
        assert_eq!(reopened.map.now, 12.0);
    }
}

#[cfg(test)]
#[test]
fn same_tick_clocked_capacity_closure_leaves_other_queue_and_schedule_intact() {
    use crate::admission::venue::map::tests::initial;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let work = loop {
        let path = std::env::temp_dir().join(format!(
            "simumonde-clock-limits-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&path) {
            Ok(()) => break path,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => panic!("test directory: {error}"),
        }
    };
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let cleanup = Cleanup(work);
    let bare = cleanup.0.join("bare.bin");
    let timed = cleanup.0.join("clocked.bin");
    AdmissionMap::from_snapshot(&initial())
        .unwrap()
        .create_file(&bare)
        .unwrap();
    let mut live = ClockedAdmissionMap::from_publication(&bare, &timed, 30).unwrap();
    live.submit("clocked-before-close", 0, 1300, false).unwrap();
    let old = live.status().unwrap();
    let close = "clocked-limit-close-01";
    let baseline = fs::read(&timed).unwrap();
    assert!(live.edit_limit(close, 1, 99, Some(0)).is_err());
    assert_eq!(fs::read(&timed).unwrap(), baseline);
    let receipt = ClockedSectionEditReceipt {
        revision: 2,
        clock_ticks: 1,
    };
    assert_eq!(
        live.edit_limit(close, 1, 0, Some(0)).unwrap(),
        CommandOutcome::Applied(receipt)
    );
    let mut reopened = ClockedAdmissionMap::open(&timed).unwrap();
    let closed = reopened.status().unwrap();
    assert_eq!((closed.ticks, closed.debt_ms), (old.ticks, old.debt_ms));
    assert_eq!(closed.map.load(0).unwrap().capacity, 0);
    assert_eq!(closed.map.load(1), old.map.load(1));
    assert_eq!(
        closed.map.snapshot().positions,
        old.map.snapshot().positions
    );
    reopened
        .edit_limit("clocked-limit-reset-01", 2, 0, None)
        .unwrap();
    let newest = fs::read(&timed).unwrap();
    assert_eq!(
        reopened.edit_limit(close, 1, 0, Some(0)).unwrap(),
        CommandOutcome::Replayed(receipt)
    );
    assert_eq!(fs::read(&timed).unwrap(), newest);
    assert_eq!(
        reopened.status().unwrap().map.load(0).unwrap().capacity,
        old.map.load(0).unwrap().capacity
    );
}

#[cfg(test)]
#[test]
fn clocked_move_arguments_keep_slot_and_signed_eighths_exactly_distinct() {
    let a = ClockedAdmissionTarget::from_eighths(-8_000_000, 7_999_999).unwrap();
    let b = ClockedAdmissionTarget::from_eighths(-7_999_999, 7_999_999).unwrap();
    let c = ClockedAdmissionTarget::from_eighths(-8_000_000, 8_000_000).unwrap();
    assert_eq!(a.position(), [-1_000_000.0, 1_000_000.0 - 0.125]);
    assert_eq!(c.position(), [-1_000_000.0, 1_000_000.0]);
    let keys = [
        a.argument(4095),
        a.argument(4094),
        b.argument(4095),
        c.argument(4095),
    ]
    .map(Result::unwrap);
    for (i, code) in keys.iter().enumerate() {
        assert!(!keys[..i].contains(code));
    }
    assert!(a.argument(4096).is_err());
    assert!(ClockedAdmissionTarget::from_eighths(8_000_001, 0).is_err());
}
