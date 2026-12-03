//! Receipted execution of one explicitly bound neutral extension phase.
use super::{
    Error, ExtensionPhaseError, ExtensionProcessor, ExtensionSchema, ExtensionSection,
    ExtensionSpec, decode, encode, locate, manifest, plan_processors, published_path,
    stage_processors, stage_sections,
};
use crate::{
    command_checkpoint::{self, CheckpointError, CommandSession},
    command_receipts::{CommandDigest, CommandReceipts, RECEIPT_LIMIT, ReceiptError},
    command_transaction::{self, CommandError, CommandOutcome},
};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"SMEXRP01";
const REQUEST: &[u8; 8] = b"SMEXREQ1";

/// External transports supply the key unchanged on retry. Versioned trusted
/// processor behavior is registered by the host, never by the request.
#[derive(Clone, Copy, Debug)]
pub struct ExtensionPhaseCommand<'a> {
    pub key: &'a str,
    pub phase_id: u32,
    pub expected_revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtensionPhaseReceipt {
    pub revision: u64,
    pub changed: bool,
}

#[derive(Debug)]
pub enum ReceiptedPhaseError<E> {
    Checkpoint(Error),
    Phase(ExtensionPhaseError<E>),
    Receipt(ReceiptError),
    WrongPhase,
    InvalidReceipt,
    StaleRevision,
    RevisionExhausted,
}

impl<E> From<Error> for ReceiptedPhaseError<E> {
    fn from(error: Error) -> Self {
        Self::Checkpoint(error)
    }
}
impl<E> From<CheckpointError> for ReceiptedPhaseError<E> {
    fn from(error: CheckpointError) -> Self {
        Self::Checkpoint(error.into())
    }
}

/// One explicit neutral phase and manifest, with typed native receipts.
/// The host must change the registered phase ID when its behavior changes.
/// A successful command, including an unchanged phase, consumes a revision.
pub struct ReceiptedExtensionCheckpoint<'a, E> {
    path: PathBuf,
    specs: Vec<ExtensionSpec>,
    plan: Vec<Option<&'a ExtensionProcessor<E>>>,
    phase_id: u32,
    mask: u32,
    revision: u64,
    sections: Vec<Vec<u8>>,
    published: Vec<u8>,
    receipts: CommandReceipts<Vec<u8>>,
}

impl<'a, E> ReceiptedExtensionCheckpoint<'a, E> {
    pub fn create(
        path: &Path,
        specs: &[ExtensionSpec],
        sections: &[ExtensionSection<'_>],
        phase_id: u32,
        processors: &'a [ExtensionProcessor<E>],
    ) -> Result<Self, ReceiptedPhaseError<E>> {
        let path = published_path(path)?;
        let specs = manifest(specs)?;
        let plan = plan_processors(&specs, processors)?;
        let mask = participant_mask(&plan, phase_id)?;
        let sections = stage_sections(&specs, sections)?;
        let published = wrap(phase_id, mask, 0, encode(&specs, &sections)?);
        CommandSession::create(&path, published.clone())?;
        Ok(Self {
            path,
            specs,
            plan,
            phase_id,
            mask,
            revision: 0,
            sections,
            published,
            receipts: CommandReceipts::default(),
        })
    }

    /// Plain extension checkpoints are not implicitly converted.
    pub fn open(
        path: &Path,
        specs: &[ExtensionSpec],
        phase_id: u32,
        processors: &'a [ExtensionProcessor<E>],
    ) -> Result<Self, ReceiptedPhaseError<E>> {
        let path = published_path(path)?;
        let specs = manifest(specs)?;
        let plan = plan_processors(&specs, processors)?;
        let mask = participant_mask(&plan, phase_id)?;
        let (_, candidate) = command_checkpoint::read_published_v2(&path)?;
        let mut data = candidate
            .state
            .strip_prefix(MAGIC)
            .ok_or(Error::Malformed)?;
        let stored_phase = u32::from_le_bytes(super::read(&mut data)?);
        let stored_mask = u32::from_le_bytes(super::read(&mut data)?);
        let revision = u64::from_le_bytes(super::read(&mut data)?);
        if (phase_id, mask) != (stored_phase, stored_mask) {
            return Err(ReceiptedPhaseError::WrongPhase);
        }
        let sections = decode(&specs, data)?;
        validate_receipts(phase_id, revision, &candidate.receipts)?;
        Ok(Self {
            path,
            specs,
            plan,
            phase_id,
            mask,
            revision,
            sections,
            published: candidate.state,
            receipts: candidate.receipts,
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn get(&self, schema: ExtensionSchema) -> Option<&[u8]> {
        let index = locate(&self.specs, schema.namespace).ok()?;
        (self.specs[index].schema.version == schema.version)
            .then(|| self.sections[index].as_slice())
    }

    /// Replay an identical retained request without invoking processors.
    /// A forgotten request still cannot re-apply at its original revision.
    /// This is a private-directory, single-writer transport boundary.
    pub fn submit(
        &mut self,
        command: ExtensionPhaseCommand<'_>,
    ) -> Result<CommandOutcome<ExtensionPhaseReceipt>, ReceiptedPhaseError<E>> {
        use ReceiptedPhaseError as PhaseError;
        if command.phase_id != self.phase_id {
            return Err(PhaseError::WrongPhase);
        }
        let (_, candidate) = command_checkpoint::read_published_v2(&self.path)?;
        let receipts_bytes = |receipts: &CommandReceipts<Vec<u8>>| {
            receipts.encode_v1().map_err(CheckpointError::Receipts)
        };
        if candidate.state != self.published
            || receipts_bytes(&candidate.receipts)? != receipts_bytes(&self.receipts)?
        {
            return Err(Error::StaleOwner.into());
        }
        let digest = request(command.phase_id, command.expected_revision);
        let mut next = None;
        let result = command_transaction::execute(
            &mut self.published,
            &mut self.receipts,
            command.key,
            digest,
            |candidate| {
                if command.expected_revision != self.revision {
                    return Err(PhaseError::StaleRevision);
                }
                let revision = self
                    .revision
                    .checked_add(1)
                    .ok_or(PhaseError::RevisionExhausted)?;
                let sections = stage_processors(&self.specs, &self.sections, &self.plan)
                    .map_err(PhaseError::Phase)?;
                let changed = sections != self.sections;
                *candidate = wrap(
                    self.phase_id,
                    self.mask,
                    revision,
                    encode(&self.specs, &sections)?,
                );
                next = Some((revision, sections));
                Ok(reply(ExtensionPhaseReceipt { revision, changed }))
            },
            |state, receipts| command_checkpoint::save(&self.path, state, receipts),
        )
        .map_err(|error| match error {
            CommandError::Receipt(error) => PhaseError::Receipt(error),
            CommandError::Apply(error) => error,
            CommandError::Persist(error) => error.into(),
        })?;
        match result {
            CommandOutcome::Applied(bytes) => {
                let (revision, sections) =
                    next.expect("the successful staged phase updated its owner");
                self.revision = revision;
                self.sections = sections;
                Ok(CommandOutcome::Applied(
                    read_reply(&bytes).expect("native typed reply"),
                ))
            }
            CommandOutcome::Replayed(bytes) => Ok(CommandOutcome::Replayed(
                read_reply(&bytes).ok_or(PhaseError::InvalidReceipt)?,
            )),
        }
    }
}

fn participant_mask<E>(
    plan: &[Option<&ExtensionProcessor<E>>],
    phase_id: u32,
) -> Result<u32, ReceiptedPhaseError<E>> {
    if phase_id == 0 {
        return Err(ReceiptedPhaseError::WrongPhase);
    }
    Ok(plan.iter().enumerate().fold(0, |mask, (slot, row)| {
        if row.is_some() {
            mask | (1 << slot)
        } else {
            mask
        }
    }))
}

fn wrap(phase: u32, mask: u32, revision: u64, inner: Vec<u8>) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(MAGIC.len() + 16 + inner.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&phase.to_le_bytes());
    bytes.extend_from_slice(&mask.to_le_bytes());
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes.extend_from_slice(&inner);
    bytes
}

/// Fixed-width injective encoding, not a hash or authenticator.
fn request(phase: u32, previous: u64) -> CommandDigest {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(REQUEST);
    bytes[8..12].copy_from_slice(&phase.to_le_bytes());
    bytes[12..20].copy_from_slice(&previous.to_le_bytes());
    bytes
}

fn reply(receipt: ExtensionPhaseReceipt) -> Vec<u8> {
    let mut bytes = receipt.revision.to_le_bytes().to_vec();
    bytes.push(u8::from(receipt.changed));
    bytes
}

fn read_reply(bytes: &[u8]) -> Option<ExtensionPhaseReceipt> {
    let (revision, rest) = bytes.split_first_chunk::<8>()?;
    let changed = match rest {
        [0] => false,
        [1] => true,
        _ => return None,
    };
    Some(ExtensionPhaseReceipt {
        revision: u64::from_le_bytes(*revision),
        changed,
    })
}

fn validate_receipts<E>(
    phase: u32,
    revision: u64,
    receipts: &CommandReceipts<Vec<u8>>,
) -> Result<(), ReceiptedPhaseError<E>> {
    let expected = revision.min(RECEIPT_LIMIT as u64);
    if receipts.len() as u64 != expected {
        return Err(ReceiptedPhaseError::InvalidReceipt);
    }
    let prior = revision - expected;
    for (row, previous) in receipts.snapshot().iter().zip(prior..revision) {
        if row.digest != request(phase, previous)
            || read_reply(&row.response).is_none_or(|reply| reply.revision != previous + 1)
        {
            return Err(ReceiptedPhaseError::InvalidReceipt);
        }
    }
    Ok(())
}
