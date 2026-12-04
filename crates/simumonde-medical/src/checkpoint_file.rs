//! File exchange for the synthetic passive checkpoint; existing paths are
//! never replaced. Publication uses a same-directory hard link and therefore
//! requires a filesystem that supports hard links. This is not a power-loss
//! durability or multi-writer update protocol.

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use crate::{
    coupled_passive::CoupledPassive,
    passive_checkpoint::{PASSIVE_CHECKPOINT_LEN, PassiveCheckpointError},
};

static TEMP_NONCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum CheckpointFileError {
    Io(io::Error),
    Invalid(PassiveCheckpointError),
    NotRegularFile,
}

impl From<io::Error> for CheckpointFileError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Read exactly one bounded model record from a regular file.
pub fn read_checkpoint(path: &Path) -> Result<CoupledPassive, CheckpointFileError> {
    let bytes = read_bounded_regular(path, PASSIVE_CHECKPOINT_LEN)?;
    CoupledPassive::decode_checkpoint(&bytes).map_err(CheckpointFileError::Invalid)
}

pub(crate) fn read_bounded_regular(
    path: &Path,
    max: usize,
) -> Result<Vec<u8>, CheckpointFileError> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(CheckpointFileError::NotRegularFile);
    }
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(CheckpointFileError::NotRegularFile);
    }
    let mut bytes = Vec::with_capacity(max + 1);
    file.take((max + 1) as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Publish one complete checkpoint at a new path; no overwrite fallback.
pub fn write_new_checkpoint(
    path: &Path,
    state: &CoupledPassive,
) -> Result<(), CheckpointFileError> {
    write_new_record(path, &state.encode_checkpoint())
}

pub(crate) fn write_new_record(path: &Path, raw: &[u8]) -> Result<(), CheckpointFileError> {
    let parent = path
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if path.file_name().is_none() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput).into());
    }
    for _ in 0..64 {
        let nonce = TEMP_NONCE.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(".p01-checkpoint-{}-{nonce}", std::process::id()));
        if temp_path.file_name() == path.file_name() {
            continue;
        }
        let mut file = match File::create_new(&temp_path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        };
        let staged = file.write_all(raw).and_then(|()| file.sync_all());
        drop(file);
        let published = staged.and_then(|()| fs::hard_link(&temp_path, path));
        let _ = fs::remove_file(temp_path);
        return published.map_err(CheckpointFileError::Io);
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        arterial_reservoir::{
            ArterialReservoir, ComplianceMlPerMmhg, PressureMmhg, ResistanceMmhgSPerMl, VolumeMl,
        },
        exchange_contract::{ExchangeStores, Nanomoles},
        respiratory_mechanics::{PassiveCompartment, PassiveRc},
    };
    use std::{ffi::OsStr, path::PathBuf};

    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            loop {
                let serial = TEMP_NONCE.fetch_add(1, Ordering::Relaxed);
                let candidate = std::env::temp_dir().join(format!(
                    "simumonde-p01-file-test-{}-{serial}",
                    std::process::id()
                ));
                match fs::create_dir(&candidate) {
                    Ok(()) => return Self(candidate),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("test directory: {error}"),
                }
            }
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn state() -> CoupledPassive {
        let reservoir = ArterialReservoir::new(
            PressureMmhg::new(1.0).unwrap(),
            ComplianceMlPerMmhg::new(2.0).unwrap(),
            ResistanceMmhgSPerMl::new(1.0).unwrap(),
            VolumeMl::new(4.0).unwrap(),
        )
        .unwrap();
        let respiratory = PassiveCompartment::new(PassiveRc::new(2.0, 1.0).unwrap(), 0.0).unwrap();
        let exchange = ExchangeStores::new(Nanomoles::new(6), Nanomoles::new(2));
        CoupledPassive::new(Some(reservoir), Some(respiratory), Some(exchange)).unwrap()
    }

    #[test]
    fn actual_file_round_trip_and_refusal_to_overwrite_are_exact() {
        let root = TestDir::new();
        let path = root.0.join("fictional state.bin");
        let fixture = state();
        write_new_checkpoint(&path, &fixture).unwrap();
        assert_eq!(read_checkpoint(&path).unwrap(), fixture);
        let before = fs::read(&path).unwrap();
        assert!(matches!(
            write_new_checkpoint(&path, &fixture),
            Err(CheckpointFileError::Io(error)) if error.kind() == io::ErrorKind::AlreadyExists
        ));
        assert_eq!(fs::read(&path).unwrap(), before);
        let names = fs::read_dir(&root.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        assert_eq!(names, [OsStr::new("fictional state.bin")]);
    }

    #[test]
    fn actual_directory_and_oversized_record_are_refused() {
        let root = TestDir::new();
        assert!(matches!(
            read_checkpoint(&root.0),
            Err(CheckpointFileError::NotRegularFile)
        ));
        let path = root.0.join("oversized.bin");
        let mut contents = state().encode_checkpoint().to_vec();
        contents.extend_from_slice(&[0; 128]);
        fs::write(&path, contents).unwrap();
        assert!(matches!(
            read_checkpoint(&path),
            Err(CheckpointFileError::Invalid(_))
        ));
    }
}
