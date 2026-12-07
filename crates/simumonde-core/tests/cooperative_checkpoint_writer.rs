use simumonde_core::command_checkpoint::{CheckpointError, CheckpointWriter};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const LOCK_NAME: &str = ".simumonde-writer-lock";
static COUNTER: AtomicU64 = AtomicU64::new(0);

struct PrivateDirectory(PathBuf);

impl PrivateDirectory {
    fn create() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-cooperative-writer-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("test directory: {error}"),
            }
        }
    }
}

impl Drop for PrivateDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn writer_lock_is_stable_and_busy_until_the_owner_drops() {
    let dir = PrivateDirectory::create();
    let first = dir.0.join("first.sm");
    let other = dir.0.join("other.sm");
    fs::write(&first, [7]).unwrap();
    fs::write(&other, [9]).unwrap();
    let owner = CheckpointWriter::acquire(&first).unwrap();
    assert!(matches!(
        CheckpointWriter::acquire(&dir.0.join(".").join("first.sm")),
        Err(CheckpointError::WriterBusy)
    ));
    assert!(matches!(
        CheckpointWriter::acquire(&other),
        Err(CheckpointError::WriterBusy)
    ));
    assert_eq!(fs::read(&first).unwrap(), [7]);
    assert_eq!(fs::read(&other).unwrap(), [9]);
    let lock = dir.0.join(LOCK_NAME);
    assert_eq!(fs::metadata(&lock).unwrap().len(), 0);
    drop(owner);
    assert!(lock.exists());
    assert!(CheckpointWriter::acquire(&other).is_ok());
}

#[test]
fn writer_refuses_a_foreign_sidecar_without_truncating_it() {
    let dir = PrivateDirectory::create();
    let path = dir.0.join("first.sm");
    fs::write(&path, [7]).unwrap();
    let lock = dir.0.join(LOCK_NAME);
    fs::write(&lock, b"foreign").unwrap();
    assert!(matches!(
        CheckpointWriter::acquire(&path),
        Err(CheckpointError::InvalidPath)
    ));
    assert_eq!(fs::read(&lock).unwrap(), b"foreign");
    assert_eq!(fs::read(&path).unwrap(), [7]);
}

#[cfg(unix)]
#[test]
fn writer_rejects_checkpoint_and_sidecar_links() {
    use std::os::unix::fs::symlink;
    let dir = PrivateDirectory::create();
    let actual = dir.0.join("actual.sm");
    let alias = dir.0.join("alias.sm");
    fs::write(&actual, [7]).unwrap();
    symlink(&actual, &alias).unwrap();
    assert!(matches!(
        CheckpointWriter::acquire(&alias),
        Err(CheckpointError::InvalidPath)
    ));
    let lock = dir.0.join(LOCK_NAME);
    assert!(!lock.exists());
    let other = dir.0.join("foreign");
    fs::write(&other, []).unwrap();
    symlink(&other, &lock).unwrap();
    assert!(matches!(
        CheckpointWriter::acquire(&actual),
        Err(CheckpointError::InvalidPath)
    ));
    assert_eq!(fs::read(&actual).unwrap(), [7]);
    assert_eq!(fs::metadata(&other).unwrap().len(), 0);
}
