//! Portable native checkpoint boundary for explicitly registered extensions.
//!
//! The application supplies the complete schema manifest and pure validators;
//! a checkpoint cannot activate an extension, substitute its schema, or
//! request a migration. All sections are published in one native envelope.

mod clocked;
pub use clocked::{
    ClockedExecutionComparison, ClockedExecutionPreview, ClockedExtensionCheckpoint,
    ClockedExtensionCommand, ClockedExtensionError, ClockedExtensionReceipt,
    ClockedExtensionReceiptBatch, ClockedExtensionReceiptCheck, ClockedExtensionUpgradeError,
    ClockedObservationError, ClockedPublicationComparison, ClockedSectionEdit,
    ClockedSectionEditBatch, ClockedSectionEditCheck, ClockedSectionEditDerivation,
    ClockedSectionEditReceipt, ClockedSnapshotDerivation, ClockedUpgradeDisposition,
    ClockedUpgradePreview, ClockedUpgradeSection, MAX_CLOCKED_RECEIPT_QUERIES,
};
mod receipted;
pub use receipted::{
    ExtensionPhaseCommand, ExtensionPhaseReceipt, ReceiptedExtensionCheckpoint, ReceiptedPhaseError,
};

use crate::{
    command_checkpoint::{self, CheckpointError, CommandSession},
    command_receipts::CommandReceipts,
};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"SMEXTN01";
pub const MAX_EXTENSIONS: usize = 32;
pub const MAX_NAMESPACE_BYTES: usize = 63;
pub const MAX_SECTION_BYTES: usize = 256 * 1024;
pub const MAX_EXTENSION_STATE_BYTES: usize = 1024 * 1024;

/// Stable persistent identity. Reserve new schema numbers for incompatible
/// payload changes; never reuse an old number with different semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtensionSchema {
    pub namespace: &'static str,
    pub version: u32,
}

#[derive(Clone, Copy)]
pub struct ExtensionSpec {
    pub schema: ExtensionSchema,
    pub max_payload: usize,
    /// Pure deterministic format/domain validation, with no side effects.
    pub validate: fn(&[u8]) -> bool,
}

#[derive(Clone, Copy)]
pub struct ExtensionSection<'a> {
    pub schema: ExtensionSchema,
    pub payload: &'a [u8],
}

#[derive(Debug)]
pub enum ExtensionCheckpointError {
    Storage(CheckpointError),
    InvalidManifest,
    InvalidNamespace,
    DuplicateNamespace,
    UnknownNamespace,
    MissingSection,
    SchemaMismatch,
    InvalidPayload,
    Malformed,
    Noncanonical,
    TooLarge,
    UnexpectedReceipts,
    StaleOwner,
}

use ExtensionCheckpointError as Error;

impl From<CheckpointError> for Error {
    fn from(error: CheckpointError) -> Self {
        Self::Storage(error)
    }
}

/// The deterministic input of one scheduler-emitted fixed step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtensionStep {
    pub tick: u64,
    pub delta_seconds: f64,
}

/// Read-only view shared by all callbacks in one phase. Reads always
/// refer to the committed pre-phase state, never another callback's draft.
#[derive(Clone, Copy)]
pub struct ExtensionSnapshot<'a> {
    specs: &'a [ExtensionSpec],
    sections: &'a [Vec<u8>],
    step: Option<ExtensionStep>,
}

impl ExtensionSnapshot<'_> {
    /// Present only when this phase is running under the coupled scheduler.
    pub fn step(&self) -> Option<ExtensionStep> {
        self.step
    }

    pub fn get(&self, schema: ExtensionSchema) -> Option<&[u8]> {
        let index = locate(self.specs, schema.namespace).ok()?;
        (self.specs[index].schema.version == schema.version)
            .then(|| self.sections[index].as_slice())
    }
}

/// A bounded replacement for only the processor's own registered section.
/// It starts empty. A capacity violation poisons the draft even if the
/// processor ignores the returned error.
pub struct ExtensionDraft {
    limit: usize,
    bytes: Vec<u8>,
    overflow: bool,
}

impl ExtensionDraft {
    pub fn extend(&mut self, bytes: &[u8]) -> Result<(), Error> {
        if self.overflow || bytes.len() > self.limit - self.bytes.len() {
            self.overflow = true;
            return Err(Error::TooLarge);
        }
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }
}

/// Explicit trusted native callback, chosen by the host rather than the
/// saved file. A callback must be pure apart from writing its own draft.
/// This is not a user plug-in loader or a sandbox.
pub struct ExtensionProcessor<E> {
    pub schema: ExtensionSchema,
    pub process: fn(ExtensionSnapshot<'_>, &mut ExtensionDraft) -> Result<(), E>,
}

#[derive(Debug)]
pub enum ExtensionPhaseError<E> {
    Checkpoint(Error),
    Source { schema: ExtensionSchema, error: E },
}

impl<E> From<Error> for ExtensionPhaseError<E> {
    fn from(error: Error) -> Self {
        Self::Checkpoint(error)
    }
}

/// An explicitly approved native converter for one stable namespace.
/// It reads the immutable old snapshot and writes only its own new section.
pub struct ExtensionConverter<E> {
    pub from: ExtensionSchema,
    pub to: ExtensionSchema,
    pub convert: fn(ExtensionSnapshot<'_>, &mut ExtensionDraft) -> Result<(), E>,
}

#[derive(Debug)]
pub enum ExtensionUpgradeError<E> {
    Checkpoint(Error),
    DifferentNamespaces,
    NoSchemaChange,
    InvalidVersionOrder,
    MissingConverter(ExtensionSchema),
    UnapprovedPair {
        from: ExtensionSchema,
        to: ExtensionSchema,
    },
    Converter {
        from: ExtensionSchema,
        to: ExtensionSchema,
        error: E,
    },
}

impl<E> From<Error> for ExtensionUpgradeError<E> {
    fn from(error: Error) -> Self {
        Self::Checkpoint(error)
    }
}

/// Single writer, with an explicit manifest, over a native V2 checkpoint.
/// Use a private, quiescent local directory. Stale state is checked before
/// replacement; this is not a concurrent compare-and-swap or authentication.
pub struct ExtensionCheckpoint {
    path: PathBuf,
    specs: Vec<ExtensionSpec>,
    sections: Vec<Vec<u8>>,
    published: Vec<u8>,
}

impl ExtensionCheckpoint {
    /// Validate the complete set and atomically create a fresh file without
    /// replacing any existing path, even if its old contents are malformed.
    pub fn create(
        path: &Path,
        specs: &[ExtensionSpec],
        sections: &[ExtensionSection<'_>],
    ) -> Result<Self, Error> {
        let path = published_path(path)?;
        let specs = manifest(specs)?;
        let sections = stage_sections(&specs, sections)?;
        let published = encode(&specs, &sections)?;
        CommandSession::create(&path, published.clone())?;
        Ok(Self {
            path,
            specs,
            sections,
            published,
        })
    }

    /// Verify the CRC-checked native file and its exact expected schema set.
    /// Missing and foreign schemas are never implicitly initialized/dropped.
    pub fn open(path: &Path, specs: &[ExtensionSpec]) -> Result<Self, Error> {
        let path = published_path(path)?;
        let specs = manifest(specs)?;
        let (_, candidate) = command_checkpoint::read_published_v2(&path)?;
        if !candidate.receipts.is_empty() {
            return Err(Error::UnexpectedReceipts);
        }
        let sections = decode(&specs, &candidate.state)?;
        Ok(Self {
            path,
            specs,
            sections,
            published: candidate.state,
        })
    }

    pub fn get(&self, schema: ExtensionSchema) -> Option<&[u8]> {
        let index = locate(&self.specs, schema.namespace).ok()?;
        (self.specs[index].schema.version == schema.version)
            .then(|| self.sections[index].as_slice())
    }

    /// Run one deterministic phase in canonical namespace order, with
    /// every processor reading the same immutable snapshot. The explicitly
    /// selected processors can replace only their own sections; all others
    /// stay unchanged. Unknown, duplicate or wrong-version callbacks and
    /// a stale owner are refused before any callback runs. A later failure
    /// discards all drafts and makes no native write.
    pub fn process<E>(
        &mut self,
        processors: &[ExtensionProcessor<E>],
    ) -> Result<bool, ExtensionPhaseError<E>> {
        let planned = plan_processors(&self.specs, processors)?;
        self.ensure_current()?;
        let staged = stage_processors(&self.specs, &self.sections, &planned)?;
        Ok(self.commit_staged(staged)?)
    }

    /// Explicitly upgrade selected schemas into one fresh destination,
    /// without writing to the original owner. The old and target manifests
    /// must cover exactly the same namespaces. Each changed schema needs
    /// one exact, increasing from/to converter; unchanged sections are
    /// validated with the target spec and copied byte-for-byte.
    pub fn upgrade_to<E>(
        &self,
        destination: &Path,
        target: &[ExtensionSpec],
        converters: &[ExtensionConverter<E>],
    ) -> Result<Self, ExtensionUpgradeError<E>> {
        let path = published_path(destination)?;
        let target = manifest(target)?;
        let planned = plan_converters(&self.specs, &target, converters)?;
        self.ensure_current()?;
        ensure_vacant(&path)?;
        let sections = stage_converters(&self.specs, &self.sections, &target, &planned)?;
        let published = encode(&target, &sections)?;
        self.ensure_current()?;
        CommandSession::create(&path, published.clone()).map_err(Error::from)?;
        Ok(Self {
            path,
            specs: target,
            sections,
            published,
        })
    }

    /// Publish an entire validated set. Neither the restored in-memory view
    /// nor the previous native file changes on a validation/staging error.
    /// Returns false for a byte-identical update, after checking ownership.
    pub fn replace(&mut self, sections: &[ExtensionSection<'_>]) -> Result<bool, Error> {
        let staged = stage_sections(&self.specs, sections)?;
        self.commit_staged(staged)
    }

    fn ensure_current(&self) -> Result<(), Error> {
        let (_, previous) = command_checkpoint::read_published_v2(&self.path)?;
        if previous.state != self.published || !previous.receipts.is_empty() {
            return Err(Error::StaleOwner);
        }
        Ok(())
    }

    fn commit_staged(&mut self, staged: Vec<Vec<u8>>) -> Result<bool, Error> {
        let published = encode(&self.specs, &staged)?;
        self.ensure_current()?;
        if published == self.published {
            return Ok(false);
        }
        command_checkpoint::save(&self.path, &published, &CommandReceipts::default())?;
        self.sections = staged;
        self.published = published;
        Ok(true)
    }
}

fn plan_processors<'a, E>(
    specs: &[ExtensionSpec],
    processors: &'a [ExtensionProcessor<E>],
) -> Result<Vec<Option<&'a ExtensionProcessor<E>>>, Error> {
    if processors.is_empty() || processors.len() > MAX_EXTENSIONS {
        return Err(Error::InvalidManifest);
    }
    let mut planned = vec![None; specs.len()];
    for processor in processors {
        let slot = locate(specs, processor.schema.namespace)?;
        if specs[slot].schema.version != processor.schema.version {
            return Err(Error::SchemaMismatch);
        }
        if planned[slot].replace(processor).is_some() {
            return Err(Error::DuplicateNamespace);
        }
    }
    Ok(planned)
}

fn stage_processors<E>(
    specs: &[ExtensionSpec],
    sections: &[Vec<u8>],
    planned: &[Option<&ExtensionProcessor<E>>],
) -> Result<Vec<Vec<u8>>, ExtensionPhaseError<E>> {
    stage_processors_at(specs, sections, planned, None)
}

fn stage_processors_at<E>(
    specs: &[ExtensionSpec],
    sections: &[Vec<u8>],
    planned: &[Option<&ExtensionProcessor<E>>],
    step: Option<ExtensionStep>,
) -> Result<Vec<Vec<u8>>, ExtensionPhaseError<E>> {
    let snapshot = ExtensionSnapshot {
        specs,
        sections,
        step,
    };
    let mut staged = sections.to_vec();
    let mut draft_total = 0;
    for (slot, processor) in planned.iter().enumerate() {
        let Some(processor) = processor else {
            continue;
        };
        let spec = specs[slot];
        let mut draft = ExtensionDraft {
            limit: spec.max_payload,
            bytes: Vec::new(),
            overflow: false,
        };
        (processor.process)(snapshot, &mut draft).map_err(|error| ExtensionPhaseError::Source {
            schema: processor.schema,
            error,
        })?;
        draft_total += draft.bytes.len();
        if draft.overflow || draft_total > MAX_EXTENSION_STATE_BYTES {
            return Err(Error::TooLarge.into());
        }
        validate_payload(spec, processor.schema.version, &draft.bytes)?;
        staged[slot] = draft.bytes;
    }
    Ok(staged)
}

fn plan_converters<'a, E>(
    specs: &[ExtensionSpec],
    target: &[ExtensionSpec],
    converters: &'a [ExtensionConverter<E>],
) -> Result<Vec<Option<&'a ExtensionConverter<E>>>, ExtensionUpgradeError<E>> {
    use ExtensionUpgradeError as UpgradeError;
    if !specs
        .iter()
        .map(|spec| spec.schema.namespace)
        .eq(target.iter().map(|spec| spec.schema.namespace))
    {
        return Err(UpgradeError::DifferentNamespaces);
    }
    if specs
        .iter()
        .zip(target)
        .any(|(old, new)| old.schema.version > new.schema.version)
    {
        return Err(UpgradeError::InvalidVersionOrder);
    }
    if specs
        .iter()
        .zip(target)
        .all(|(old, new)| old.schema == new.schema)
    {
        return Err(UpgradeError::NoSchemaChange);
    }
    if converters.len() > MAX_EXTENSIONS {
        return Err(Error::TooLarge.into());
    }
    let mut planned = vec![None; target.len()];
    for converter in converters {
        let slot = locate(specs, converter.from.namespace)?;
        if specs[slot].schema != converter.from
            || target[slot].schema != converter.to
            || converter.from == converter.to
        {
            return Err(UpgradeError::UnapprovedPair {
                from: converter.from,
                to: converter.to,
            });
        }
        if planned[slot].replace(converter).is_some() {
            return Err(Error::DuplicateNamespace.into());
        }
    }
    for (slot, (old, new)) in specs.iter().zip(target).enumerate() {
        if old.schema != new.schema && planned[slot].is_none() {
            return Err(UpgradeError::MissingConverter(new.schema));
        }
    }
    Ok(planned)
}

fn stage_converters<E>(
    specs: &[ExtensionSpec],
    previous: &[Vec<u8>],
    target: &[ExtensionSpec],
    planned: &[Option<&ExtensionConverter<E>>],
) -> Result<Vec<Vec<u8>>, ExtensionUpgradeError<E>> {
    use ExtensionUpgradeError as UpgradeError;
    let snapshot = ExtensionSnapshot {
        specs,
        sections: previous,
        step: None,
    };
    let mut sections = Vec::with_capacity(target.len());
    let mut retained_payload = 0;
    for (slot, converter) in planned.iter().enumerate() {
        let spec = target[slot];
        let bytes = if let Some(converter) = converter {
            let mut draft = ExtensionDraft {
                limit: spec.max_payload,
                bytes: Vec::new(),
                overflow: false,
            };
            (converter.convert)(snapshot, &mut draft).map_err(|error| UpgradeError::Converter {
                from: converter.from,
                to: converter.to,
                error,
            })?;
            if draft.overflow {
                return Err(Error::TooLarge.into());
            }
            draft.bytes
        } else {
            previous[slot].clone()
        };
        retained_payload += bytes.len();
        if retained_payload > MAX_EXTENSION_STATE_BYTES {
            return Err(Error::TooLarge.into());
        }
        validate_payload(spec, spec.schema.version, &bytes)?;
        sections.push(bytes);
    }
    Ok(sections)
}

fn ensure_vacant(path: &Path) -> Result<(), Error> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Err(Error::Storage(CheckpointError::Io(
            std::io::ErrorKind::AlreadyExists.into(),
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(Error::Storage(error.into())),
    }
}

fn published_path(path: &Path) -> Result<PathBuf, Error> {
    let name = path.file_name().ok_or(CheckpointError::InvalidPath)?;
    let reserved = b".simumonde-stage-";
    if name
        .as_encoded_bytes()
        .get(..reserved.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(reserved))
    {
        return Err(CheckpointError::InvalidPath.into());
    }
    std::path::absolute(path).map_err(|error| CheckpointError::Io(error).into())
}

fn valid_namespace(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAMESPACE_BYTES
        && name.split('.').all(|segment| {
            segment
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_lowercase)
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn manifest(specs: &[ExtensionSpec]) -> Result<Vec<ExtensionSpec>, Error> {
    if !(1..=MAX_EXTENSIONS).contains(&specs.len()) {
        return Err(Error::InvalidManifest);
    }
    let mut sorted = specs.to_vec();
    for spec in &sorted {
        if !valid_namespace(spec.schema.namespace) {
            return Err(Error::InvalidNamespace);
        }
        if spec.schema.version == 0 || spec.max_payload > MAX_SECTION_BYTES {
            return Err(Error::InvalidManifest);
        }
    }
    sorted.sort_unstable_by_key(|spec| spec.schema.namespace);
    if sorted
        .windows(2)
        .any(|pair| pair[0].schema.namespace == pair[1].schema.namespace)
    {
        return Err(Error::DuplicateNamespace);
    }
    Ok(sorted)
}

fn locate(specs: &[ExtensionSpec], name: &str) -> Result<usize, Error> {
    if !valid_namespace(name) {
        return Err(Error::InvalidNamespace);
    }
    specs
        .binary_search_by_key(&name, |spec| spec.schema.namespace)
        .map_err(|_| Error::UnknownNamespace)
}

fn validate_payload(spec: ExtensionSpec, version: u32, payload: &[u8]) -> Result<(), Error> {
    if spec.schema.version != version {
        return Err(Error::SchemaMismatch);
    }
    if payload.len() > spec.max_payload {
        return Err(Error::TooLarge);
    }
    if !(spec.validate)(payload) {
        return Err(Error::InvalidPayload);
    }
    Ok(())
}

fn stage_sections(
    specs: &[ExtensionSpec],
    rows: &[ExtensionSection<'_>],
) -> Result<Vec<Vec<u8>>, Error> {
    if rows.len() > MAX_EXTENSIONS {
        return Err(Error::TooLarge);
    }
    let mut total = MAGIC.len() + 2;
    let mut sections = vec![None; specs.len()];
    for row in rows {
        let index = locate(specs, row.schema.namespace)?;
        if sections[index].is_some() {
            return Err(Error::DuplicateNamespace);
        }
        total += 9 + row.schema.namespace.len() + row.payload.len().min(MAX_EXTENSION_STATE_BYTES);
        if total > MAX_EXTENSION_STATE_BYTES {
            return Err(Error::TooLarge);
        }
        validate_payload(specs[index], row.schema.version, row.payload)?;
        sections[index] = Some(row.payload);
    }
    sections
        .into_iter()
        .map(|payload| payload.map(<[u8]>::to_vec).ok_or(Error::MissingSection))
        .collect()
}

fn encode(specs: &[ExtensionSpec], sections: &[Vec<u8>]) -> Result<Vec<u8>, Error> {
    let size = MAGIC.len()
        + 2
        + specs
            .iter()
            .zip(sections)
            .map(|(spec, payload)| 9 + spec.schema.namespace.len() + payload.len())
            .sum::<usize>();
    if size > MAX_EXTENSION_STATE_BYTES {
        return Err(Error::TooLarge);
    }
    let mut bytes = Vec::with_capacity(size);
    bytes.extend_from_slice(MAGIC);
    let count = u16::try_from(specs.len()).map_err(|_| Error::TooLarge)?;
    bytes.extend_from_slice(&count.to_le_bytes());
    for (spec, payload) in specs.iter().zip(sections) {
        let namespace = spec.schema.namespace.as_bytes();
        bytes.push(u8::try_from(namespace.len()).map_err(|_| Error::TooLarge)?);
        bytes.extend_from_slice(&spec.schema.version.to_le_bytes());
        let length = u32::try_from(payload.len()).map_err(|_| Error::TooLarge)?;
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(namespace);
        bytes.extend_from_slice(payload);
    }
    Ok(bytes)
}

fn read<const N: usize>(data: &mut &[u8]) -> Result<[u8; N], Error> {
    let (head, tail) = data.split_first_chunk().ok_or(Error::Malformed)?;
    *data = tail;
    Ok(*head)
}

fn decode(specs: &[ExtensionSpec], bytes: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    if bytes.len() > MAX_EXTENSION_STATE_BYTES {
        return Err(Error::TooLarge);
    }
    let mut data = bytes.strip_prefix(MAGIC).ok_or(Error::Malformed)?;
    let count = usize::from(u16::from_le_bytes(read(&mut data)?));
    if count > MAX_EXTENSIONS {
        return Err(Error::TooLarge);
    }
    let mut sections = vec![None; specs.len()];
    let mut prior = None;
    for _ in 0..count {
        let name_len = usize::from(read::<1>(&mut data)?[0]);
        if !(1..=MAX_NAMESPACE_BYTES).contains(&name_len) {
            return Err(Error::InvalidNamespace);
        }
        let version = u32::from_le_bytes(read(&mut data)?);
        let payload_len =
            usize::try_from(u32::from_le_bytes(read(&mut data)?)).map_err(|_| Error::TooLarge)?;
        if payload_len > MAX_SECTION_BYTES {
            return Err(Error::TooLarge);
        }
        let (name, rest) = data.split_at_checked(name_len).ok_or(Error::Malformed)?;
        let name = std::str::from_utf8(name).map_err(|_| Error::InvalidNamespace)?;
        let index = locate(specs, name)?;
        if sections[index].is_some() {
            return Err(Error::DuplicateNamespace);
        }
        if prior.is_some_and(|prior| index <= prior) {
            return Err(Error::Noncanonical);
        }
        let (payload, rest) = rest.split_at_checked(payload_len).ok_or(Error::Malformed)?;
        validate_payload(specs[index], version, payload)?;
        sections[index] = Some(payload);
        data = rest;
        prior = Some(index);
    }
    if !data.is_empty() {
        return Err(Error::Malformed);
    }
    sections
        .into_iter()
        .map(|payload| payload.map(<[u8]>::to_vec).ok_or(Error::MissingSection))
        .collect()
}
