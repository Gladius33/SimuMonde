use super::{CheckpointError, ordinary_name};
use std::fs::{File, OpenOptions, canonicalize, symlink_metadata};
use std::io;
use std::path::{Path, PathBuf};

const LOCK_NAME: &str = ".simumonde-writer-lock";

/// Exclusive, non-blocking lease for cooperating writers in one private
/// directory. The kernel releases the lock when this handle closes or its
/// process exits. The empty sidecar deliberately stays in place: deleting it
/// while any writer could be active would split the lock into two identities.
///
/// All concurrent writers must take this lock; it is not protection against
/// another program that ignores advisory locks, against changes to the lock
/// file or directory, or against two published path aliases in distinct
/// directories. Use a private local filesystem with reliable file locking.
pub struct CheckpointWriter {
    pub(super) path: PathBuf,
    _lease: File,
}

impl CheckpointWriter {
    /// Acquire a lease for an existing ordinary destination. Resolve parent
    /// aliases first so distinct spellings of a directory use the same lock.
    /// No state is read or written on contention, and no existing sidecar is
    /// truncated. Refuse nonempty sidecars or final-component symlinks.
    pub fn acquire(path: &Path) -> Result<Self, CheckpointError> {
        ordinary_name(path)?;
        let absolute = std::path::absolute(path)?;
        let name = absolute.file_name().ok_or(CheckpointError::InvalidPath)?;
        if name
            .as_encoded_bytes()
            .eq_ignore_ascii_case(LOCK_NAME.as_bytes())
        {
            return Err(CheckpointError::InvalidPath);
        }
        let parent = canonicalize(absolute.parent().ok_or(CheckpointError::InvalidPath)?)?;
        let path = parent.join(name);
        if !symlink_metadata(&path)?.is_file() {
            return Err(CheckpointError::InvalidPath);
        }
        let lease = lock_open(&parent.join(LOCK_NAME))?;
        match lease.try_lock() {
            Ok(()) => Ok(Self {
                path,
                _lease: lease,
            }),
            Err(std::fs::TryLockError::WouldBlock) => Err(CheckpointError::WriterBusy),
            Err(std::fs::TryLockError::Error(error)) => Err(error.into()),
        }
    }

    /// The published path as resolved when the writer acquired its lease.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn lock_open(path: &Path) -> Result<File, CheckpointError> {
    let open = || {
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        options
    };
    let lease = match open().create_new(true).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let metadata = symlink_metadata(path)?;
            if !metadata.is_file() || metadata.len() != 0 {
                return Err(CheckpointError::InvalidPath);
            }
            open().open(path)?
        }
        Err(error) => return Err(error.into()),
    };
    let metadata = lease.metadata()?;
    if !metadata.is_file() || metadata.len() != 0 {
        return Err(CheckpointError::InvalidPath);
    }
    Ok(lease)
}
