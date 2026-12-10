//! Native persistent simulation clock, without world state or host timestamps.
use crate::command_checkpoint::{
    CheckpointChange, CheckpointError, CheckpointUpdateError, CheckpointWriter, CommandCheckpoint,
    CommandSession, TypedRecoveryInspection, backup_validated, inspect_validated_recovery,
    read_published_v2, save,
};
use crate::command_receipts::{CommandDigest, CommandReceipts, ReceiptError};
use crate::command_transaction::{self, CommandError, CommandOutcome};
use crate::scheduler::{Config, Counters, Error, Scheduler, SchedulerSnapshot};
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::path::Path;

const MAX_CATCH_UP: u32 = 4096;
const MAGIC: &[u8; 8] = b"SMCLCK01";

#[derive(Debug)]
pub enum ClockError {
    Storage(CheckpointError),
    InvalidState,
    Scheduler(Error),
}

impl From<CheckpointError> for ClockError {
    fn from(error: CheckpointError) -> Self {
        Self::Storage(error)
    }
}

/// A read-only comparison, not a proof of lineage or a choice of authority.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClockComparison {
    pub exact_bytes: bool,
    pub same_clock_state: bool,
    pub left_ticks: u64,
    pub right_ticks: u64,
    pub matching_receipts: usize,
    pub conflicting_receipts: usize,
    pub left_only_receipts: usize,
    pub right_only_receipts: usize,
}

/// Result of a read-only query against the retained command history.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClockReceiptCheck {
    Matched {
        ticks: u32,
    },
    Conflict,
    /// Absence cannot distinguish a never-applied command from an evicted one.
    UnknownOrEvicted,
}

#[derive(Debug)]
pub enum ClockReceiptCheckError {
    Clock(ClockError),
    Receipt(ReceiptError),
}

/// Maximum commands in one read-only coherent receipt query.
pub const CLOCK_RECEIPT_QUERY_MAX: usize = 128;

#[derive(Clone, Copy, Debug)]
pub struct ClockReceiptQuery<'a> {
    pub key: &'a str,
    pub elapsed_ms: f64,
    pub paused: bool,
}

#[derive(Debug)]
pub enum ClockReceiptListError {
    RowCount,
    InvalidRow {
        index: usize,
        source: ClockReceiptCheckError,
    },
    Clock(ClockError),
}

/// Maximum rows in a single guarded clock commit. The whole batch fits
/// inside the native receipt window.
pub const CLOCK_ATOMIC_SCRIPT_MAX: usize = 128;

#[derive(Debug)]
pub enum AtomicClockScriptError {
    RowCount,
    DuplicateKey {
        index: usize,
    },
    InvalidRow {
        index: usize,
        source: CommandError<ClockError, Infallible>,
    },
    MixedReceiptHistory,
    Clock(ClockError),
    Storage(CheckpointError),
}

pub struct AtomicClockPreview {
    pub would_publish: bool,
    pub outcomes: Vec<CommandOutcome<u32>>,
    pub predicted: SchedulerSnapshot,
}

pub struct PersistentClock(CommandSession);

/// A clock opened from an operator-reviewed V2 image. It advances only
/// while the published checkpoint still matches this owner's full state and
/// ordered receipt window. Use only a private directory with cooperating
/// writers; this is neither file authentication nor protection from tampering.
pub struct ReviewedPersistentClock(PersistentClock);

impl ReviewedPersistentClock {
    pub fn open(path: &Path, reviewed: &Path) -> Result<Self, ClockError> {
        let (expected, saved) = read_published_v2(reviewed)?;
        validate_backup_clock(&saved)?;
        let clock = PersistentClock::open(path)?;
        if clock.0.published_v2_bytes()? != expected {
            return Err(CheckpointError::StalePublication.into());
        }
        Ok(Self(clock))
    }

    pub fn status(&self) -> Result<SchedulerSnapshot, ClockError> {
        self.0.0.published_v2_bytes()?;
        self.0.status()
    }

    /// Confirm a retained exact command in the currently reviewed publication.
    /// Absence is inconclusive; this never acquires the writer lease or applies
    /// the command. Do not query an older in-memory copy after publication drift.
    pub fn check_receipt(
        &self,
        key: &str,
        elapsed_ms: f64,
        paused: bool,
    ) -> Result<ClockReceiptCheck, ClockReceiptCheckError> {
        use ClockReceiptCheckError as Failure;
        let (_, digest) = interval_request(elapsed_ms, paused).map_err(Failure::Clock)?;
        self.0
            .0
            .published_v2_bytes()
            .map_err(|error| Failure::Clock(ClockError::Storage(error)))?;
        map_receipt_lookup(self.0.0.lookup_receipt(key, digest))
    }

    pub fn submit(
        &mut self,
        key: &str,
        elapsed_ms: f64,
        paused: bool,
    ) -> Result<CommandOutcome<u32>, CommandError<ClockError, CheckpointError>> {
        let (elapsed, digest) =
            interval_request(elapsed_ms, paused).map_err(CommandError::Apply)?;
        let response = self.0.0.submit_cooperative_exact_v2(key, digest, |state| {
            stage_interval(state, elapsed, paused)
        })?;
        decode_receipt(response).map_err(CommandError::Apply)
    }
}

/// A private native clock opened under the same cooperative directory lease
/// as guarded atomic scripts. Keep the owner for the entire command batch.
/// Read-only inspectors do not need a lease. Callers must still exclude all
/// writers that bypass the guarded interface.
pub struct LeasedPersistentClock {
    clock: PersistentClock,
    _lease: CheckpointWriter,
}

impl LeasedPersistentClock {
    /// Acquire before reading state, and open the resolved published path.
    /// On contention, never mount, reset, or alter the checkpoint.
    pub fn open(path: &Path) -> Result<Self, ClockError> {
        let lease = CheckpointWriter::acquire(path).map_err(ClockError::Storage)?;
        let clock = PersistentClock::open(lease.path())?;
        Ok(Self {
            clock,
            _lease: lease,
        })
    }

    pub fn advance(
        &mut self,
        key: &str,
        elapsed_ms: f64,
    ) -> Result<CommandOutcome<u32>, CommandError<ClockError, CheckpointError>> {
        self.clock.advance(key, elapsed_ms)
    }

    pub fn advance_paused(
        &mut self,
        key: &str,
        elapsed_ms: f64,
    ) -> Result<CommandOutcome<u32>, CommandError<ClockError, CheckpointError>> {
        self.clock.advance_paused(key, elapsed_ms)
    }
}

impl PersistentClock {
    /// Initialize a checkpoint without replacing any existing path.
    /// Requires a private directory on a local filesystem supporting hard
    /// links, like `CommandSession::create`. The clock starts with no receipts.
    pub fn create(path: &Path, config: Config) -> Result<Self, ClockError> {
        let clock = clock_from_config(config)?;
        let session = CommandSession::create(path, encode(&clock)).map_err(ClockError::Storage)?;
        Ok(Self(session))
    }

    /// Explicitly replace the supplied checkpoint with a new clock.
    pub fn reset(path: &Path, config: Config) -> Result<Self, ClockError> {
        let clock = clock_from_config(config)?;
        save(path, &encode(&clock), &CommandReceipts::default()).map_err(ClockError::Storage)?;
        Self::open(path)
    }

    pub fn open(path: &Path) -> Result<Self, ClockError> {
        let session = CommandSession::open(path).map_err(ClockError::Storage)?;
        decode(session.state())?;
        Ok(Self(session))
    }

    /// Inspect one committed path and one explicit stage in a private,
    /// quiescent directory. Validate the V2 envelope, actual clock state and
    /// receipt format. Neither path is written, promoted or searched.
    pub fn inspect_recovery(
        committed: &Path,
        staging: &Path,
    ) -> Result<TypedRecoveryInspection, ClockError> {
        inspect_validated_recovery(committed, staging, |record| {
            validate_backup_clock(record).is_ok()
        })
        .map_err(ClockError::Storage)
    }

    /// Back up the published, CRC-checked V2 clock to an unused path.
    /// Preserves the exact source bytes and receipts. Caller must identify
    /// the committed target in a private, quiescent directory; this does not
    /// recover an orphan or promise survival across power loss.
    pub fn backup(source: &Path, destination: &Path) -> Result<(), ClockError> {
        backup_validated(source, destination, |checkpoint| {
            validate_backup_clock(checkpoint).map(drop)
        })
    }

    /// Publish an exact backup only if a verified source read matches an
    /// independently selected reviewed V2 publication, including receipts.
    /// No source is reopened for publication. The destination must be unused.
    /// This does not authenticate the reviewer or freeze future mutations.
    ///
    /// # Errors
    /// Refuses invalid clocks, a differing exact reference, or failed publication.
    pub fn backup_reviewed(
        source: &Path,
        reviewed: &Path,
        destination: &Path,
    ) -> Result<(), ClockError> {
        let (expected, reference) = read_published_v2(reviewed)?;
        validate_backup_clock(&reference)?;
        let (observed, checkpoint) = read_published_v2(source)?;
        validate_backup_clock(&checkpoint)?;
        if expected != observed {
            return Err(CheckpointError::StalePublication.into());
        }
        CommandSession::create_from_v2(destination, &observed)?;
        Ok(())
    }

    /// Compare two operator-selected published V2 clocks without modifying
    /// either. Uses the same path/envelope/application checks as backup.
    /// Receipt counts compare payload and response for shared receipt keys;
    /// absent keys may be due to eviction, not evidence of lineage.
    pub fn compare(left: &Path, right: &Path) -> Result<ClockComparison, ClockError> {
        let (left_bytes, left) = read_published_v2(left)?;
        let ls = validate_backup_clock(&left)?;
        let (right_bytes, right) = read_published_v2(right)?;
        let rs = validate_backup_clock(&right)?;
        let left_receipts = left.receipts.snapshot();
        let right_receipts = right.receipts.snapshot();
        let by_key: BTreeMap<_, _> = right_receipts
            .iter()
            .map(|receipt| (&receipt.key, receipt))
            .collect();
        let (mut matching, mut conflicting) = (0, 0);
        for receipt in &left_receipts {
            if let Some(other) = by_key.get(&receipt.key) {
                if receipt == *other {
                    matching += 1;
                } else {
                    conflicting += 1;
                }
            }
        }
        let shared = matching + conflicting;
        Ok(ClockComparison {
            exact_bytes: left_bytes == right_bytes,
            same_clock_state: left.state == right.state,
            left_ticks: ls.counters.ticks,
            right_ticks: rs.counters.ticks,
            matching_receipts: matching,
            conflicting_receipts: conflicting,
            left_only_receipts: left_receipts.len() - shared,
            right_only_receipts: right_receipts.len() - shared,
        })
    }

    /// Read validated configuration and counters from the session's last
    /// committed checkpoint. Does not advance or rewrite the clock.
    pub fn status(&self) -> Result<SchedulerSnapshot, ClockError> {
        Ok(decode(self.0.state())?.snapshot())
    }

    pub fn counters(&self) -> Result<Counters, ClockError> {
        Ok(self.status()?.counters)
    }

    /// Look up the historical result of an exact clock command in a single
    /// validated read of the operator-selected published V2 file. No command
    /// is submitted; neither clock state nor receipt order is modified.
    pub fn check_receipt(
        path: &Path,
        key: &str,
        elapsed_ms: f64,
        paused: bool,
    ) -> Result<ClockReceiptCheck, ClockReceiptCheckError> {
        use ClockReceiptCheckError as Failure;
        let (_, digest) = interval_request(elapsed_ms, paused).map_err(Failure::Clock)?;
        let (_, checkpoint) =
            read_published_v2(path).map_err(|error| Failure::Clock(error.into()))?;
        validate_backup_clock(&checkpoint).map_err(Failure::Clock)?;
        check_saved_receipt(&checkpoint, key, digest)
    }

    /// Check every request against the same typed published V2 snapshot.
    /// Preflight the complete ordered list before reading storage; return no
    /// prefix on error. No command is applied and no receipt is refreshed.
    pub fn check_receipt_list(
        path: &Path,
        requests: &[ClockReceiptQuery<'_>],
    ) -> Result<Vec<ClockReceiptCheck>, ClockReceiptListError> {
        use ClockReceiptListError as Failure;
        if requests.is_empty() || requests.len() > CLOCK_RECEIPT_QUERY_MAX {
            return Err(Failure::RowCount);
        }
        let empty = CommandReceipts::<()>::default();
        let mut digests = Vec::with_capacity(requests.len());
        for (index, request) in requests.iter().enumerate() {
            let (_, digest) =
                interval_request(request.elapsed_ms, request.paused).map_err(|error| {
                    Failure::InvalidRow {
                        index,
                        source: ClockReceiptCheckError::Clock(error),
                    }
                })?;
            // Consult an empty receipt store for the same key syntax as submit.
            empty
                .lookup(request.key, digest)
                .map_err(|error| Failure::InvalidRow {
                    index,
                    source: ClockReceiptCheckError::Receipt(error),
                })?;
            digests.push(digest);
        }
        let (_, checkpoint) =
            read_published_v2(path).map_err(|error| Failure::Clock(error.into()))?;
        validate_backup_clock(&checkpoint).map_err(Failure::Clock)?;
        requests
            .iter()
            .zip(digests)
            .enumerate()
            .map(|(index, (request, digest))| {
                check_saved_receipt(&checkpoint, request.key, digest)
                    .map_err(|source| Failure::InvalidRow { index, source })
            })
            .collect()
    }

    /// Advance or replay one bounded script under the directory's writer
    /// lease. On failure it publishes neither a prefix nor its receipts.
    /// All rows must be new or all must have an exact retained receipt;
    /// mixed or conflicting history is refused rather than guessed. An
    /// all-retained result does not attest those rows originally formed
    /// one batch. The caller must use cooperative writers on a private
    /// local filesystem and must not remove the lock sidecar.
    pub fn apply_atomic_script(
        path: &Path,
        rows: &[ClockReceiptQuery<'_>],
    ) -> Result<Vec<CommandOutcome<u32>>, AtomicClockScriptError> {
        use AtomicClockScriptError as Failure;
        let requests = atomic_requests(rows)?;
        let mut writer = CheckpointWriter::acquire(path).map_err(Failure::Storage)?;
        writer
            .update(|checkpoint| {
                let prediction = stage_atomic_script(checkpoint, rows, requests)?;
                if prediction.would_publish {
                    Ok(CheckpointChange::Replace(prediction.outcomes))
                } else {
                    Ok(CheckpointChange::Keep(prediction.outcomes))
                }
            })
            .map_err(|error| match error {
                CheckpointUpdateError::Checkpoint(error) => Failure::Storage(error),
                CheckpointUpdateError::Apply(error) => error,
            })
    }

    /// Predict the same script from one published V2 snapshot. This never
    /// opens a writer lease or claims a key, and the checkpoint can change
    /// before a subsequent apply. The snapshot is not a reservation.
    pub fn preview_atomic_script(
        path: &Path,
        rows: &[ClockReceiptQuery<'_>],
    ) -> Result<AtomicClockPreview, AtomicClockScriptError> {
        let requests = atomic_requests(rows)?;
        let (_, mut checkpoint) =
            read_published_v2(path).map_err(AtomicClockScriptError::Storage)?;
        stage_atomic_script(&mut checkpoint, rows, requests)
    }

    /// Advance the scheduling model by a caller-supplied duration only, not
    /// OS time. No simulation-world ticks are performed by this clock alone.
    /// The fixed command namespace plus binary duration form an injective
    /// receipt fingerprint, with both IEEE zero encodings normalized.
    pub fn advance(
        &mut self,
        key: &str,
        elapsed_ms: f64,
    ) -> Result<CommandOutcome<u32>, CommandError<ClockError, CheckpointError>> {
        self.submit_interval(key, elapsed_ms, false)
    }

    /// Discard this paused interval without consuming existing tick debt.
    /// A pause records a zero-tick batch and does not add gap events or
    /// abandoned time. This differs from the in-memory scheduler's
    /// `freeze` operation, which also clears its accumulated debt.
    pub fn advance_paused(
        &mut self,
        key: &str,
        elapsed_ms: f64,
    ) -> Result<CommandOutcome<u32>, CommandError<ClockError, CheckpointError>> {
        self.submit_interval(key, elapsed_ms, true)
    }

    fn submit_interval(
        &mut self,
        key: &str,
        elapsed_ms: f64,
        paused: bool,
    ) -> Result<CommandOutcome<u32>, CommandError<ClockError, CheckpointError>> {
        let (elapsed_ms, digest) =
            interval_request(elapsed_ms, paused).map_err(CommandError::Apply)?;
        let reply = self.0.submit(key, digest, |state| {
            stage_interval(state, elapsed_ms, paused)
        })?;
        decode_receipt(reply).map_err(CommandError::Apply)
    }
}

fn atomic_requests(
    rows: &[ClockReceiptQuery<'_>],
) -> Result<Vec<(f64, CommandDigest)>, AtomicClockScriptError> {
    use AtomicClockScriptError as Failure;
    if rows.is_empty() || rows.len() > CLOCK_ATOMIC_SCRIPT_MAX {
        return Err(Failure::RowCount);
    }
    let mut keys = BTreeSet::new();
    let mut requests = Vec::with_capacity(rows.len());
    let empty = CommandReceipts::<Vec<u8>>::default();
    for (index, row) in rows.iter().enumerate() {
        let at = |source| Failure::InvalidRow { index, source };
        let (elapsed, digest) = interval_request(row.elapsed_ms, row.paused)
            .map_err(|error| at(CommandError::Apply(error)))?;
        empty
            .lookup(row.key, digest)
            .map_err(|error| at(CommandError::Receipt(error)))?;
        if !keys.insert(row.key) {
            return Err(Failure::DuplicateKey { index });
        }
        requests.push((elapsed, digest));
    }
    Ok(requests)
}

fn stage_atomic_script(
    checkpoint: &mut CommandCheckpoint,
    rows: &[ClockReceiptQuery<'_>],
    requests: Vec<(f64, CommandDigest)>,
) -> Result<AtomicClockPreview, AtomicClockScriptError> {
    use AtomicClockScriptError as Failure;
    validate_backup_clock(checkpoint).map_err(Failure::Clock)?;
    let mut retained = 0;
    for (index, (row, (_, digest))) in rows.iter().zip(&requests).enumerate() {
        retained += usize::from(
            checkpoint
                .receipts
                .lookup(row.key, *digest)
                .map_err(|error| Failure::InvalidRow {
                    index,
                    source: CommandError::Receipt(error),
                })?
                .is_some(),
        );
    }
    if retained != 0 && retained != rows.len() {
        return Err(Failure::MixedReceiptHistory);
    }
    let mut result = Vec::with_capacity(rows.len());
    for (index, (row, (elapsed, digest))) in rows.iter().zip(requests).enumerate() {
        let outcome = command_transaction::execute(
            &mut checkpoint.state,
            &mut checkpoint.receipts,
            row.key,
            digest,
            |state| stage_interval(state, elapsed, row.paused),
            // The lease owns the one publication for the complete batch.
            |_, _| Ok::<(), Infallible>(()),
        )
        .map_err(|source| Failure::InvalidRow { index, source })?;
        let outcome = decode_receipt(outcome).map_err(|error| Failure::InvalidRow {
            index,
            source: CommandError::Apply(error),
        })?;
        result.push(outcome);
    }
    let predicted = decode(&checkpoint.state)
        .map_err(Failure::Clock)?
        .snapshot();
    Ok(AtomicClockPreview {
        would_publish: retained == 0,
        outcomes: result,
        predicted,
    })
}

fn stage_interval(
    state: &mut Vec<u8>,
    elapsed_ms: f64,
    paused: bool,
) -> Result<Vec<u8>, ClockError> {
    let mut clock = decode(state)?;
    let ticks = if paused {
        let counters = Counters {
            last_batch: 0,
            ..clock.checkpoint()
        };
        clock
            .restore_checkpoint(counters, 0.0)
            .map_err(ClockError::Scheduler)?;
        0
    } else {
        clock
            .advance(elapsed_ms, false, |_| {})
            .map_err(ClockError::Scheduler)?
    };
    *state = encode(&clock);
    Ok(ticks.to_le_bytes().to_vec())
}

fn decode_receipt(reply: CommandOutcome<Vec<u8>>) -> Result<CommandOutcome<u32>, ClockError> {
    let decode_result = |bytes: Vec<u8>| {
        <[u8; 4]>::try_from(bytes)
            .map(u32::from_le_bytes)
            .map_err(|_| ClockError::InvalidState)
    };
    match reply {
        CommandOutcome::Applied(bytes) => Ok(CommandOutcome::Applied(decode_result(bytes)?)),
        CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(decode_result(bytes)?)),
    }
}

fn check_saved_receipt(
    checkpoint: &CommandCheckpoint,
    key: &str,
    digest: CommandDigest,
) -> Result<ClockReceiptCheck, ClockReceiptCheckError> {
    map_receipt_lookup(
        checkpoint
            .receipts
            .lookup(key, digest)
            .map(|v| v.map(Vec::as_slice)),
    )
}

fn map_receipt_lookup(
    result: Result<Option<&[u8]>, ReceiptError>,
) -> Result<ClockReceiptCheck, ClockReceiptCheckError> {
    use ClockReceiptCheckError as Failure;
    match result {
        Ok(Some(bytes)) => {
            let ticks = <[u8; 4]>::try_from(bytes)
                .map(u32::from_le_bytes)
                .map_err(|_| Failure::Clock(ClockError::InvalidState))?;
            Ok(ClockReceiptCheck::Matched { ticks })
        }
        Ok(None) => Ok(ClockReceiptCheck::UnknownOrEvicted),
        Err(ReceiptError::ConflictingPayload) => Ok(ClockReceiptCheck::Conflict),
        Err(error) => Err(Failure::Receipt(error)),
    }
}

fn interval_request(elapsed_ms: f64, paused: bool) -> Result<(f64, CommandDigest), ClockError> {
    if !elapsed_ms.is_finite() || elapsed_ms < 0.0 {
        return Err(ClockError::Scheduler(Error::InvalidTimestamp));
    }
    let elapsed_ms = if elapsed_ms == 0.0 { 0.0 } else { elapsed_ms };
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(MAGIC);
    digest[8..16].copy_from_slice(&elapsed_ms.to_le_bytes());
    // Original advance receipts used zero for all remaining bytes.
    digest[16] = u8::from(paused);
    Ok((elapsed_ms, digest))
}

fn validate_backup_clock(checkpoint: &CommandCheckpoint) -> Result<SchedulerSnapshot, ClockError> {
    let snapshot = decode(&checkpoint.state)?.snapshot();
    for receipt in checkpoint.receipts.snapshot() {
        let elapsed = f64::from_le_bytes(
            receipt.digest[8..16]
                .try_into()
                .expect("fixed digest width"),
        );
        let ticks = <[u8; 4]>::try_from(receipt.response.as_slice())
            .map(u32::from_le_bytes)
            .map_err(|_| ClockError::InvalidState)?;
        if &receipt.digest[..8] != MAGIC
            || !elapsed.is_finite()
            || elapsed.to_bits() >> 63 != 0
            || receipt.digest[16] > 1
            || receipt.digest[17..] != [0; 15]
            || ticks > snapshot.config.max_catch_up
            || (receipt.digest[16] == 1 && ticks != 0)
        {
            return Err(ClockError::InvalidState);
        }
    }
    Ok(snapshot)
}

pub(crate) fn encode(clock: &Scheduler) -> Vec<u8> {
    let v = clock.snapshot();
    let c = v.config;
    let s = v.counters;
    [
        MAGIC.as_slice(),
        &c.tick_ms.to_le_bytes(),
        &c.max_catch_up.to_le_bytes(),
        &c.max_gap_ms.to_le_bytes(),
        &c.max_debt_ms.to_le_bytes(),
        &s.ticks.to_le_bytes(),
        &s.last_batch.to_le_bytes(),
        &s.debt_ms.to_le_bytes(),
        &s.dropped_ms.to_le_bytes(),
        &s.gap_events.to_le_bytes(),
        &s.catch_up_events.to_le_bytes(),
    ]
    .concat()
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Scheduler, ClockError> {
    let mut bytes = bytes.strip_prefix(MAGIC).ok_or(ClockError::InvalidState)?;
    fn field<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], ClockError> {
        let (value, rest) = bytes.split_first_chunk().ok_or(ClockError::InvalidState)?;
        *bytes = rest;
        Ok(*value)
    }
    let config = Config {
        tick_ms: f64::from_le_bytes(field(&mut bytes)?),
        max_catch_up: u32::from_le_bytes(field(&mut bytes)?),
        max_gap_ms: f64::from_le_bytes(field(&mut bytes)?),
        max_debt_ms: f64::from_le_bytes(field(&mut bytes)?),
    };
    let counters = Counters {
        ticks: u64::from_le_bytes(field(&mut bytes)?),
        last_batch: u32::from_le_bytes(field(&mut bytes)?),
        debt_ms: f64::from_le_bytes(field(&mut bytes)?),
        dropped_ms: f64::from_le_bytes(field(&mut bytes)?),
        gap_events: u64::from_le_bytes(field(&mut bytes)?),
        catch_up_events: u64::from_le_bytes(field(&mut bytes)?),
    };
    if !bytes.is_empty() {
        return Err(ClockError::InvalidState);
    }
    let mut scheduler = clock_from_config(config)?;
    scheduler
        .restore_checkpoint(counters, 0.0)
        .map_err(ClockError::Scheduler)?;
    Ok(scheduler)
}

pub(crate) fn clock_from_config(config: Config) -> Result<Scheduler, ClockError> {
    if config.max_catch_up > MAX_CATCH_UP {
        return Err(ClockError::Scheduler(Error::InvalidConfig));
    }
    Scheduler::with_sample_window(config, 1).map_err(ClockError::Scheduler)
}

mod reviewed_script;
pub use reviewed_script::{ReviewedClockScript, ReviewedScriptError, ReviewedScriptMatch};
