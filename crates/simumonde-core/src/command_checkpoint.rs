//! Single-file checkpoints of command state and receipts. This is native
//! persistence, not legacy world interchange or a power-loss-safe journal.
use crate::command_receipts::{
    CommandDigest, CommandReceipts, RECEIPT_SNAPSHOT_LIMIT, ReceiptError, ReceiptSnapshotError,
};
use std::fs::{File, OpenOptions, hard_link, remove_file, rename};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

mod writer;
pub use writer::{CheckpointChange, CheckpointUpdateError, CheckpointWriter, ExactReplacement};

const MAGIC_V1: &[u8; 8] = b"SMCMIT01";
const MAGIC_V2: &[u8; 8] = b"SMCMIT02";
const CRC_LEN: usize = 4;
const CRC32: [u32; 256] = crc_table();

pub const STATE_LIMIT: usize = 16 * 1024 * 1024;
const FILE_LIMIT: usize = MAGIC_V2.len() + 4 + STATE_LIMIT + RECEIPT_SNAPSHOT_LIMIT + CRC_LEN;
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum CheckpointError {
    Io(io::Error),
    InvalidPath,
    WriterBusy,
    StalePublication,
    Malformed,
    ChecksumMismatch,
    TooLarge,
    Receipts(ReceiptSnapshotError),
}

impl From<io::Error> for CheckpointError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub struct CommandCheckpoint {
    pub state: Vec<u8>,
    pub receipts: CommandReceipts<Vec<u8>>,
}

/// Replace the destination using a synced temporary file in the same directory.
/// The previous file is unchanged if staging fails. Use a private directory on
/// a local filesystem and serialize writers. This does not sync directory
/// metadata or promise recovery from power loss, nor validate opaque state.
///
/// V2 stores `SMCMIT02`, the little-endian u32 state length, state bytes,
/// native V1 receipt bytes, then the little-endian CRC-32/ISO-HDLC of all
/// preceding bytes. The checksum detects accidental corruption, not tampering.
pub fn save(
    path: &Path,
    state: &[u8],
    receipts: &CommandReceipts<Vec<u8>>,
) -> Result<(), CheckpointError> {
    publish(path, state, receipts, Publication::Replace)
}

/// Encode a complete canonical V2 checkpoint without opening a file.
/// This checks native framing and limits, not application semantics.
pub fn encode_v2(checkpoint: &CommandCheckpoint) -> Result<Vec<u8>, CheckpointError> {
    let (state_len, receipts, checksum) = v2_components(&checkpoint.state, &checkpoint.receipts)?;
    let mut bytes =
        Vec::with_capacity(MAGIC_V2.len() + 4 + checkpoint.state.len() + receipts.len() + CRC_LEN);
    for slice in [
        MAGIC_V2.as_slice(),
        &state_len,
        &checkpoint.state,
        &receipts,
        &checksum,
    ] {
        bytes.extend_from_slice(slice);
    }
    Ok(bytes)
}

type V2Components = ([u8; 4], Vec<u8>, [u8; CRC_LEN]);

fn v2_components(
    state: &[u8],
    receipts: &CommandReceipts<Vec<u8>>,
) -> Result<V2Components, CheckpointError> {
    if state.len() > STATE_LIMIT {
        return Err(CheckpointError::TooLarge);
    }
    let encoded = receipts.encode_v1().map_err(CheckpointError::Receipts)?;
    let state_len = (state.len() as u32).to_le_bytes();
    let checksum = crc32(&[MAGIC_V2, &state_len, state, &encoded]).to_le_bytes();
    Ok((state_len, encoded, checksum))
}

#[derive(Clone, Copy)]
enum Publication {
    Replace,
    Create,
}

fn publish(
    path: &Path,
    state: &[u8],
    receipts: &CommandReceipts<Vec<u8>>,
    publication: Publication,
) -> Result<(), CheckpointError> {
    #[cfg(test)]
    {
        publish_with(path, state, receipts, publication, |path, phase| {
            if phase == StagePhase::Synced {
                return test_sync_observer::observe(path);
            }
            Ok(())
        })?;
        // Do not return to the command caller before stopping at the
        // explicitly armed unit-test boundary. Production has no hook.
        if matches!(publication, Publication::Replace) {
            recovery_tests::after_test_publish();
        }
        Ok(())
    }
    #[cfg(not(test))]
    publish_with(path, state, receipts, publication, |_, _| Ok(()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StagePhase {
    HeaderWritten,
    Synced,
}

fn publish_with(
    path: &Path,
    state: &[u8],
    receipts: &CommandReceipts<Vec<u8>>,
    publication: Publication,
    stage_observer: impl Fn(&Path, StagePhase) -> io::Result<()>,
) -> Result<(), CheckpointError> {
    let (state_len, encoded, checksum) = v2_components(state, receipts)?;
    stage_and_publish(
        path,
        publication,
        |file, temporary| {
            file.write_all(MAGIC_V2)?;
            file.write_all(&state_len)?;
            stage_observer(temporary, StagePhase::HeaderWritten)?;
            file.write_all(state)?;
            file.write_all(&encoded)?;
            file.write_all(&checksum)
        },
        |temporary| stage_observer(temporary, StagePhase::Synced),
    )
}

fn stage_and_publish(
    path: &Path,
    publication: Publication,
    write: impl FnOnce(&mut File, &Path) -> io::Result<()>,
    after_sync: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), CheckpointError> {
    let destination = path.file_name().ok_or(CheckpointError::InvalidPath)?;
    let parent = path.parent().ok_or(CheckpointError::InvalidPath)?;
    let (temporary, mut file) = temporary_file(parent, destination)?;
    let staged = write(&mut file, &temporary).and_then(|()| file.sync_all());
    drop(file);
    let result = staged
        .and_then(|()| after_sync(&temporary))
        .and_then(|()| match publication {
            Publication::Replace => rename(&temporary, path),
            Publication::Create => hard_link(&temporary, path),
        });
    if result.is_err() || matches!(publication, Publication::Create) {
        // After a successful link, failure to remove the staging alias is
        // not an initialization error: the complete destination already exists.
        let _ = remove_file(&temporary);
    }
    result.map_err(CheckpointError::Io)
}

/// Shared no-clobber publication for a bounded, already validated artifact.
pub(crate) fn publish_new_bytes(path: &Path, bytes: &[u8]) -> Result<(), CheckpointError> {
    let path = std::path::absolute(path)?;
    ordinary_name(&path)?;
    stage_and_publish(
        &path,
        Publication::Create,
        |file, _| file.write_all(bytes),
        |_| Ok(()),
    )
}

fn temporary_file(parent: &Path, destination: &std::ffi::OsStr) -> io::Result<(PathBuf, File)> {
    for _ in 0..64 {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let filename = format!(".simumonde-stage-{}-{id}", std::process::id());
        // The staging name must never be the publication target itself,
        // including the ASCII case aliases of a case-insensitive filesystem.
        if destination
            .to_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(&filename))
        {
            continue;
        }
        let path = parent.join(filename);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free checkpoint staging name",
    ))
}

/// Result of a bounded inspection of one file's checkpoint envelope.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecoveryFile {
    ValidEnvelope,
    Missing,
    InvalidEnvelope,
    NotRegularFile,
    Unreadable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecoveryInspection {
    /// The caller's exact committed destination, never replaced by staging.
    pub committed: RecoveryFile,
    /// The explicitly supplied candidate; this is never authoritative.
    pub staging: RecoveryFile,
}

/// Diagnose an interruption in a private, quiescent checkpoint directory.
/// Both paths must belong to the same directory and staging must use the
/// native staging name shape. The caller supplies the candidate: staging
/// files do not record which destination they were written for.
/// No files are modified, promoted, removed or searched for. This checks
/// envelope framing/receipts/checksum (where present), not application state;
/// use the application's normal open/status to resume a committed file.
pub fn inspect_recovery(
    committed: &Path,
    staging: &Path,
) -> Result<RecoveryInspection, CheckpointError> {
    validate_recovery_paths(committed, staging)?;
    Ok(RecoveryInspection {
        committed: inspect_recovery_envelope(committed),
        staging: inspect_recovery_envelope(staging),
    })
}

/// Typed recovery observations distinguish an intact but incompatible payload
/// from invalid framing or checksum. Neither path is selected for recovery.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TypedRecoveryFile {
    ValidState,
    RejectedState,
    UnsupportedV1,
    Missing,
    InvalidEnvelope,
    NotRegularFile,
    Unreadable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TypedRecoveryInspection {
    pub committed: TypedRecoveryFile,
    pub staging: TypedRecoveryFile,
}

/// Inspect the exact committed path and one explicit stage in the same
/// private, quiescent directory. A pure validator sees only the state bytes
/// of each intact V2 envelope, never its receipts. The report leaks neither.
/// An intact legacy V1 envelope is classified but never sent to the validator.
/// No promotion, search, write, authentication, or authority inference takes
/// place, including when a stage is typed-valid and the destination is missing.
pub fn inspect_typed_recovery(
    committed: &Path,
    staging: &Path,
    validate: impl Fn(&[u8]) -> bool,
) -> Result<TypedRecoveryInspection, CheckpointError> {
    inspect_validated_recovery(committed, staging, |record| validate(&record.state))
}

/// Inspect two explicitly selected checkpoint locations without changing
/// either. Unlike `inspect_typed_recovery`, the application validator also
/// sees the decoded receipts and may reject them. It must not publish
/// state, disclose record content, or assume the stage belongs to the
/// named committed path. Only checked V2 envelopes reach the validator.
pub fn inspect_validated_recovery(
    committed: &Path,
    staging: &Path,
    validate: impl Fn(&CommandCheckpoint) -> bool,
) -> Result<TypedRecoveryInspection, CheckpointError> {
    use TypedRecoveryFile as Status;
    validate_recovery_paths(committed, staging)?;
    let inspect = |path: &Path| match inspect_recovery_bytes(path) {
        Ok(raw) => match decode(&raw) {
            Ok(_) if raw.starts_with(MAGIC_V1) => Status::UnsupportedV1,
            Ok(record) if validate(&record) => Status::ValidState,
            Ok(_) => Status::RejectedState,
            Err(_) => Status::InvalidEnvelope,
        },
        Err(status) => match status {
            RecoveryFile::Missing => Status::Missing,
            RecoveryFile::NotRegularFile => Status::NotRegularFile,
            RecoveryFile::Unreadable => Status::Unreadable,
            _ => Status::InvalidEnvelope,
        },
    };
    Ok(TypedRecoveryInspection {
        committed: inspect(committed),
        staging: inspect(staging),
    })
}

fn validate_recovery_paths(committed: &Path, staging: &Path) -> Result<(), CheckpointError> {
    ordinary_name(committed)?;
    let candidate = staging
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or(CheckpointError::InvalidPath)?;
    let (writer, attempt) = candidate
        .strip_prefix(".simumonde-stage-")
        .and_then(|suffix| suffix.split_once('-'))
        .ok_or(CheckpointError::InvalidPath)?;
    let decimal = |name: &str| !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit());
    let committed_name = committed.file_name().ok_or(CheckpointError::InvalidPath)?;
    if !decimal(writer)
        || writer.parse::<u32>().ok().is_none_or(|pid| pid == 0)
        || !decimal(attempt)
        || attempt.parse::<u64>().is_err()
        || committed_name
            .to_str()
            .is_some_and(|name| name.eq_ignore_ascii_case(candidate))
    {
        return Err(CheckpointError::InvalidPath);
    }
    fn parent(path: &Path) -> Result<PathBuf, CheckpointError> {
        let dir = path.parent().ok_or(CheckpointError::InvalidPath)?;
        Ok(if dir.as_os_str().is_empty() {
            Path::new(".").canonicalize()?
        } else {
            dir.canonicalize()?
        })
    }
    if parent(committed)? != parent(staging)? {
        return Err(CheckpointError::InvalidPath);
    }
    Ok(())
}

fn inspect_recovery_bytes(path: &Path) -> Result<Vec<u8>, RecoveryFile> {
    let io_status = |error: io::Error| {
        if error.kind() == io::ErrorKind::NotFound {
            RecoveryFile::Missing
        } else {
            RecoveryFile::Unreadable
        }
    };
    let metadata = std::fs::symlink_metadata(path).map_err(io_status)?;
    if !metadata.is_file() {
        return Err(RecoveryFile::NotRegularFile);
    }
    let file = File::open(path).map_err(io_status)?;
    if !file.metadata().map_err(io_status)?.is_file() {
        return Err(RecoveryFile::NotRegularFile);
    }
    read_bytes(file).map_err(|error| match error {
        CheckpointError::Io(error) => io_status(error),
        _ => RecoveryFile::InvalidEnvelope,
    })
}

fn inspect_recovery_envelope(path: &Path) -> RecoveryFile {
    match inspect_recovery_bytes(path) {
        Ok(raw) if decode(&raw).is_ok() => RecoveryFile::ValidEnvelope,
        Ok(_) => RecoveryFile::InvalidEnvelope,
        Err(status) => status,
    }
}

/// Open either a legacy V1 file without a checksum or a protected V2
/// file. Reject malformed framing and receipts before returning state.
pub fn load(path: &Path) -> Result<CommandCheckpoint, CheckpointError> {
    decode(&read_bytes(File::open(path)?)?)
}

fn read_bytes(file: File) -> Result<Vec<u8>, CheckpointError> {
    let mut buffer = Vec::new();
    file.take((FILE_LIMIT + 1) as u64)
        .read_to_end(&mut buffer)?;
    if buffer.len() > FILE_LIMIT {
        return Err(CheckpointError::TooLarge);
    }
    Ok(buffer)
}

fn decode(buffer: &[u8]) -> Result<CommandCheckpoint, CheckpointError> {
    let (body, checksum) = if let Some(body) = buffer.strip_prefix(MAGIC_V2) {
        let payload_len = body
            .len()
            .checked_sub(CRC_LEN)
            .ok_or(CheckpointError::Malformed)?;
        let (body, tail) = body.split_at(payload_len);
        let checksum = <[u8; CRC_LEN]>::try_from(tail).map_err(|_| CheckpointError::Malformed)?;
        (body, Some(u32::from_le_bytes(checksum)))
    } else {
        (
            buffer
                .strip_prefix(MAGIC_V1)
                .ok_or(CheckpointError::Malformed)?,
            None,
        )
    };
    let (len, body) = body
        .split_first_chunk::<4>()
        .ok_or(CheckpointError::Malformed)?;
    let state_len = u32::from_le_bytes(*len);
    if state_len > STATE_LIMIT as u32 {
        return Err(CheckpointError::TooLarge);
    }
    let (state, encoded) = body
        .split_at_checked(state_len as usize)
        .ok_or(CheckpointError::Malformed)?;
    let mut receipts = CommandReceipts::default();
    receipts
        .restore_v1(encoded)
        .map_err(CheckpointError::Receipts)?;
    if let Some(expected) = checksum
        && crc32(&[&buffer[..buffer.len() - CRC_LEN]]) != expected
    {
        return Err(CheckpointError::ChecksumMismatch);
    }
    Ok(CommandCheckpoint {
        state: state.to_vec(),
        receipts,
    })
}

fn ordinary_name(path: &Path) -> Result<(), CheckpointError> {
    let name = path.file_name().ok_or(CheckpointError::InvalidPath)?;
    let bytes = name.as_encoded_bytes();
    let prefix = b".simumonde-stage-";
    if bytes
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    {
        return Err(CheckpointError::InvalidPath);
    }
    Ok(())
}

/// Load the caller's known published V1 or V2 checkpoint from a private,
/// quiescent directory. Rejects staged names and final-component links.
/// A legacy V1 envelope has no checksum. This guards the path and wire
/// framing; the application must still validate ownership and state.
pub fn load_published(path: &Path) -> Result<CommandCheckpoint, CheckpointError> {
    decode(&read_published_bytes(path)?)
}

/// Load only the named unchecksummed native V1 publication. This is
/// intended for explicit typed migration, not validation of provenance.
pub fn load_published_v1(path: &Path) -> Result<CommandCheckpoint, CheckpointError> {
    let bytes = read_published_bytes(path)?;
    if !bytes.starts_with(MAGIC_V1) {
        return Err(CheckpointError::Malformed);
    }
    decode(&bytes)
}

/// Read a bounded CRC-checked V2 envelope once, retaining the exact bytes
/// for comparison. Rejects reserved staging paths and source symlinks.
/// Callers still validate application state and identify the published path.
pub fn read_published_v2(source: &Path) -> Result<(Vec<u8>, CommandCheckpoint), CheckpointError> {
    let bytes = read_published_bytes(source)?;
    let checkpoint = decode_v2(&bytes)?;
    Ok((bytes, checkpoint))
}

fn read_published_bytes(source: &Path) -> Result<Vec<u8>, CheckpointError> {
    ordinary_name(source)?;
    // The operator identifies the authoritative destination in a private,
    // quiescent directory. Never follow a final-component symlink or read
    // a known staging name. This is not provenance checking of arbitrary copies.
    let metadata = std::fs::symlink_metadata(source)?;
    if !metadata.is_file() {
        return Err(CheckpointError::InvalidPath);
    }
    let file = File::open(source)?;
    if !file.metadata()?.is_file() {
        return Err(CheckpointError::InvalidPath);
    }
    read_bytes(file)
}

/// Decode bytes supplied by a caller that owns their acquisition. Verify
/// bounded framing, checksum and generic receipt structure, not provenance
/// or application state. Unchecksummed legacy V1 bytes are refused.
pub fn decode_v2(bytes: &[u8]) -> Result<CommandCheckpoint, CheckpointError> {
    if bytes.len() > FILE_LIMIT {
        return Err(CheckpointError::TooLarge);
    }
    if !bytes.starts_with(MAGIC_V2) {
        return Err(CheckpointError::Malformed);
    }
    decode(bytes)
}

/// Read one published V2 envelope, validate its typed contents, and copy
/// the exact verified bytes to a new unused path. Reserved staging names
/// and final-component source symlinks are refused. The typed validator
/// operates on the same bytes eventually copied, not a second file read.
/// Caller supplies the known authoritative source in a private, quiescent
/// filesystem; this does not establish provenance or power-loss durability.
pub fn backup_validated<E>(
    source: &Path,
    destination: &Path,
    validate: impl FnOnce(&CommandCheckpoint) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<CheckpointError>,
{
    ordinary_name(destination)?;
    let (bytes, checkpoint) = read_published_v2(source)?;
    validate(&checkpoint)?;
    let destination = std::path::absolute(destination).map_err(CheckpointError::Io)?;
    stage_and_publish(
        &destination,
        Publication::Create,
        |file, _| file.write_all(&bytes),
        |_| Ok(()),
    )?;
    Ok(())
}

// Reflected polynomial; CRC-32/ISO-HDLC initializes and finalizes with
// all bits set. A table keeps checksum time linear with one lookup per byte.
const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut x = i as u32;
        let mut bit = 0;
        while bit < 8 {
            x = (x >> 1) ^ if x & 1 == 1 { 0xedb8_8320 } else { 0 };
            bit += 1;
        }
        table[i] = x;
        i += 1;
    }
    table
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = u32::MAX;
    for &part in parts {
        for &byte in part {
            let slot = (crc as u8 ^ byte) as usize;
            crc = (crc >> 8) ^ CRC32[slot];
        }
    }
    !crc
}

/// Single local writer for a previously initialized checkpoint. The session
/// keeps state private so that updates cannot bypass the receipt transaction.
/// It does not lock the file: callers must not open concurrent writers.
pub struct CommandSession {
    path: PathBuf,
    checkpoint: CommandCheckpoint,
}

impl CommandSession {
    /// Atomically create a new V2 checkpoint with no previous receipts.
    /// The fully written, synced stage is linked into place without replacing
    /// any existing destination, even if its contents are invalid.
    ///
    /// Requires a private directory on a local filesystem supporting hard
    /// links. It does not lock writers, sync directory metadata, or qualify
    /// recovery after loss of power.
    pub fn create(path: &Path, state: Vec<u8>) -> Result<Self, CheckpointError> {
        let path = std::path::absolute(path)?;
        let receipts = CommandReceipts::default();
        publish(&path, &state, &receipts, Publication::Create)?;
        Ok(Self {
            path,
            checkpoint: CommandCheckpoint { state, receipts },
        })
    }

    /// Create a fresh published checkpoint rather than a reserved staging
    /// location, under the same no-clobber contract as `create`.
    pub fn create_published(path: &Path, state: Vec<u8>) -> Result<Self, CheckpointError> {
        ordinary_name(path)?;
        Self::create(path, state)
    }

    /// Create a new session from the exact bounded V2 bytes of a caller's
    /// already selected native candidate. This validates the envelope again
    /// and publishes with no-clobber semantics. Application setup and typed
    /// contents must be checked before invoking this operation.
    pub fn create_from_v2(path: &Path, bytes: &[u8]) -> Result<Self, CheckpointError> {
        let checkpoint = decode_v2(bytes)?;
        let path = std::path::absolute(path)?;
        ordinary_name(&path)?;
        stage_and_publish(
            &path,
            Publication::Create,
            |file, _| file.write_all(bytes),
            |_| Ok(()),
        )?;
        Ok(Self { path, checkpoint })
    }

    /// Open an existing checkpoint. A missing or corrupt file is an error,
    /// never an instruction to silently reset the simulation.
    pub fn open(path: &Path) -> Result<Self, CheckpointError> {
        let path = std::path::absolute(path)?;
        let checkpoint = load(&path)?;
        Ok(Self { path, checkpoint })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub fn state(&self) -> &[u8] {
        &self.checkpoint.state
    }

    /// Read the exact published V2 bytes of this session without writing or
    /// reopening it. The bounded file read must match both the live state and
    /// the live ordered receipt window; a replaced or malformed source is not
    /// an instruction to export an older checkpoint or promote staging.
    pub fn published_v2_bytes(&self) -> Result<Vec<u8>, CheckpointError> {
        let (bytes, published) = read_published_v2(&self.path)?;
        if !self.matches_checkpoint(&published)? {
            return Err(CheckpointError::Malformed);
        }
        Ok(bytes)
    }

    /// Compare complete state and the ordered bounded receipt window against
    /// the in-memory owner without reopening or changing either checkpoint.
    pub fn matches_checkpoint(
        &self,
        candidate: &CommandCheckpoint,
    ) -> Result<bool, CheckpointError> {
        let canonical_receipts = |receipts: &CommandReceipts<Vec<u8>>| {
            receipts.encode_v1().map_err(CheckpointError::Receipts)
        };
        Ok(candidate.state == self.checkpoint.state
            && canonical_receipts(&candidate.receipts)?
                == canonical_receipts(&self.checkpoint.receipts)?)
    }

    /// Look up the exact retained receipt without applying or recording a command.
    pub fn lookup_receipt(
        &self,
        key: &str,
        digest: CommandDigest,
    ) -> Result<Option<&[u8]>, ReceiptError> {
        self.checkpoint
            .receipts
            .lookup(key, digest)
            .map(|value| value.map(Vec::as_slice))
    }

    /// Submit using the cooperative, per-directory writer lease. Under the
    /// lease the exact published state and ordered receipts must match the
    /// session before either command replay or application. A stale owner
    /// must reopen the committed checkpoint rather than overwrite it.
    /// Legacy V1 publications remain readable; a successful new commit
    /// writes the current V2 framing. External writers must also cooperate.
    pub fn submit_cooperative<A>(
        &mut self,
        key: &str,
        digest: CommandDigest,
        apply: impl FnOnce(&mut Vec<u8>) -> Result<Vec<u8>, A>,
    ) -> Result<
        crate::command_transaction::CommandOutcome<Vec<u8>>,
        crate::command_transaction::CommandError<A, CheckpointError>,
    > {
        self.cooperative_inner(key, digest, apply, false)
    }

    /// The guarded owner must still refer to the current canonical V2
    /// publication, including every retained receipt, under the writer lease.
    pub(crate) fn submit_cooperative_exact_v2<A>(
        &mut self,
        key: &str,
        digest: CommandDigest,
        apply: impl FnOnce(&mut Vec<u8>) -> Result<Vec<u8>, A>,
    ) -> Result<
        crate::command_transaction::CommandOutcome<Vec<u8>>,
        crate::command_transaction::CommandError<A, CheckpointError>,
    > {
        self.cooperative_inner(key, digest, apply, true)
    }

    fn cooperative_inner<A>(
        &mut self,
        key: &str,
        digest: CommandDigest,
        apply: impl FnOnce(&mut Vec<u8>) -> Result<Vec<u8>, A>,
        exact_v2: bool,
    ) -> Result<
        crate::command_transaction::CommandOutcome<Vec<u8>>,
        crate::command_transaction::CommandError<A, CheckpointError>,
    > {
        use crate::command_transaction::{CommandError, execute};
        let writer = CheckpointWriter::acquire(&self.path).map_err(CommandError::Persist)?;
        let path = writer.path();
        let before = read_published_bytes(path).map_err(CommandError::Persist)?;
        if exact_v2 && before != encode_v2(&self.checkpoint).map_err(CommandError::Persist)? {
            return Err(CommandError::Persist(CheckpointError::StalePublication));
        }
        let latest = decode(&before).map_err(CommandError::Persist)?;
        if !self
            .matches_checkpoint(&latest)
            .map_err(CommandError::Persist)?
        {
            return Err(CommandError::Persist(CheckpointError::StalePublication));
        }
        execute(
            &mut self.checkpoint.state,
            &mut self.checkpoint.receipts,
            key,
            digest,
            apply,
            |state, receipts| {
                if read_published_bytes(path)? != before {
                    return Err(CheckpointError::StalePublication);
                }
                save(path, state, receipts)
            },
        )
    }

    pub fn submit<A>(
        &mut self,
        key: &str,
        digest: crate::command_receipts::CommandDigest,
        apply: impl FnOnce(&mut Vec<u8>) -> Result<Vec<u8>, A>,
    ) -> Result<
        crate::command_transaction::CommandOutcome<Vec<u8>>,
        crate::command_transaction::CommandError<A, CheckpointError>,
    > {
        crate::command_transaction::execute(
            &mut self.checkpoint.state,
            &mut self.checkpoint.receipts,
            key,
            digest,
            apply,
            |state, receipts| save(&self.path, state, receipts),
        )
    }
}

/// Unit-test seam at the actual native sync/pre-publication boundary.
/// This module and its call site are absent from non-test builds.
#[cfg(test)]
pub(crate) mod test_sync_observer {
    use std::{cell::Cell, io, path::Path};

    type Observer = fn(&Path) -> io::Result<()>;

    thread_local! {
        static OBSERVER: Cell<Option<Observer>> = const { Cell::new(None) };
    }

    pub(super) fn observe(path: &Path) -> io::Result<()> {
        OBSERVER
            .with(Cell::get)
            .map_or(Ok(()), |observer| observer(path))
    }

    pub(crate) fn scoped<T>(observer: Observer, test: impl FnOnce() -> T) -> T {
        struct Reset(Option<Observer>);
        impl Drop for Reset {
            fn drop(&mut self) {
                OBSERVER.set(self.0);
            }
        }
        let _reset = Reset(OBSERVER.replace(Some(observer)));
        test()
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use std::process::{Child, Command};
    use std::time::{Duration, Instant};

    const CHILD_PHASE: &str = "SIMUMONDE_INTERRUPT_CHECKPOINT_TEST_PHASE";
    const CHILD_DIR: &str = "SIMUMONDE_INTERRUPT_CHECKPOINT_TEST_DIR";

    const COMMITTED_CHILD_DIR: &str = "SIMUMONDE_INTERRUPT_AFTER_COMMIT_TEST_DIR";
    const RECONCILE_CHILD_DIR: &str = "SIMUMONDE_RECONCILE_AFTER_COMMIT_TEST_DIR";
    const LOST_ACK_KEY: &str = "lost-ack-receipt-0001";
    const NEXT_KEY: &str = "lost-ack-receipt-0002";

    thread_local! {
        static POST_PUBLISH_TEST_DIR: std::cell::RefCell<Option<PathBuf>> = const {
            std::cell::RefCell::new(None)
        };
    }

    pub(super) fn after_test_publish() {
        POST_PUBLISH_TEST_DIR.with(|slot| {
            let dir = slot.borrow();
            if let Some(dir) = dir.as_ref() {
                std::fs::write(dir.join("after-publish-tmp"), b"published").unwrap();
                std::fs::rename(dir.join("after-publish-tmp"), dir.join("after-publish")).unwrap();
                loop {
                    std::thread::park_timeout(Duration::from_secs(60));
                }
            }
        });
    }

    #[test]
    fn child_commits_without_acknowledging() {
        use crate::scheduler_checkpoint::PersistentClock;
        let Some(dir) = std::env::var_os(COMMITTED_CHILD_DIR).map(PathBuf::from) else {
            return;
        };
        let mut clock = PersistentClock::open(&dir.join("committed")).unwrap();
        POST_PUBLISH_TEST_DIR.set(Some(dir.clone()));
        clock.advance(LOST_ACK_KEY, 300.0).unwrap();
        std::fs::write(dir.join("acknowledged"), b"unexpected acknowledgement").unwrap();
    }

    #[test]
    fn child_checks_retained_receipt_and_then_submits_new_command() {
        use crate::command_transaction::CommandOutcome;
        use crate::scheduler_checkpoint::{ClockReceiptCheck, PersistentClock};
        let Some(dir) = std::env::var_os(RECONCILE_CHILD_DIR).map(PathBuf::from) else {
            return;
        };
        let path = dir.join("committed");
        let before = std::fs::read(&path).unwrap();
        assert_eq!(
            PersistentClock::check_receipt(&path, LOST_ACK_KEY, 300.0, false).unwrap(),
            ClockReceiptCheck::Matched { ticks: 3 }
        );
        assert_eq!(
            PersistentClock::check_receipt(&path, LOST_ACK_KEY, 300.0, true).unwrap(),
            ClockReceiptCheck::Conflict
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let mut clock = PersistentClock::open(&path).unwrap();
        assert_eq!(clock.counters().unwrap().ticks, 3);
        assert_eq!(
            clock.advance(NEXT_KEY, 100.0).unwrap(),
            CommandOutcome::Applied(1)
        );
        assert_eq!(clock.counters().unwrap().ticks, 4);
    }

    #[test]
    fn killed_after_publish_before_ack_preserves_receipt_and_allows_next_command() {
        use crate::scheduler::Config;
        use crate::scheduler_checkpoint::{ClockReceiptCheck, PersistentClock};
        let dir = TempDir(std::env::temp_dir().join(format!(
            "simumonde-kill-after-publish-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        )));
        std::fs::create_dir(&dir.0).unwrap();
        let path = dir.0.join("committed");
        PersistentClock::create(&path, Config::default()).unwrap();
        assert_eq!(
            PersistentClock::check_receipt(&path, LOST_ACK_KEY, 300.0, false).unwrap(),
            ClockReceiptCheck::UnknownOrEvicted
        );

        let spawn = |test, key| {
            ChildGuard(
                Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", test])
                    .env(key, &dir.0)
                    .spawn()
                    .unwrap(),
            )
        };
        let mut writer = spawn(
            "command_checkpoint::recovery_tests::child_commits_without_acknowledging",
            COMMITTED_CHILD_DIR,
        );
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if std::fs::read(dir.0.join("after-publish")).as_deref().ok() == Some(b"published") {
                break;
            }
            assert!(
                writer.0.try_wait().unwrap().is_none(),
                "writer exited before post-publish seam"
            );
            assert!(
                Instant::now() < until,
                "writer never reached post-publish seam"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!dir.0.join("acknowledged").exists());
        writer.0.kill().unwrap();
        let wait = |child: &mut Child| {
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(status) = child.try_wait().unwrap() {
                    break status;
                }
                assert!(Instant::now() < until, "child did not exit");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        assert!(!wait(&mut writer.0).success());
        assert!(!dir.0.join("acknowledged").exists());

        let mut receiver = spawn(
            "command_checkpoint::recovery_tests::child_checks_retained_receipt_and_then_submits_new_command",
            RECONCILE_CHILD_DIR,
        );
        assert!(wait(&mut receiver.0).success());
        assert_eq!(
            PersistentClock::open(&path)
                .unwrap()
                .counters()
                .unwrap()
                .ticks,
            4
        );
        assert_eq!(
            PersistentClock::check_receipt(&path, LOST_ACK_KEY, 300.0, false).unwrap(),
            ClockReceiptCheck::Matched { ticks: 3 }
        );
        assert_eq!(
            PersistentClock::check_receipt(&path, NEXT_KEY, 100.0, false).unwrap(),
            ClockReceiptCheck::Matched { ticks: 1 }
        );
    }

    #[test]
    fn child_write() {
        let Some(dir) = std::env::var_os(CHILD_DIR).map(PathBuf::from) else {
            return;
        };
        let phase = if std::env::var_os(CHILD_PHASE).is_some() {
            StagePhase::Synced
        } else {
            StagePhase::HeaderWritten
        };
        let next = load(&dir.join("next")).unwrap();
        publish_with(
            &dir.join("committed"),
            &next.state,
            &next.receipts,
            Publication::Replace,
            |stage, observed| {
                if phase != observed {
                    return Ok(());
                }
                std::fs::write(
                    dir.join("ready-tmp"),
                    stage.file_name().unwrap().as_encoded_bytes(),
                )?;
                std::fs::rename(dir.join("ready-tmp"), dir.join("ready"))?;
                loop {
                    std::thread::park_timeout(Duration::from_secs(60));
                }
            },
        )
        .unwrap();
    }

    struct ChildGuard(Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn killed_writer_leaves_only_the_previous_target_authoritative() {
        assert_interruption(false);
    }

    #[test]
    fn killed_writer_cannot_publish_a_synced_next_clock() {
        assert_interruption(true);
    }

    fn assert_interruption(synced: bool) {
        let dir = TempDir(std::env::temp_dir().join(format!(
            "simumonde-interrupted-checkpoint-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        )));
        std::fs::create_dir(&dir.0).unwrap();
        let committed = dir.0.join("committed");
        use crate::scheduler::Config;
        use crate::scheduler_checkpoint::PersistentClock;
        let mut clock = PersistentClock::create(&committed, Config::default()).unwrap();
        clock.advance("interrupted-backup-0001", 250.0).unwrap();
        let old_state = load(&committed).unwrap().state;
        let previous = std::fs::read(&committed).unwrap();
        let next = dir.0.join("next");
        PersistentClock::backup(&committed, &next).unwrap();
        PersistentClock::open(&next)
            .unwrap()
            .advance("interrupted-backup-0002", 600.0)
            .unwrap();
        let next_bytes = std::fs::read(&next).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "command_checkpoint::recovery_tests::child_write"])
            .env(CHILD_DIR, &dir.0);
        if synced {
            child.env(CHILD_PHASE, "after-sync");
        }
        let mut writer = ChildGuard(child.spawn().unwrap());
        let until = Instant::now() + Duration::from_secs(10);
        let stage = loop {
            if let Ok(name) = std::fs::read_to_string(dir.0.join("ready"))
                && !name.is_empty()
            {
                break dir.0.join(name);
            }
            assert!(
                writer.0.try_wait().unwrap().is_none(),
                "writer exited before staging"
            );
            assert!(Instant::now() < until, "writer never staged");
            std::thread::sleep(Duration::from_millis(10));
        };
        writer.0.kill().unwrap();
        assert!(!writer.0.wait().unwrap().success());
        let unfinished = std::fs::read(&stage).unwrap();
        if synced {
            assert_eq!(unfinished, next_bytes);
        } else {
            assert_eq!(unfinished, next_bytes[..12]);
        }
        assert!(PersistentClock::compare(&committed, &stage).is_err());
        assert_eq!(
            inspect_recovery(&committed, &stage).unwrap(),
            RecoveryInspection {
                committed: RecoveryFile::ValidEnvelope,
                staging: if synced {
                    RecoveryFile::ValidEnvelope
                } else {
                    RecoveryFile::InvalidEnvelope
                },
            }
        );
        assert_eq!(load(&committed).unwrap().state, old_state);
        let backup = dir.0.join("clock.backup");
        PersistentClock::backup(&committed, &backup).unwrap();
        assert_eq!(std::fs::read(&backup).unwrap(), previous);
        assert!(
            PersistentClock::compare(&committed, &backup)
                .unwrap()
                .exact_bytes
        );
        assert!(
            !PersistentClock::compare(&committed, &next)
                .unwrap()
                .exact_bytes
        );
        let mut reopened = PersistentClock::open(&backup).unwrap();
        assert!(matches!(
            reopened.advance("interrupted-backup-0001", 250.0).unwrap(),
            crate::command_transaction::CommandOutcome::Replayed(_)
        ));
        assert_eq!(std::fs::read(&committed).unwrap(), previous);
        assert_eq!(std::fs::read(&stage).unwrap(), unfinished);

        // A complete envelope can also be unpublished (e.g. killed after
        // staging and before rename). The inspector must not promote it.
        save(&stage, b"unpublished", &CommandReceipts::default()).unwrap();
        let complete = std::fs::read(&stage).unwrap();
        let missing = dir.0.join("unpublished-target");
        assert_eq!(
            inspect_recovery(&missing, &stage).unwrap(),
            RecoveryInspection {
                committed: RecoveryFile::Missing,
                staging: RecoveryFile::ValidEnvelope,
            }
        );
        assert!(load(&missing).is_err());
        assert!(!missing.exists());
        assert_eq!(std::fs::read(stage).unwrap(), complete);
    }
}
