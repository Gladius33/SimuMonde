//! One receipted native owner for a deterministic clock and neutral extensions.
use super::{
    Error, ExtensionPhaseError, ExtensionProcessor, ExtensionSchema, ExtensionSection,
    ExtensionSpec, ExtensionStep, decode, encode, locate, manifest, plan_processors,
    published_path, stage_processors_at, stage_sections,
};
use crate::{
    command_checkpoint::{self, CheckpointError, CommandSession},
    command_receipts::{CommandDigest, CommandReceipts, RECEIPT_LIMIT, ReceiptError},
    command_transaction::{CommandError, CommandOutcome},
    scheduler::{AdvanceTransactionError, Config, Counters, SchedulerSnapshot},
    scheduler_checkpoint::{self, ClockError},
};
use std::path::Path;

const MAGIC: &[u8; 8] = b"SMEXCT01";
const REQUEST: &[u8; 8] = b"SMEXCQ01";

#[derive(Clone, Copy, Debug)]
pub struct ClockedExtensionCommand<'a> {
    pub key: &'a str,
    pub phase_id: u32,
    pub expected_revision: u64,
    pub elapsed_ms: f64,
    pub paused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockedExtensionReceipt {
    pub revision: u64,
    pub clock_ticks: u64,
    pub batch: u32,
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
        let state = pack(phase, mask, 0, &clock, encode(&specs, &sections)?);
        let session = CommandSession::create(&path, state)?;
        Ok(Self {
            session,
            specs,
            plan,
            phase,
            mask,
            revision: 0,
            clock,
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
        let mut data = candidate
            .state
            .strip_prefix(MAGIC)
            .ok_or(Error::Malformed)?;
        let stored_phase = u32::from_le_bytes(super::read(&mut data)?);
        let stored_mask = u32::from_le_bytes(super::read(&mut data)?);
        let revision = u64::from_le_bytes(super::read(&mut data)?);
        if (phase, mask) != (stored_phase, stored_mask) {
            return Err(ClockedExtensionError::WrongPhase);
        }
        let length = usize::from(u16::from_le_bytes(super::read(&mut data)?));
        let (clock, extension) = data.split_at_checked(length).ok_or(Error::Malformed)?;
        let snapshot = scheduler_checkpoint::decode(clock)?.snapshot();
        let sections = decode(&specs, extension)?;
        validate_history(phase, revision, snapshot, &candidate.receipts)?;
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
            revision,
            clock: clock.to_vec(),
            sections,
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

    /// A bounded caller-supplied interval. A pause drops the supplied
    /// interval but preserves prior debt, as the native persistent clock
    /// does. Any failed tick discards the entire interval.
    pub fn submit(
        &mut self,
        command: ClockedExtensionCommand<'_>,
    ) -> Result<CommandOutcome<ClockedExtensionReceipt>, ClockedExtensionError<E>> {
        use ClockedExtensionError as Failure;
        if command.phase_id != self.phase {
            return Err(Failure::WrongPhase);
        }
        let duration = canonical_duration(command.elapsed_ms).ok_or(Failure::Clock(
            ClockError::Scheduler(crate::scheduler::Error::InvalidTimestamp),
        ))?;
        let _verified = self.session.published_v2_bytes().map_err(|error| {
            if matches!(error, CheckpointError::Malformed) {
                Failure::StaleOwner
            } else {
                error.into()
            }
        })?;
        let digest = request(
            command.phase_id,
            command.expected_revision,
            duration,
            command.paused,
        );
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
                let mut clock = scheduler_checkpoint::decode(&self.clock)?;
                let mut sections = self.sections.clone();
                let batch = if command.paused {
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
                        .advance_transactional(
                            duration,
                            false,
                            &mut sections,
                            |current, delta_seconds| {
                                tick += 1; // scheduler preflights the full batch's counter
                                *current = stage_processors_at(
                                    &self.specs,
                                    current,
                                    &self.plan,
                                    Some(ExtensionStep {
                                        tick,
                                        delta_seconds,
                                    }),
                                )?;
                                Ok(())
                            },
                        )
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
                let clock = scheduler_checkpoint::encode(&clock);
                *candidate = pack(
                    self.phase,
                    self.mask,
                    revision,
                    &clock,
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

fn pack(phase: u32, mask: u32, revision: u64, clock: &[u8], extensions: Vec<u8>) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(MAGIC.len() + 18 + clock.len() + extensions.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&phase.to_le_bytes());
    bytes.extend_from_slice(&mask.to_le_bytes());
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes.extend_from_slice(&(clock.len() as u16).to_le_bytes());
    bytes.extend_from_slice(clock);
    bytes.extend_from_slice(&extensions);
    bytes
}

fn validate_history<E>(
    phase: u32,
    revision: u64,
    clock: SchedulerSnapshot,
    receipts: &CommandReceipts<Vec<u8>>,
) -> Result<(), ClockedExtensionError<E>> {
    use ClockedExtensionError::InvalidReceipt;
    let retained = revision.min(RECEIPT_LIMIT as u64);
    if revision == 0 && clock.counters != Counters::default() {
        return Err(InvalidReceipt);
    }
    if receipts.len() as u64 != retained {
        return Err(InvalidReceipt);
    }
    let mut last_ticks = (revision == retained).then_some(0u64);
    let mut last_batch = 0;
    for (row, old_revision) in receipts
        .snapshot()
        .iter()
        .zip(revision - retained..revision)
    {
        let duration =
            f64::from_le_bytes(row.digest[20..28].try_into().expect("fixed request bytes"));
        let duration = canonical_duration(duration).ok_or(InvalidReceipt)?;
        let paused = match row.digest[28] {
            0 => false,
            1 => true,
            _ => return Err(InvalidReceipt),
        };
        let reply = read_reply(&row.response).ok_or(InvalidReceipt)?;
        if row.digest != request(phase, old_revision, duration, paused)
            || reply.revision != old_revision + 1
            || reply.batch > clock.config.max_catch_up
            || (paused && reply.batch != 0)
            || reply.clock_ticks < u64::from(reply.batch)
            || last_ticks.is_some_and(|last| {
                last.checked_add(u64::from(reply.batch)) != Some(reply.clock_ticks)
            })
        {
            return Err(InvalidReceipt);
        }
        last_ticks = Some(reply.clock_ticks);
        last_batch = reply.batch;
    }
    if last_ticks != Some(clock.counters.ticks) || last_batch != clock.counters.last_batch {
        return Err(InvalidReceipt);
    }
    Ok(())
}

#[cfg(test)]
#[path = "clocked_interruption_tests.rs"]
mod interruption_tests;
