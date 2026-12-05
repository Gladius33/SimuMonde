//! Optional file handoff for a caller-owned trusted local directory.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use super::{InvalidPrefixRecord, MAX_PREFIX_RECORD_BYTES, WarmPrefix};

static DRAFT_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum PrefixFileError {
    Io(io::Error),
    Invalid(InvalidPrefixRecord),
}

impl From<io::Error> for PrefixFileError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

struct Draft(PathBuf);
impl Drop for Draft {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn create_draft(parent: &Path) -> io::Result<(Draft, File)> {
    for _ in 0..16 {
        let nonce = DRAFT_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(
            ".simumonde-warm-{:x}-{nonce:x}.draft",
            std::process::id()
        ));
        match OpenOptions::new().create_new(true).write(true).open(&path) {
            Ok(f) => return Ok((Draft(path), f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate replay draft",
    ))
}

impl WarmPrefix {
    /// Write a complete record and create a new destination link after the
    /// contents are flushed. A prior file is never replaced. The caller must
    /// control the directory and use a local filesystem supporting hard links.
    /// No promise is made about directory durability following power loss.
    pub fn save_new_record(&self, destination: &Path) -> Result<(), PrefixFileError> {
        if destination.file_name().is_none() {
            return Err(
                io::Error::new(io::ErrorKind::InvalidInput, "expected file destination").into(),
            );
        }
        let parent = destination.parent().unwrap_or_else(|| Path::new("."));
        let (draft, mut file) = create_draft(parent)?;
        file.write_all(&self.to_record())?;
        file.sync_all()?;
        drop(file);
        fs::hard_link(&draft.0, destination)?;
        Ok(())
    }

    /// Read at most one bounded record from a caller-owned regular file.
    /// Use the trusted operator's directory rather than arbitrary network paths
    /// or attacker-controlled file trees. This operation does not start Pulse.
    pub fn load_record_file(path: &Path) -> Result<Self, PrefixFileError> {
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.file_type().is_file() || metadata.len() > MAX_PREFIX_RECORD_BYTES as u64 {
            return Err(PrefixFileError::Invalid(InvalidPrefixRecord));
        }
        let mut data = Vec::new();
        File::open(path)?
            .take((MAX_PREFIX_RECORD_BYTES + 1) as u64)
            .read_to_end(&mut data)?;
        Self::from_record(&data).map_err(PrefixFileError::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SexModel, SyntheticProfile, reconstruction::WarmBaseline};

    #[test]
    fn bounded_handoff_refuses_replacement_and_nonrecord_digest() {
        let tmp = std::env::temp_dir().join(format!(
            "simumonde-prefix-file-{}-{}",
            std::process::id(),
            DRAFT_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&tmp).unwrap();
        struct Clean(PathBuf);
        impl Drop for Clean {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Clean(tmp.clone());
        let chosen = tmp.join("prefix");
        let p = WarmPrefix {
            profile: SyntheticProfile {
                sex_model: SexModel::Female,
                age_years: 37.0,
                height_m: 1.66,
                weight_kg: 65.0,
            },
            condition: None,
            baseline: WarmBaseline {
                native_revision: "5e29e5b".into(),
                clock_seconds: 18.0,
                initial: None,
            },
            observed: vec![],
        };
        p.save_new_record(&chosen).unwrap();
        assert_eq!(
            WarmPrefix::load_record_file(&chosen).unwrap().to_record(),
            p.to_record()
        );
        assert!(p.save_new_record(&chosen).is_err());
        assert_eq!(fs::read(&chosen).unwrap(), p.to_record());
        assert_eq!(fs::read_dir(&tmp).unwrap().count(), 1);
        assert!(WarmPrefix::load_record_file(&tmp).is_err());
        fs::write(&chosen, [0; MAX_PREFIX_RECORD_BYTES + 1]).unwrap();
        assert!(matches!(
            WarmPrefix::load_record_file(&chosen),
            Err(PrefixFileError::Invalid(_))
        ));
    }
}
