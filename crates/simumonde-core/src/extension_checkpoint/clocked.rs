//! One receipted native owner for a deterministic clock and neutral extensions.
use super::{
    Error, ExtensionConverter, ExtensionPhaseError, ExtensionProcessor, ExtensionSchema,
    ExtensionSection, ExtensionSnapshot, ExtensionSpec, ExtensionStep, ExtensionUpgradeError,
    decode, encode, ensure_vacant, locate, manifest, plan_converters, plan_processors,
    published_path, stage_converters, stage_processors_at, stage_sections,
};
use crate::{
    command_checkpoint::{
        self, CheckpointError, CheckpointWriter, CommandCheckpoint, CommandSession,
        TypedRecoveryInspection,
    },
    command_receipts::{CommandDigest, CommandReceipts, RECEIPT_LIMIT, ReceiptError},
    command_transaction::{CommandError, CommandOutcome},
    render_frame::{ClockedObservation, FrameError, ObservationFrame, ObservedAgent},
    scheduler::{AdvanceTransactionError, Config, Counters, SchedulerSnapshot},
    scheduler_checkpoint::{self, ClockError},
};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMEXCT01";
const MIGRATED: &[u8; 8] = b"SMEXCM01";
const REQUEST: &[u8; 8] = b"SMEXCQ01";
const EDIT_REQUEST: &[u8; 8] = b"SMEXCE01";

#[derive(Clone, Copy, Debug)]
pub struct ClockedExtensionCommand<'a> {
    pub key: &'a str,
    pub phase_id: u32,
    pub expected_revision: u64,
    pub elapsed_ms: f64,
    pub paused: bool,
}

/// A validated prospective checkpoint and its native receipt result.
pub struct ClockedSnapshotDerivation {
    pub bytes: Vec<u8>,
    pub outcome: CommandOutcome<ClockedExtensionReceipt>,
}

/// A host-defined edit to one registered neutral section at a fixed clock frontier.
/// Operation and argument must identify the complete behavior of the trusted edit.
#[derive(Clone, Copy, Debug)]
pub struct ClockedSectionEdit<'a> {
    pub key: &'a str,
    pub phase_id: u32,
    pub expected_revision: u64,
    pub schema: ExtensionSchema,
    pub operation: std::num::NonZeroU16,
    pub argument: u64,
}

/// A prospective fixed-clock edit with its exact retained result.
pub struct ClockedSectionEditDerivation {
    pub bytes: Vec<u8>,
    pub outcome: CommandOutcome<ClockedSectionEditReceipt>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockedSectionEditReceipt {
    pub revision: u64,
    pub clock_ticks: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockedExtensionReceipt {
    pub revision: u64,
    pub clock_ticks: u64,
    pub batch: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClockedSectionEditCheck {
    Matched(ClockedSectionEditReceipt),
    Conflict,
    UnknownOrEvicted,
}

pub struct ClockedSectionEditBatch {
    pub published_revision: u64,
    pub clock_ticks: u64,
    pub checks: Vec<ClockedSectionEditCheck>,
}

/// Result of an exact query against the typed retained command history.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClockedExtensionReceiptCheck {
    Matched(ClockedExtensionReceipt),
    Conflict,
    /// Never submitted and already evicted cannot be distinguished.
    UnknownOrEvicted,
}

/// Maximum exact commands that may be inspected in one published snapshot.
pub const MAX_CLOCKED_RECEIPT_QUERIES: usize = 32;

/// Ordered answers from one committed revision; no checkpoint bytes exposed.
pub struct ClockedExtensionReceiptBatch {
    pub published_revision: u64,
    pub clock_ticks: u64,
    pub checks: Vec<ClockedExtensionReceiptCheck>,
}

/// A preview never publishes and need not be committed later. On replay
/// its receipt may be older than the current state it describes.
pub struct ClockedExecutionPreview {
    pub receipt: ClockedExtensionReceipt,
    pub would_publish: bool,
    pub state_revision: u64,
    pub clock: SchedulerSnapshot,
    specs: Vec<ExtensionSpec>,
    sections: Vec<Vec<u8>>,
}

impl ClockedExecutionPreview {
    pub fn get(&self, schema: ExtensionSchema) -> Option<&[u8]> {
        let index = locate(&self.specs, schema.namespace).ok()?;
        (self.specs[index].schema.version == schema.version)
            .then(|| self.sections[index].as_slice())
    }
}

/// Read-only comparison of validated committed neutral execution states.
///
/// Equality here is not byte identity of the checkpoint envelope, equality
/// of receipt histories, or proof that two trusted callbacks behave alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockedExecutionComparison {
    pub same_profile: bool,
    pub same_clock_frontier: bool,
    pub same_clock_diagnostics: bool,
    pub same_sections: bool,
    pub same_execution_state: bool,
    pub left_revision: u64,
    pub right_revision: u64,
}

/// Checkpoint-byte equality and execution-state equality answer different
/// operator questions. Neither establishes the provenance of either file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockedPublicationComparison {
    pub execution: ClockedExecutionComparison,
    pub same_publication_bytes: bool,
}

#[derive(Debug)]
pub enum ClockedExtensionError<E> {
    Checkpoint(Error),
    Phase(ExtensionPhaseError<E>),
    Receipt(ReceiptError),
    Clock(ClockError),
    WrongPhase,
    StaleOwner,
    StaleRevision,
    RevisionExhausted,
    InvalidReceipt,
    InvalidReceiptQuery,
    RejectedApplicationState,
}

impl<E> From<Error> for ClockedExtensionError<E> {
    fn from(error: Error) -> Self {
        Self::Checkpoint(error)
    }
}
impl<E> From<CheckpointError> for ClockedExtensionError<E> {
    fn from(error: CheckpointError) -> Self {
        Self::Checkpoint(error.into())
    }
}
impl<E> From<ClockError> for ClockedExtensionError<E> {
    fn from(error: ClockError) -> Self {
        Self::Clock(error)
    }
}

#[derive(Debug)]
pub enum ClockedExtensionUpgradeError<E> {
    Clocked(ClockedExtensionError<E>),
    Sections(ExtensionUpgradeError<E>),
    /// The new approved phase generation must strictly exceed the old one.
    NonIncreasingPhase,
}

impl<E> From<ClockedExtensionError<E>> for ClockedExtensionUpgradeError<E> {
    fn from(error: ClockedExtensionError<E>) -> Self {
        Self::Clocked(error)
    }
}
impl<E> From<ExtensionUpgradeError<E>> for ClockedExtensionUpgradeError<E> {
    fn from(error: ExtensionUpgradeError<E>) -> Self {
        Self::Sections(error)
    }
}

/// The planner preserves the registered namespaces; it does not add or
/// remove sections. Unchanged schemas retain their exact committed payloads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClockedUpgradeDisposition {
    Kept,
    Converted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClockedUpgradeSection {
    pub schema: ExtensionSchema,
    pub disposition: ClockedUpgradeDisposition,
}

/// Validated migration rehearsal without section bytes or retained receipts.
#[derive(Clone, Debug)]
pub struct ClockedUpgradePreview {
    pub target_phase: u32,
    pub next_revision: u64,
    pub clock: SchedulerSnapshot,
    pub sections: Vec<ClockedUpgradeSection>,
}

struct StagedUpgrade<'a, E> {
    specs: Vec<ExtensionSpec>,
    plan: Vec<Option<&'a ExtensionProcessor<E>>>,
    mask: u32,
    sections: Vec<Vec<u8>>,
    state: Vec<u8>,
}

#[derive(Debug)]
pub enum ClockedObservationError<E> {
    Owner(ClockedExtensionError<E>),
    Frame(FrameError),
}

/// The phase ID binds trusted host behavior. Change it on incompatible
/// behavioral changes. Registrations and source files do not execute code.
pub struct ClockedExtensionCheckpoint<'a, E> {
    session: CommandSession,
    specs: Vec<ExtensionSpec>,
    plan: Vec<Option<&'a ExtensionProcessor<E>>>,
    phase: u32,
    mask: u32,
    revision: u64,
    clock: Vec<u8>,
    origin_clock: Option<Vec<u8>>,
    sections: Vec<Vec<u8>>,
}

impl<'a, E> ClockedExtensionCheckpoint<'a, E> {
    pub fn create(
        path: &Path,
        specs: &[ExtensionSpec],
        sections: &[ExtensionSection<'_>],
        phase: u32,
        processors: &'a [ExtensionProcessor<E>],
        config: Config,
    ) -> Result<Self, ClockedExtensionError<E>> {
        let path = published_path(path)?;
        let specs = manifest(specs)?;
        let plan = plan_processors(&specs, processors)?;
        let mask = participant_mask(phase, &plan)?;
        let sections = stage_sections(&specs, sections)?;
        let clock = scheduler_checkpoint::encode(&scheduler_checkpoint::clock_from_config(config)?);
        let state = pack(phase, mask, 0, &clock, None, encode(&specs, &sections)?);
        let session = CommandSession::create(&path, state)?;
        Ok(Self {
            session,
            specs,
            plan,
            phase,
            mask,
            revision: 0,
            clock,
            origin_clock: None,
            sections,
        })
    }

    /// Reopen only an explicitly clocked native checkpoint. Plain and
    /// merely receipted extension files are not implicitly converted.
    pub fn open(
        path: &Path,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &'a [ExtensionProcessor<E>],
    ) -> Result<Self, ClockedExtensionError<E>> {
        let path = published_path(path)?;
        let specs = manifest(specs)?;
        let plan = plan_processors(&specs, processors)?;
        let mask = participant_mask(phase, &plan)?;
        let (_, candidate) = command_checkpoint::read_published_v2(&path)?;
        let decoded = decode_clocked_record(&candidate, &specs, phase, mask)?;
        let session = CommandSession::open(&path)?;
        if !session.matches_checkpoint(&candidate)? {
            return Err(ClockedExtensionError::StaleOwner);
        }
        Ok(Self {
            session,
            specs,
            plan,
            phase,
            mask,
            revision: decoded.revision,
            clock: decoded.clock.to_vec(),
            origin_clock: decoded.origin_clock.map(<[u8]>::to_vec),
            sections: decoded.sections,
        })
    }

    /// Read-only diagnosis of one known publication and one explicit stage.
    ///
    /// Both records use the same phase, section, clock and retained-history
    /// validation as open. An intact stage is never promoted or authoritative;
    /// use this in a private, quiescent directory.
    pub fn inspect_recovery(
        committed: &Path,
        staging: &Path,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
    ) -> Result<TypedRecoveryInspection, ClockedExtensionError<E>> {
        Self::inspect_recovery_checked(committed, staging, specs, phase, processors, |_, _| true)
    }

    /// The caller can require a pure invariant relating the decoded clock
    /// and its decoded sections. It sees neither stage paths nor receipts
    /// and cannot change the authority; the view has no active tick.
    pub fn inspect_recovery_checked(
        committed: &Path,
        staging: &Path,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        validate: impl Fn(SchedulerSnapshot, ExtensionSnapshot<'_>) -> bool,
    ) -> Result<TypedRecoveryInspection, ClockedExtensionError<E>> {
        let path = published_path(committed)?;
        let specs = manifest(specs)?;
        let mask = participant_mask(phase, &plan_processors(&specs, processors)?)?;
        Ok(command_checkpoint::inspect_validated_recovery(
            &path,
            staging,
            |record| {
                decode_clocked_record::<E>(record, &specs, phase, mask).is_ok_and(|decoded| {
                    validate(
                        decoded.snapshot,
                        ExtensionSnapshot {
                            specs: &specs,
                            sections: &decoded.sections,
                            step: None,
                        },
                    )
                })
            },
        )?)
    }

    /// Copy the exact validated V2 publication to a new unused path.
    ///
    /// The clock, sections, phase, revision and retained receipts are copied
    /// together from the single verified source read. Schema validation runs,
    /// but no simulation processor executes and the clock does not advance.
    /// This does not select or promote a recovery staging file, establish
    /// provenance, or synchronize separate owners after the copy.
    pub fn backup(
        source: &Path,
        destination: &Path,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
    ) -> Result<(), ClockedExtensionError<E>> {
        Self::backup_checked(source, destination, specs, phase, processors, |_, _| true)
    }

    /// Enforce a pure clock-section invariant on the very bytes backed up.
    /// No processor runs, and a rejected invariant publishes no destination.
    pub fn backup_checked(
        source: &Path,
        destination: &Path,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        validate: impl FnOnce(SchedulerSnapshot, ExtensionSnapshot<'_>) -> bool,
    ) -> Result<(), ClockedExtensionError<E>> {
        let source = published_path(source)?;
        let destination = published_path(destination)?;
        let specs = manifest(specs)?;
        let mask = participant_mask(phase, &plan_processors(&specs, processors)?)?;
        command_checkpoint::backup_validated(&source, &destination, |record| {
            let decoded = decode_clocked_record::<E>(record, &specs, phase, mask)?;
            if !validate(
                decoded.snapshot,
                ExtensionSnapshot {
                    specs: &specs,
                    sections: &decoded.sections,
                    step: None,
                },
            ) {
                return Err(ClockedExtensionError::RejectedApplicationState);
            }
            Ok(())
        })
    }

    /// Export the exact published V2 snapshot of this owner, with its ordered
    /// receipt window. Refuse a stale owner instead of exporting its cached state.
    /// This is a read of one publication, not a lease on future changes.
    pub fn export_snapshot(&self) -> Result<Vec<u8>, ClockedExtensionError<E>> {
        self.current_publication()
    }

    /// Receive a caller-selected V2 snapshot in a new location without reopening
    /// the sender's file. The phase, clock, sections and retained receipts are
    /// validated before publication. No processors run and no file is overwritten.
    ///
    /// The caller must establish provenance and decide which revision is
    /// authoritative before calling. This never selects a recovery stage or
    /// qualifies recovery after loss of power.
    pub fn receive_snapshot(
        destination: &Path,
        bytes: &[u8],
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &'a [ExtensionProcessor<E>],
    ) -> Result<Self, ClockedExtensionError<E>> {
        Self::receive_snapshot_checked(destination, bytes, specs, phase, processors, |_, _, _| true)
    }

    /// Enforce the caller's authority frontier and host invariants on the same
    /// immutable snapshot to be installed. The callback sees only validated
    /// data; a rejection does not publish or alter any checkpoint.
    pub fn receive_snapshot_checked(
        destination: &Path,
        bytes: &[u8],
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &'a [ExtensionProcessor<E>],
        accept: impl FnOnce(u64, SchedulerSnapshot, ExtensionSnapshot<'_>) -> bool,
    ) -> Result<Self, ClockedExtensionError<E>> {
        let path = published_path(destination)?;
        let specs = manifest(specs)?;
        let plan = plan_processors(&specs, processors)?;
        let mask = participant_mask(phase, &plan)?;
        let record = command_checkpoint::decode_v2(bytes)?;
        let decoded = decode_clocked_record(&record, &specs, phase, mask)?;
        if !accept(
            decoded.revision,
            decoded.snapshot,
            ExtensionSnapshot {
                specs: &specs,
                sections: &decoded.sections,
                step: None,
            },
        ) {
            return Err(ClockedExtensionError::RejectedApplicationState);
        }
        let session = CommandSession::create_from_v2(&path, bytes)?;
        Ok(Self {
            session,
            specs,
            plan,
            phase,
            mask,
            revision: decoded.revision,
            clock: decoded.clock.to_vec(),
            origin_clock: decoded.origin_clock.map(<[u8]>::to_vec),
            sections: decoded.sections,
        })
    }

    /// Inspect a caller-owned V2 snapshot without opening a session or running a processor.
    /// The callback sees only the validated revision, clock and extension sections.
    pub fn inspect_snapshot<R>(
        bytes: &[u8],
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        inspect: impl FnOnce(u64, SchedulerSnapshot, ExtensionSnapshot<'_>) -> R,
    ) -> Result<R, ClockedExtensionError<E>> {
        let specs = manifest(specs)?;
        let mask = participant_mask(phase, &plan_processors(&specs, processors)?)?;
        let record = command_checkpoint::decode_v2(bytes)?;
        let decoded = decode_clocked_record::<E>(&record, &specs, phase, mask)?;
        Ok(inspect(
            decoded.revision,
            decoded.snapshot,
            ExtensionSnapshot {
                specs: &specs,
                sections: &decoded.sections,
                step: None,
            },
        ))
    }

    /// Derive a receipted V2 successor from immutable checkpoint bytes.
    /// The caller validates both frontiers and chooses how to publish.
    /// No filesystem operation takes place here.
    pub fn derive_snapshot_checked(
        bytes: &[u8],
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        command: ClockedExtensionCommand<'_>,
        accept: impl Fn(u64, SchedulerSnapshot, ExtensionSnapshot<'_>) -> bool,
    ) -> Result<ClockedSnapshotDerivation, ClockedExtensionError<E>> {
        let specs = manifest(specs)?;
        let plan = plan_processors(&specs, processors)?;
        let mask = participant_mask(phase, &plan)?;
        let (duration, digest) = command_request(phase, command)?;
        let mut record = command_checkpoint::decode_v2(bytes)?;
        let decoded = decode_clocked_record(&record, &specs, phase, mask)?;
        if !accept(
            decoded.revision,
            decoded.snapshot,
            ExtensionSnapshot {
                specs: &specs,
                sections: &decoded.sections,
                step: None,
            },
        ) {
            return Err(ClockedExtensionError::RejectedApplicationState);
        }
        let retained = record
            .receipts
            .lookup(command.key, digest)
            .map_err(ClockedExtensionError::Receipt)?;
        if let Some(raw) = retained {
            let receipt = read_reply(raw).ok_or(ClockedExtensionError::InvalidReceipt)?;
            return Ok(ClockedSnapshotDerivation {
                bytes: bytes.to_vec(),
                outcome: CommandOutcome::Replayed(receipt),
            });
        }
        if command.expected_revision != decoded.revision {
            return Err(ClockedExtensionError::StaleRevision);
        }
        let revision = decoded
            .revision
            .checked_add(1)
            .ok_or(ClockedExtensionError::RevisionExhausted)?;
        let staged = stage_interval(
            decoded.clock,
            &decoded.sections,
            &specs,
            &plan,
            duration,
            command.paused,
            revision,
        )?;
        if !accept(
            revision,
            staged.clock.snapshot(),
            ExtensionSnapshot {
                specs: &specs,
                sections: &staged.sections,
                step: None,
            },
        ) {
            return Err(ClockedExtensionError::RejectedApplicationState);
        }
        record.state = pack(
            phase,
            mask,
            revision,
            &scheduler_checkpoint::encode(&staged.clock),
            decoded.origin_clock,
            encode(&specs, &staged.sections)?,
        );
        record
            .receipts
            .record_success(command.key, digest, reply_bytes(staged.receipt))
            .map_err(ClockedExtensionError::Receipt)?;
        Ok(ClockedSnapshotDerivation {
            bytes: command_checkpoint::encode_v2(&record)?,
            outcome: CommandOutcome::Applied(staged.receipt),
        })
    }

    /// Derive the same fixed-clock section edit as the live owner from a V2
    /// checkpoint in memory. The trusted application validates both frontiers.
    /// No filesystem operation, scheduler step, or unused section is edited.
    pub fn derive_section_edit_checked(
        bytes: &[u8],
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        command: ClockedSectionEdit<'_>,
        accept: impl Fn(u64, SchedulerSnapshot, ExtensionSnapshot<'_>) -> bool,
        update: impl FnOnce(&[u8]) -> Result<Vec<u8>, ClockedExtensionError<E>>,
    ) -> Result<ClockedSectionEditDerivation, ClockedExtensionError<E>> {
        use ClockedExtensionError as Failure;
        let specs = manifest(specs)?;
        let mask = participant_mask(phase, &plan_processors(&specs, processors)?)?;
        let (index, digest) = exact_edit_request(&specs, phase, command)?;
        let mut record = command_checkpoint::decode_v2(bytes)?;
        let decoded = decode_clocked_record(&record, &specs, phase, mask)?;
        if !accept(
            decoded.revision,
            decoded.snapshot,
            ExtensionSnapshot {
                specs: &specs,
                sections: &decoded.sections,
                step: None,
            },
        ) {
            return Err(Failure::RejectedApplicationState);
        }
        if let Some(raw) = record
            .receipts
            .lookup(command.key, digest)
            .map_err(Failure::Receipt)?
        {
            let receipt = read_reply(raw).ok_or(Failure::InvalidReceipt)?;
            return Ok(ClockedSectionEditDerivation {
                bytes: bytes.to_vec(),
                outcome: CommandOutcome::Replayed(ClockedSectionEditReceipt {
                    revision: receipt.revision,
                    clock_ticks: receipt.clock_ticks,
                }),
            });
        }
        if decoded.revision != command.expected_revision {
            return Err(Failure::StaleRevision);
        }
        let revision = decoded
            .revision
            .checked_add(1)
            .ok_or(Failure::RevisionExhausted)?;
        let mut sections = decoded.sections;
        sections[index] = update(&sections[index])?;
        super::validate_payload(specs[index], command.schema.version, &sections[index])?;
        if !accept(
            revision,
            decoded.snapshot,
            ExtensionSnapshot {
                specs: &specs,
                sections: &sections,
                step: None,
            },
        ) {
            return Err(Failure::RejectedApplicationState);
        }
        let receipt = ClockedExtensionReceipt {
            revision,
            clock_ticks: decoded.snapshot.counters.ticks,
            batch: decoded.snapshot.counters.last_batch,
        };
        record.state = pack(
            phase,
            mask,
            revision,
            decoded.clock,
            decoded.origin_clock,
            encode(&specs, &sections)?,
        );
        record
            .receipts
            .record_success(command.key, digest, reply_bytes(receipt))
            .map_err(Failure::Receipt)?;
        Ok(ClockedSectionEditDerivation {
            bytes: command_checkpoint::encode_v2(&record)?,
            outcome: CommandOutcome::Applied(ClockedSectionEditReceipt {
                revision,
                clock_ticks: receipt.clock_ticks,
            }),
        })
    }

    /// Project rows from a validated, caller-owned checkpoint, with no live
    /// session or filesystem dependency. The clock, phase and revision come
    /// from the same immutable snapshot; the host selects only its rows.
    pub fn observe_snapshot(
        bytes: &[u8],
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        project: impl FnOnce(
            SchedulerSnapshot,
            ExtensionSnapshot<'_>,
        ) -> Result<Vec<ObservedAgent>, ClockedExtensionError<E>>,
    ) -> Result<ClockedObservation, ClockedObservationError<E>> {
        Self::inspect_snapshot(
            bytes,
            specs,
            phase,
            processors,
            |revision, clock, sections| {
                let frame = ObservationFrame {
                    tick: clock.counters.ticks,
                    time_seconds: clock.counters.ticks as f64 * (clock.config.tick_ms / 1000.0),
                    agents: project(clock, sections).map_err(ClockedObservationError::Owner)?,
                };
                ClockedObservation::checked(phase, revision, frame)
                    .map_err(ClockedObservationError::Frame)
            },
        )
        .map_err(ClockedObservationError::Owner)?
    }

    /// Query one exact command against a single fully validated published V2
    /// checkpoint. No processor runs, no timestamp is advanced and no
    /// receipt is refreshed. An old expected revision is valid for lookup.
    pub fn check_receipt(
        path: &Path,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        command: ClockedExtensionCommand<'_>,
    ) -> Result<ClockedExtensionReceiptCheck, ClockedExtensionError<E>> {
        let mut batch =
            Self::check_receipts_checked(path, specs, phase, processors, &[command], |_, _| true)?;
        Ok(batch.checks.pop().expect("singleton query"))
    }

    /// Check exact commands against a single committed revision. Fully validate
    /// the decoded clock and sections before reporting any result. Only the
    /// supplied validator runs; no simulation processor or writer is entered.
    pub fn check_receipts_checked(
        path: &Path,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        commands: &[ClockedExtensionCommand<'_>],
        validate: impl FnOnce(SchedulerSnapshot, ExtensionSnapshot<'_>) -> bool,
    ) -> Result<ClockedExtensionReceiptBatch, ClockedExtensionError<E>> {
        if !(1..=MAX_CLOCKED_RECEIPT_QUERIES).contains(&commands.len()) {
            return Err(ClockedExtensionError::InvalidReceiptQuery);
        }
        let requests: Vec<_> = commands
            .iter()
            .map(|&command| Ok((command.key, command_request(phase, command)?.1)))
            .collect::<Result<_, ClockedExtensionError<E>>>()?;
        let specs = manifest(specs)?;
        Self::check_requests(path, &specs, phase, processors, requests, validate)
    }

    /// Check same-clock edit receipts on one validated publication without
    /// entering a writer or calling either the scheduler or an edit closure.
    pub fn check_edits_checked(
        path: &Path,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        commands: &[ClockedSectionEdit<'_>],
        validate: impl FnOnce(SchedulerSnapshot, ExtensionSnapshot<'_>) -> bool,
    ) -> Result<ClockedSectionEditBatch, ClockedExtensionError<E>> {
        if !(1..=MAX_CLOCKED_RECEIPT_QUERIES).contains(&commands.len()) {
            return Err(ClockedExtensionError::InvalidReceiptQuery);
        }
        let specs = manifest(specs)?;
        let requests = commands
            .iter()
            .map(|&command| {
                let (_, digest) = exact_edit_request(&specs, phase, command)?;
                Ok((command.key, digest))
            })
            .collect::<Result<_, ClockedExtensionError<E>>>()?;
        let batch = Self::check_requests(path, &specs, phase, processors, requests, validate)?;
        Ok(ClockedSectionEditBatch {
            published_revision: batch.published_revision,
            clock_ticks: batch.clock_ticks,
            checks: batch
                .checks
                .into_iter()
                .map(|item| match item {
                    ClockedExtensionReceiptCheck::Matched(receipt) => {
                        ClockedSectionEditCheck::Matched(ClockedSectionEditReceipt {
                            revision: receipt.revision,
                            clock_ticks: receipt.clock_ticks,
                        })
                    }
                    ClockedExtensionReceiptCheck::Conflict => ClockedSectionEditCheck::Conflict,
                    ClockedExtensionReceiptCheck::UnknownOrEvicted => {
                        ClockedSectionEditCheck::UnknownOrEvicted
                    }
                })
                .collect(),
        })
    }

    fn check_requests(
        path: &Path,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        requests: Vec<(&str, CommandDigest)>,
        validate: impl FnOnce(SchedulerSnapshot, ExtensionSnapshot<'_>) -> bool,
    ) -> Result<ClockedExtensionReceiptBatch, ClockedExtensionError<E>> {
        use ClockedExtensionReceiptCheck::{Conflict, Matched, UnknownOrEvicted};
        let path = published_path(path)?;
        let mask = participant_mask(phase, &plan_processors(specs, processors)?)?;
        let (_, record) = command_checkpoint::read_published_v2(&path)?;
        let decoded = decode_clocked_record::<E>(&record, specs, phase, mask)?;
        if !validate(
            decoded.snapshot,
            ExtensionSnapshot {
                specs,
                sections: &decoded.sections,
                step: None,
            },
        ) {
            return Err(ClockedExtensionError::RejectedApplicationState);
        }
        let checks = requests
            .into_iter()
            .map(|(key, digest)| match record.receipts.lookup(key, digest) {
                Ok(Some(bytes)) => read_reply(bytes)
                    .map(Matched)
                    .ok_or(ClockedExtensionError::InvalidReceipt),
                Ok(None) => Ok(UnknownOrEvicted),
                Err(ReceiptError::ConflictingPayload) => Ok(Conflict),
                Err(error) => Err(ClockedExtensionError::Receipt(error)),
            })
            .collect::<Result<_, _>>()?;
        Ok(ClockedExtensionReceiptBatch {
            published_revision: decoded.revision,
            clock_ticks: decoded.snapshot.counters.ticks,
            checks,
        })
    }

    /// Publish a fresh approved clocked profile using explicit static
    /// section converters. Exact native clock bytes become the new receipt
    /// generation's origin; no receipt is copied. A strictly higher phase
    /// ID fences old and ancestral requests while the old owner stays intact.
    pub fn upgrade_to<'b>(
        &self,
        destination: &Path,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &'b [ExtensionProcessor<E>],
        converters: &[ExtensionConverter<E>],
    ) -> Result<ClockedExtensionCheckpoint<'b, E>, ClockedExtensionUpgradeError<E>> {
        self.check_upgrade_phase(phase)?;
        let path = published_path(destination).map_err(ClockedExtensionError::from)?;
        let staged = self.stage_upgrade(specs, phase, processors, converters, || {
            ensure_vacant(&path)
        })?;
        let session =
            CommandSession::create(&path, staged.state).map_err(ClockedExtensionError::from)?;
        Ok(ClockedExtensionCheckpoint {
            session,
            specs: staged.specs,
            plan: staged.plan,
            phase,
            mask: staged.mask,
            revision: 0,
            clock: self.clock.clone(),
            origin_clock: Some(self.clock.clone()),
            sections: staged.sections,
        })
    }

    /// Rehearse a trusted upgrade without opening a destination or writing.
    ///
    /// The same validators and converters as `upgrade_to` run on the committed
    /// sections; supplied callbacks must be pure apart from their own draft.
    /// This confirms eligibility at the current source, not future source
    /// freshness, destination availability, or successful publication.
    pub fn preview_upgrade(
        &self,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &[ExtensionProcessor<E>],
        converters: &[ExtensionConverter<E>],
    ) -> Result<ClockedUpgradePreview, ClockedExtensionUpgradeError<E>> {
        self.check_upgrade_phase(phase)?;
        let staged = self.stage_upgrade(specs, phase, processors, converters, || Ok(()))?;
        let sections = self
            .specs
            .iter()
            .zip(&staged.specs)
            .map(|(old, new)| ClockedUpgradeSection {
                schema: new.schema,
                disposition: if old.schema == new.schema {
                    ClockedUpgradeDisposition::Kept
                } else {
                    ClockedUpgradeDisposition::Converted
                },
            })
            .collect();
        Ok(ClockedUpgradePreview {
            target_phase: phase,
            next_revision: 0,
            clock: self.clock_status().map_err(ClockedExtensionError::from)?,
            sections,
        })
    }

    fn check_upgrade_phase(&self, phase: u32) -> Result<(), ClockedExtensionUpgradeError<E>> {
        if phase <= self.phase {
            return Err(ClockedExtensionUpgradeError::NonIncreasingPhase);
        }
        Ok(())
    }

    fn stage_upgrade<'b>(
        &self,
        specs: &[ExtensionSpec],
        phase: u32,
        processors: &'b [ExtensionProcessor<E>],
        converters: &[ExtensionConverter<E>],
        check_destination: impl FnOnce() -> Result<(), Error>,
    ) -> Result<StagedUpgrade<'b, E>, ClockedExtensionUpgradeError<E>> {
        let specs = manifest(specs).map_err(ClockedExtensionError::from)?;
        let plan = plan_processors(&specs, processors).map_err(ClockedExtensionError::from)?;
        let mask = participant_mask(phase, &plan)?;
        let approved = plan_converters(&self.specs, &specs, converters)?;
        self.ensure_current()?;
        check_destination().map_err(ClockedExtensionError::from)?;
        let sections = stage_converters(&self.specs, &self.sections, &specs, &approved)?;
        let extension = encode(&specs, &sections).map_err(ClockedExtensionError::from)?;
        let state = pack(phase, mask, 0, &self.clock, Some(&self.clock), extension);
        self.ensure_current()?;
        Ok(StagedUpgrade {
            specs,
            plan,
            mask,
            sections,
            state,
        })
    }

    fn ensure_current(&self) -> Result<(), ClockedExtensionError<E>> {
        self.current_publication().map(drop)
    }

    fn current_publication(&self) -> Result<Vec<u8>, ClockedExtensionError<E>> {
        self.session.published_v2_bytes().map_err(|error| {
            if matches!(error, CheckpointError::Malformed) {
                ClockedExtensionError::StaleOwner
            } else {
                error.into()
            }
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn clock_status(&self) -> Result<SchedulerSnapshot, ClockError> {
        Ok(scheduler_checkpoint::decode(&self.clock)?.snapshot())
    }

    pub fn get(&self, schema: ExtensionSchema) -> Option<&[u8]> {
        let slot = locate(&self.specs, schema.namespace).ok()?;
        (self.specs[slot].schema.version == schema.version).then(|| self.sections[slot].as_slice())
    }

    /// Compare two published owners without invoking callbacks or writing.
    ///
    /// Profile equality requires matching phase, registered participant mask,
    /// ordered schemas and payload caps. Trusted callback identities and code
    /// are not serialized or compared. Execution equality compares this
    /// profile, config, ticks, debt, and exact section bytes; receipt histories,
    /// revision, and clock diagnostics are deliberately not part of it.
    /// Both owners must match their published records when checked. This is
    /// not an atomic snapshot of two concurrently changing files.
    pub fn compare_committed(
        &self,
        other: &Self,
    ) -> Result<ClockedExecutionComparison, ClockedExtensionError<E>> {
        self.ensure_current()?;
        other.ensure_current()?;
        self.compare_loaded_state(other)
    }

    /// Compare whole validated bytes including retained receipts and report
    /// neutral execution equality separately from that identity. Read in
    /// sequence; this never promises a simultaneous multi-file snapshot.
    pub fn compare_publications(
        &self,
        other: &Self,
    ) -> Result<ClockedPublicationComparison, ClockedExtensionError<E>> {
        let left = self.current_publication()?;
        let right = other.current_publication()?;
        Ok(ClockedPublicationComparison {
            execution: self.compare_loaded_state(other)?,
            same_publication_bytes: left == right,
        })
    }

    fn compare_loaded_state(
        &self,
        other: &Self,
    ) -> Result<ClockedExecutionComparison, ClockedExtensionError<E>> {
        let left = self.clock_status()?;
        let right = other.clock_status()?;
        let same_profile = self.phase == other.phase
            && self.mask == other.mask
            && self.specs.len() == other.specs.len()
            && self
                .specs
                .iter()
                .zip(&other.specs)
                .all(|(a, b)| a.schema == b.schema && a.max_payload == b.max_payload);
        let (a, b) = (left.config, right.config);
        let (l, r) = (left.counters, right.counters);
        let same_clock_frontier = a.tick_ms.to_bits() == b.tick_ms.to_bits()
            && a.max_catch_up == b.max_catch_up
            && a.max_gap_ms.to_bits() == b.max_gap_ms.to_bits()
            && a.max_debt_ms.to_bits() == b.max_debt_ms.to_bits()
            && l.ticks == r.ticks
            && l.debt_ms.to_bits() == r.debt_ms.to_bits();
        let same_clock_diagnostics = l.last_batch == r.last_batch
            && l.dropped_ms.to_bits() == r.dropped_ms.to_bits()
            && l.gap_events == r.gap_events
            && l.catch_up_events == r.catch_up_events;
        let same_sections = same_profile && self.sections == other.sections;
        Ok(ClockedExecutionComparison {
            same_profile,
            same_clock_frontier,
            same_clock_diagnostics,
            same_sections,
            same_execution_state: same_clock_frontier && same_sections,
            left_revision: self.revision,
            right_revision: other.revision,
        })
    }

    /// Revalidate the published owner and project explicit host-selected rows
    /// from committed sections. The clock coordinates and revision come only
    /// from the owner. This never runs processors or writes the checkpoint.
    pub fn observe(
        &self,
        project: impl FnOnce(&Self) -> Vec<ObservedAgent>,
    ) -> Result<ClockedObservation, ClockedObservationError<E>> {
        self.ensure_current()
            .map_err(ClockedObservationError::Owner)?;
        let clock = self
            .clock_status()
            .map_err(|error| ClockedObservationError::Owner(error.into()))?;
        let frame = ObservationFrame {
            tick: clock.counters.ticks,
            time_seconds: clock.counters.ticks as f64 * (clock.config.tick_ms / 1000.0),
            agents: project(self),
        };
        ClockedObservation::checked(self.phase, self.revision, frame)
            .map_err(ClockedObservationError::Frame)
    }

    /// Predict one command from the current published owner. An exact
    /// retained key returns its original receipt and the current state;
    /// otherwise this runs the same pure phase as submit, without writing
    /// a checkpoint or claiming the key.
    pub fn preview(
        &self,
        command: ClockedExtensionCommand<'_>,
    ) -> Result<ClockedExecutionPreview, ClockedExtensionError<E>> {
        let (duration, digest) = command_request(self.phase, command)?;
        self.ensure_current()?;
        if let Some(raw) = self
            .session
            .lookup_receipt(command.key, digest)
            .map_err(ClockedExtensionError::Receipt)?
        {
            let receipt = read_reply(raw).ok_or(ClockedExtensionError::InvalidReceipt)?;
            return Ok(ClockedExecutionPreview {
                receipt,
                would_publish: false,
                state_revision: self.revision,
                clock: self.clock_status()?,
                specs: self.specs.clone(),
                sections: self.sections.clone(),
            });
        }
        if command.expected_revision != self.revision {
            return Err(ClockedExtensionError::StaleRevision);
        }
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(ClockedExtensionError::RevisionExhausted)?;
        let staged = stage_interval(
            &self.clock,
            &self.sections,
            &self.specs,
            &self.plan,
            duration,
            command.paused,
            revision,
        )?;
        // A preview must reject the same extension envelope size as submit.
        encode(&self.specs, &staged.sections)?;
        Ok(ClockedExecutionPreview {
            receipt: staged.receipt,
            would_publish: true,
            state_revision: revision,
            clock: staged.clock.snapshot(),
            specs: self.specs.clone(),
            sections: staged.sections,
        })
    }

    /// A bounded caller-supplied interval. A pause drops the supplied
    /// interval but preserves prior debt, as the native persistent clock
    /// does. Any failed tick discards the entire interval.
    pub fn submit(
        &mut self,
        command: ClockedExtensionCommand<'_>,
    ) -> Result<CommandOutcome<ClockedExtensionReceipt>, ClockedExtensionError<E>> {
        use ClockedExtensionError as Failure;
        let (duration, digest) = command_request(self.phase, command)?;
        // Serialize the publication check and write, rather than only
        // detecting that two independently opened owners were once equal.
        let _lease = CheckpointWriter::acquire(self.session.path())?;
        self.ensure_current()?;
        let mut next = None;
        let result = self
            .session
            .submit(command.key, digest, |candidate| {
                if command.expected_revision != self.revision {
                    return Err(Failure::StaleRevision);
                }
                let revision = self
                    .revision
                    .checked_add(1)
                    .ok_or(Failure::RevisionExhausted)?;
                let staged = stage_interval(
                    &self.clock,
                    &self.sections,
                    &self.specs,
                    &self.plan,
                    duration,
                    command.paused,
                    revision,
                )?;
                let receipt = staged.receipt;
                let clock = scheduler_checkpoint::encode(&staged.clock);
                let sections = staged.sections;
                *candidate = pack(
                    self.phase,
                    self.mask,
                    revision,
                    &clock,
                    self.origin_clock.as_deref(),
                    encode(&self.specs, &sections)?,
                );
                next = Some((receipt, clock, sections));
                Ok(reply_bytes(receipt))
            })
            .map_err(|error| match error {
                CommandError::Receipt(error) => Failure::Receipt(error),
                CommandError::Apply(error) => error,
                CommandError::Persist(error) => error.into(),
            })?;
        match result {
            CommandOutcome::Applied(_) => {
                let (receipt, clock, sections) =
                    next.expect("a new receipt includes its staged native owner");
                self.revision = receipt.revision;
                self.clock = clock;
                self.sections = sections;
                Ok(CommandOutcome::Applied(receipt))
            }
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(
                read_reply(&bytes).ok_or(Failure::InvalidReceipt)?,
            )),
        }
    }

    /// Publish an exact edit and its receipt under the same writer lease.
    /// No scheduler step, debt adjustment or unrelated section is performed.
    /// The caller is trusted host code, not an extension supplied by the file.
    pub fn edit_section(
        &mut self,
        command: ClockedSectionEdit<'_>,
        update: impl FnOnce(&[u8]) -> Result<Vec<u8>, ClockedExtensionError<E>>,
    ) -> Result<CommandOutcome<ClockedSectionEditReceipt>, ClockedExtensionError<E>> {
        use ClockedExtensionError as Failure;
        let (index, digest) = exact_edit_request(&self.specs, self.phase, command)?;
        let _lease = CheckpointWriter::acquire(self.session.path())?;
        self.ensure_current()?;
        let clock = self.clock_status()?;
        let mut next = None;
        let result = self
            .session
            .submit(command.key, digest, |candidate| {
                if command.expected_revision != self.revision {
                    return Err(Failure::StaleRevision);
                }
                let revision = self
                    .revision
                    .checked_add(1)
                    .ok_or(Failure::RevisionExhausted)?;
                let mut sections = self.sections.clone();
                sections[index] = update(&sections[index])?;
                super::validate_payload(
                    self.specs[index],
                    command.schema.version,
                    &sections[index],
                )?;
                *candidate = pack(
                    self.phase,
                    self.mask,
                    revision,
                    &self.clock,
                    self.origin_clock.as_deref(),
                    encode(&self.specs, &sections)?,
                );
                next = Some(sections);
                Ok(reply_bytes(ClockedExtensionReceipt {
                    revision,
                    clock_ticks: clock.counters.ticks,
                    batch: clock.counters.last_batch,
                }))
            })
            .map_err(|error| match error {
                CommandError::Receipt(error) => Failure::Receipt(error),
                CommandError::Apply(error) => error,
                CommandError::Persist(error) => error.into(),
            })?;
        let read_edit = |bytes: &[u8]| -> Result<_, ClockedExtensionError<E>> {
            let record = read_reply(bytes).ok_or(Failure::InvalidReceipt)?;
            Ok(ClockedSectionEditReceipt {
                revision: record.revision,
                clock_ticks: record.clock_ticks,
            })
        };
        match result {
            CommandOutcome::Applied(bytes) => {
                let receipt = read_edit(&bytes)?;
                self.sections = next.expect("a new edit includes its staged sections");
                self.revision = receipt.revision;
                Ok(CommandOutcome::Applied(receipt))
            }
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(read_edit(&bytes)?)),
        }
    }
}

struct StagedInterval {
    receipt: ClockedExtensionReceipt,
    clock: crate::scheduler::Scheduler,
    sections: Vec<Vec<u8>>,
}

fn stage_interval<E>(
    encoded_clock: &[u8],
    prior_sections: &[Vec<u8>],
    specs: &[ExtensionSpec],
    plan: &[Option<&ExtensionProcessor<E>>],
    duration: f64,
    paused: bool,
    revision: u64,
) -> Result<StagedInterval, ClockedExtensionError<E>> {
    use ClockedExtensionError as Failure;
    let mut clock = scheduler_checkpoint::decode(encoded_clock)?;
    let mut sections = prior_sections.to_vec();
    let batch = if paused {
        let counters = Counters {
            last_batch: 0,
            ..clock.checkpoint()
        };
        clock
            .restore_checkpoint(counters, 0.0)
            .map_err(ClockError::Scheduler)?;
        0
    } else {
        let mut tick = clock.counters().ticks;
        clock
            .advance_transactional(duration, false, &mut sections, |current, delta_seconds| {
                tick += 1; // scheduler preflights the full batch's counter
                *current = stage_processors_at(
                    specs,
                    current,
                    plan,
                    Some(ExtensionStep {
                        tick,
                        delta_seconds,
                    }),
                )?;
                Ok(())
            })
            .map_err(|error| match error {
                AdvanceTransactionError::Scheduler(error) => {
                    Failure::Clock(ClockError::Scheduler(error))
                }
                AdvanceTransactionError::Step(error) => Failure::Phase(error),
            })?
    };
    let receipt = ClockedExtensionReceipt {
        revision,
        clock_ticks: clock.counters().ticks,
        batch,
    };
    Ok(StagedInterval {
        receipt,
        clock,
        sections,
    })
}

struct DecodedClockedRecord<'a> {
    revision: u64,
    clock: &'a [u8],
    snapshot: SchedulerSnapshot,
    origin_clock: Option<&'a [u8]>,
    sections: Vec<Vec<u8>>,
}

fn decode_clocked_record<'a, E>(
    candidate: &'a CommandCheckpoint,
    specs: &[ExtensionSpec],
    phase: u32,
    mask: u32,
) -> Result<DecodedClockedRecord<'a>, ClockedExtensionError<E>> {
    let (mut data, migrated) = if let Some(data) = candidate.state.strip_prefix(MAGIC) {
        (data, false)
    } else if let Some(data) = candidate.state.strip_prefix(MIGRATED) {
        (data, true)
    } else {
        return Err(Error::Malformed.into());
    };
    let stored_phase = u32::from_le_bytes(super::read(&mut data)?);
    let stored_mask = u32::from_le_bytes(super::read(&mut data)?);
    let revision = u64::from_le_bytes(super::read(&mut data)?);
    if (phase, mask) != (stored_phase, stored_mask) {
        return Err(ClockedExtensionError::WrongPhase);
    }
    let clock = take_clock(&mut data)?;
    let snapshot = scheduler_checkpoint::decode(clock)?.snapshot();
    let origin_clock = if migrated {
        Some(take_clock(&mut data)?)
    } else {
        None
    };
    let origin = if let Some(encoded) = origin_clock {
        let mut original = scheduler_checkpoint::decode(encoded)?;
        let baseline = original.checkpoint();
        original
            .restore_snapshot(snapshot, 0.0)
            .map_err(ClockError::Scheduler)?;
        if revision == 0 && clock != encoded {
            return Err(ClockedExtensionError::InvalidReceipt);
        }
        baseline
    } else {
        Counters::default()
    };
    let sections = decode(specs, data)?;
    validate_history(
        phase,
        revision,
        snapshot,
        origin,
        &candidate.receipts,
        specs.len(),
    )?;
    Ok(DecodedClockedRecord {
        revision,
        clock,
        snapshot,
        origin_clock,
        sections,
    })
}

fn participant_mask<E>(
    phase: u32,
    processors: &[Option<&ExtensionProcessor<E>>],
) -> Result<u32, ClockedExtensionError<E>> {
    if phase == 0 {
        return Err(ClockedExtensionError::WrongPhase);
    }
    Ok(processors
        .iter()
        .enumerate()
        .fold(0, |mask, (i, p)| mask | (u32::from(p.is_some()) << i)))
}

fn command_request<E>(
    phase: u32,
    command: ClockedExtensionCommand<'_>,
) -> Result<(f64, CommandDigest), ClockedExtensionError<E>> {
    if command.phase_id != phase {
        return Err(ClockedExtensionError::WrongPhase);
    }
    let duration = canonical_duration(command.elapsed_ms).ok_or(ClockedExtensionError::Clock(
        ClockError::Scheduler(crate::scheduler::Error::InvalidTimestamp),
    ))?;
    Ok((
        duration,
        request(phase, command.expected_revision, duration, command.paused),
    ))
}

fn canonical_duration(duration: f64) -> Option<f64> {
    (duration.is_finite() && duration >= 0.0).then_some(if duration == 0.0 {
        0.0
    } else {
        duration
    })
}

fn request(phase: u32, revision: u64, duration: f64, paused: bool) -> CommandDigest {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(REQUEST);
    bytes[8..12].copy_from_slice(&phase.to_le_bytes());
    bytes[12..20].copy_from_slice(&revision.to_le_bytes());
    bytes[20..28].copy_from_slice(&duration.to_le_bytes());
    bytes[28] = u8::from(paused);
    bytes
}

fn exact_edit_request<E>(
    specs: &[ExtensionSpec],
    phase: u32,
    command: ClockedSectionEdit<'_>,
) -> Result<(usize, CommandDigest), ClockedExtensionError<E>> {
    if command.phase_id != phase {
        return Err(ClockedExtensionError::WrongPhase);
    }
    let index = locate(specs, command.schema.namespace)?;
    if specs[index].schema != command.schema {
        return Err(ClockedExtensionError::RejectedApplicationState);
    }
    let index_code = u16::try_from(index).expect("registered section count is bounded");
    Ok((
        index,
        edit_request(
            phase,
            command.expected_revision,
            index_code,
            command.operation.get(),
            command.argument,
        ),
    ))
}

fn edit_request(
    phase: u32,
    revision: u64,
    section: u16,
    operation: u16,
    argument: u64,
) -> CommandDigest {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(EDIT_REQUEST);
    bytes[8..12].copy_from_slice(&phase.to_le_bytes());
    bytes[12..20].copy_from_slice(&revision.to_le_bytes());
    bytes[20..22].copy_from_slice(&section.to_le_bytes());
    bytes[22..24].copy_from_slice(&operation.to_le_bytes());
    bytes[24..32].copy_from_slice(&argument.to_le_bytes());
    bytes
}

fn reply_bytes(reply: ClockedExtensionReceipt) -> Vec<u8> {
    [
        reply.revision.to_le_bytes().as_slice(),
        &reply.clock_ticks.to_le_bytes(),
        &reply.batch.to_le_bytes(),
    ]
    .concat()
}

fn read_reply(mut bytes: &[u8]) -> Option<ClockedExtensionReceipt> {
    let revision = u64::from_le_bytes(super::read(&mut bytes).ok()?);
    let clock_ticks = u64::from_le_bytes(super::read(&mut bytes).ok()?);
    let batch = u32::from_le_bytes(super::read(&mut bytes).ok()?);
    bytes.is_empty().then_some(ClockedExtensionReceipt {
        revision,
        clock_ticks,
        batch,
    })
}

fn take_clock<'a>(data: &mut &'a [u8]) -> Result<&'a [u8], Error> {
    let length = usize::from(u16::from_le_bytes(super::read(data)?));
    let (clock, rest) = data.split_at_checked(length).ok_or(Error::Malformed)?;
    *data = rest;
    Ok(clock)
}

fn pack(
    phase: u32,
    mask: u32,
    revision: u64,
    clock: &[u8],
    origin: Option<&[u8]>,
    extensions: Vec<u8>,
) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(if origin.is_some() { MIGRATED } else { MAGIC });
    bytes.extend_from_slice(&phase.to_le_bytes());
    bytes.extend_from_slice(&mask.to_le_bytes());
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes.extend_from_slice(&(clock.len() as u16).to_le_bytes());
    bytes.extend_from_slice(clock);
    if let Some(origin) = origin {
        bytes.extend_from_slice(&(origin.len() as u16).to_le_bytes());
        bytes.extend_from_slice(origin);
    }
    bytes.extend_from_slice(&extensions);
    bytes
}

fn validate_history<E>(
    phase: u32,
    revision: u64,
    clock: SchedulerSnapshot,
    origin: Counters,
    receipts: &CommandReceipts<Vec<u8>>,
    spec_count: usize,
) -> Result<(), ClockedExtensionError<E>> {
    use ClockedExtensionError::InvalidReceipt;
    let retained = revision.min(RECEIPT_LIMIT as u64);
    if (revision == 0 && clock.counters != origin) || clock.counters.ticks < origin.ticks {
        return Err(InvalidReceipt);
    }
    if receipts.len() as u64 != retained {
        return Err(InvalidReceipt);
    }
    let mut last_ticks = (revision == retained).then_some(origin.ticks);
    let mut last_batch = (revision == retained).then_some(origin.last_batch);
    for (row, old_revision) in receipts
        .snapshot()
        .iter()
        .zip(revision - retained..revision)
    {
        let reply = read_reply(&row.response).ok_or(InvalidReceipt)?;
        if row.digest.starts_with(EDIT_REQUEST) {
            let header = edit_request(phase, old_revision, 0, 0, 0);
            let section =
                u16::from_le_bytes(row.digest[20..22].try_into().expect("fixed request bytes"));
            let operation =
                u16::from_le_bytes(row.digest[22..24].try_into().expect("fixed request bytes"));
            if row.digest[..20] != header[..20]
                || usize::from(section) >= spec_count
                || operation == 0
                || reply.revision != old_revision + 1
                || reply.clock_ticks < origin.ticks
                || reply.batch > clock.config.max_catch_up
                || reply
                    .clock_ticks
                    .saturating_sub(origin.ticks)
                    .saturating_add(u64::from(origin.last_batch))
                    < u64::from(reply.batch)
                || last_ticks.is_some_and(|ticks| ticks != reply.clock_ticks)
                || last_batch.is_some_and(|batch| batch != reply.batch)
            {
                return Err(InvalidReceipt);
            }
            last_ticks = Some(reply.clock_ticks);
            last_batch = Some(reply.batch);
            continue;
        }
        let duration =
            f64::from_le_bytes(row.digest[20..28].try_into().expect("fixed request bytes"));
        let duration = canonical_duration(duration).ok_or(InvalidReceipt)?;
        let paused = match row.digest[28] {
            0 => false,
            1 => true,
            _ => return Err(InvalidReceipt),
        };
        if row.digest != request(phase, old_revision, duration, paused)
            || reply.revision != old_revision + 1
            || reply.batch > clock.config.max_catch_up
            || (paused && reply.batch != 0)
            || reply.clock_ticks < origin.ticks
            || reply.clock_ticks.saturating_sub(origin.ticks) < u64::from(reply.batch)
            || last_ticks.is_some_and(|last| {
                last.checked_add(u64::from(reply.batch)) != Some(reply.clock_ticks)
            })
        {
            return Err(InvalidReceipt);
        }
        last_ticks = Some(reply.clock_ticks);
        last_batch = Some(reply.batch);
    }
    if last_ticks != Some(clock.counters.ticks) || last_batch != Some(clock.counters.last_batch) {
        return Err(InvalidReceipt);
    }
    Ok(())
}

#[cfg(test)]
#[path = "clocked_interruption_tests.rs"]
mod interruption_tests;
