use super::{
    CheckpointError, CommandCheckpoint, encode_v2, ordinary_name, read_published_bytes,
    read_published_v2, save,
};
use std::fs::{File, OpenOptions, canonicalize, symlink_metadata};
use std::io;
use std::path::{Path, PathBuf};

const LOCK_NAME: &str = ".simumonde-writer-lock";

/// Return a read-only result or publish the staged state and receipts together.
pub enum CheckpointChange<T> {
    Keep(T),
    Replace(T),
}

/// Result of an exact replacement retried after an unknown acknowledgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExactReplacement {
    Published,
    AlreadyExact,
}

#[derive(Debug)]
pub enum CheckpointUpdateError<E> {
    Checkpoint(CheckpointError),
    Apply(E),
}

/// Exclusive, non-blocking lease for cooperating writers in one private
/// directory. Dropping this owner explicitly unlocks before closing the
/// handle; the kernel also releases an abandoned lock when all corresponding
/// handles close. The empty sidecar deliberately stays in place: deleting it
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

impl Drop for CheckpointWriter {
    fn drop(&mut self) {
        // On Unix a concurrent fork can briefly retain this open description
        // before exec closes its copy. Release at the end of our logical lease,
        // not at the last close of that description. Closing is the fallback
        // if the filesystem reports an unlock error; Drop cannot return it.
        let _ = self._lease.unlock();
    }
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

    /// Read and stage one bounded V2 checkpoint under the same cooperative
    /// lease. Failures never publish a candidate. The callback must confine
    /// its effects to the candidate. A changed publication observed during
    /// the callback is refused even for a replay, but this comparison is not
    /// atomic against another program that ignores the lease.
    pub fn update<T, E>(
        &mut self,
        apply: impl FnOnce(&mut CommandCheckpoint) -> Result<CheckpointChange<T>, E>,
    ) -> Result<T, CheckpointUpdateError<E>> {
        self.update_inner(None, apply)
    }

    /// Require the exact reviewed V2 publication before entering the callback.
    /// The existing post-callback stale check still applies under the lease.
    pub fn update_if_bytes_match<T, E>(
        &mut self,
        expected: &[u8],
        apply: impl FnOnce(&mut CommandCheckpoint) -> Result<CheckpointChange<T>, E>,
    ) -> Result<T, CheckpointUpdateError<E>> {
        self.update_inner(Some(expected), apply)
    }

    /// Publish a validated caller-supplied state only from the exact reference,
    /// or confirm that the exact replacement bytes are already present.
    /// Any other V2 state, including receipt-only changes, is stale.
    /// This does not establish who wrote equivalent bytes or protect against
    /// programs that ignore the directory lease.
    pub fn replace_exact_or_confirm(
        &mut self,
        expected: &[u8],
        replacement: &CommandCheckpoint,
    ) -> Result<ExactReplacement, CheckpointError> {
        let target = encode_v2(replacement)?;
        let (before, _) = read_published_v2(&self.path)?;
        if before == target {
            return Ok(ExactReplacement::AlreadyExact);
        }
        if before != expected || read_published_bytes(&self.path)? != before {
            return Err(CheckpointError::StalePublication);
        }
        save(&self.path, &replacement.state, &replacement.receipts)?;
        Ok(ExactReplacement::Published)
    }

    fn update_inner<T, E>(
        &mut self,
        expected: Option<&[u8]>,
        apply: impl FnOnce(&mut CommandCheckpoint) -> Result<CheckpointChange<T>, E>,
    ) -> Result<T, CheckpointUpdateError<E>> {
        let checkpoint = CheckpointUpdateError::Checkpoint;
        let (before, mut staged) = read_published_v2(&self.path).map_err(checkpoint)?;
        if expected.is_some_and(|expected| expected != before) {
            return Err(checkpoint(CheckpointError::StalePublication));
        }
        let change = apply(&mut staged).map_err(CheckpointUpdateError::Apply)?;
        if read_published_bytes(&self.path).map_err(checkpoint)? != before {
            return Err(checkpoint(CheckpointError::StalePublication));
        }
        match change {
            CheckpointChange::Keep(result) => Ok(result),
            CheckpointChange::Replace(result) => {
                save(&self.path, &staged.state, &staged.receipts).map_err(checkpoint)?;
                Ok(result)
            }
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn dropping_the_writer_releases_the_lease_while_an_inherited_handle_survives() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let scratch = Scratch(std::env::temp_dir().join(format!(
            "simumonde-writer-description-{}-{now}",
            std::process::id()
        )));
        fs::create_dir(&scratch.0).unwrap();
        let path = scratch.0.join("published.bin");
        fs::write(&path, b"opaque published marker").unwrap();

        let owner = CheckpointWriter::acquire(&path).unwrap();
        // Another thread may fork a subprocess during this lease. On Unix
        // close-on-exec only runs after the inherited description briefly
        // exists in the child. Keep a duplicate alive to model that interval.
        let inherited = owner._lease.try_clone().unwrap();
        assert!(matches!(
            CheckpointWriter::acquire(&path),
            Err(CheckpointError::WriterBusy)
        ));
        drop(owner);

        let next = CheckpointWriter::acquire(&path).expect("the owner ended its lease");
        assert!(matches!(
            CheckpointWriter::acquire(&path),
            Err(CheckpointError::WriterBusy)
        ));
        drop(inherited);
        assert!(matches!(
            CheckpointWriter::acquire(&path),
            Err(CheckpointError::WriterBusy)
        ));
        drop(next);
        CheckpointWriter::acquire(&path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"opaque published marker");
    }
}
