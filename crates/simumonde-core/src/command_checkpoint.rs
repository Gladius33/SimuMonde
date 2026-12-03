//! Single-file checkpoints of command state and receipts. This is native
//! persistence, not legacy world interchange or a power-loss-safe journal.
use crate::command_receipts::{CommandReceipts, RECEIPT_SNAPSHOT_LIMIT, ReceiptSnapshotError};
use std::fs::{File, OpenOptions, remove_file, rename};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAGIC: &[u8; 8] = b"SMCMIT01";
pub const STATE_LIMIT: usize = 16 * 1024 * 1024;
const FILE_LIMIT: usize = MAGIC.len() + 4 + STATE_LIMIT + RECEIPT_SNAPSHOT_LIMIT;
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum CheckpointError {
    Io(io::Error),
    InvalidPath,
    Malformed,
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
pub fn save(
    path: &Path,
    state: &[u8],
    receipts: &CommandReceipts<Vec<u8>>,
) -> Result<(), CheckpointError> {
    if state.len() > STATE_LIMIT {
        return Err(CheckpointError::TooLarge);
    }
    let encoded = receipts.encode_v1().map_err(CheckpointError::Receipts)?;
    if path.file_name().is_none() {
        return Err(CheckpointError::InvalidPath);
    }
    let parent = path.parent().ok_or(CheckpointError::InvalidPath)?;
    let (temporary, mut file) = temporary_file(parent)?;
    let staged = (|| {
        file.write_all(MAGIC)?;
        file.write_all(&(state.len() as u32).to_le_bytes())?;
        file.write_all(state)?;
        file.write_all(&encoded)?;
        file.sync_all()
    })();
    drop(file);
    let result = staged.and_then(|()| rename(&temporary, path));
    if result.is_err() {
        let _ = remove_file(&temporary);
    }
    result.map_err(CheckpointError::Io)
}

fn temporary_file(parent: &Path) -> io::Result<(PathBuf, File)> {
    for _ in 0..64 {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".simumonde-stage-{}-{id}", std::process::id()));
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

/// Open the committed file only. Reject corrupt framing and malformed receipts
/// before returning either state or receipts. Content bytes are caller-owned.
pub fn load(path: &Path) -> Result<CommandCheckpoint, CheckpointError> {
    let mut buffer = Vec::new();
    File::open(path)?
        .take((FILE_LIMIT + 1) as u64)
        .read_to_end(&mut buffer)?;
    if buffer.len() > FILE_LIMIT {
        return Err(CheckpointError::TooLarge);
    }
    let body = buffer
        .strip_prefix(MAGIC)
        .ok_or(CheckpointError::Malformed)?;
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
    Ok(CommandCheckpoint {
        state: state.to_vec(),
        receipts,
    })
}

/// Single local writer for a previously initialized checkpoint. The session
/// keeps state private so that updates cannot bypass the receipt transaction.
/// It does not lock the file: callers must not open concurrent writers.
pub struct CommandSession {
    path: PathBuf,
    checkpoint: CommandCheckpoint,
}

impl CommandSession {
    /// Open an existing checkpoint. A missing or corrupt file is an error,
    /// never an instruction to silently reset the simulation.
    pub fn open(path: &Path) -> Result<Self, CheckpointError> {
        let path = std::path::absolute(path)?;
        let checkpoint = load(&path)?;
        Ok(Self { path, checkpoint })
    }

    pub fn state(&self) -> &[u8] {
        &self.checkpoint.state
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
