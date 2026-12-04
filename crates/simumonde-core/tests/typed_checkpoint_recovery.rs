use simumonde_core::command_checkpoint::{
    CommandSession, TypedRecoveryFile as Status, TypedRecoveryInspection, inspect_typed_recovery,
};
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..64 {
            let suffix = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "simumonde-typed-recovery-{}-{nonce}-{suffix}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(error) => panic!("create typed recovery scratch: {error}"),
            }
        }
        panic!("no available typed recovery scratch")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn distinguishes_invalid_envelope_from_typed_rejection_without_writing() {
    let dir = Scratch::new();
    let committed = dir.0.join("clock.chk");
    let other = dir.0.join("other.chk");
    let stage = dir.0.join(".simumonde-stage-1-0");
    CommandSession::create(&committed, vec![7]).unwrap();
    CommandSession::create(&other, vec![8]).unwrap();
    fs::copy(&other, &stage).unwrap();

    let original = fs::read(&committed).unwrap();
    let incompatible = fs::read(&stage).unwrap();
    let valid = |state: &[u8]| state == [7];
    assert_eq!(
        inspect_typed_recovery(&committed, &stage, valid).unwrap(),
        TypedRecoveryInspection {
            committed: Status::ValidState,
            staging: Status::RejectedState
        }
    );
    assert_eq!(fs::read(&committed).unwrap(), original);
    assert_eq!(fs::read(&stage).unwrap(), incompatible);

    fs::write(&stage, &incompatible[..incompatible.len() - 3]).unwrap();
    assert_eq!(
        inspect_typed_recovery(&committed, &stage, valid)
            .unwrap()
            .staging,
        Status::InvalidEnvelope
    );

    // V1 uses the same body but lacks the checksum. Even an intact one is
    // never forwarded to the typed validator.
    let mut legacy = incompatible;
    legacy[7] = b'1';
    legacy.truncate(legacy.len() - 4);
    fs::write(&stage, legacy).unwrap();
    let calls = Cell::new(0);
    assert_eq!(
        inspect_typed_recovery(&committed, &stage, |state| {
            calls.set(calls.get() + 1);
            valid(state)
        })
        .unwrap()
        .staging,
        Status::UnsupportedV1
    );
    assert_eq!(calls.get(), 1);
}

#[test]
fn valid_stage_does_not_replace_missing_destination_and_symlinks_are_not_followed() {
    let dir = Scratch::new();
    let missing = dir.0.join("missing.chk");
    let original = dir.0.join("original.chk");
    let stage = dir.0.join(".simumonde-stage-7-0");
    CommandSession::create(&original, vec![7]).unwrap();
    fs::copy(&original, &stage).unwrap();
    assert_eq!(
        inspect_typed_recovery(&missing, &stage, |state| state == [7]).unwrap(),
        TypedRecoveryInspection {
            committed: Status::Missing,
            staging: Status::ValidState
        }
    );
    assert!(!missing.exists());
    assert_eq!(fs::read(&stage).unwrap(), fs::read(&original).unwrap());

    #[cfg(unix)]
    {
        fs::remove_file(&stage).unwrap();
        std::os::unix::fs::symlink(&original, &stage).unwrap();
        assert_eq!(
            inspect_typed_recovery(&missing, &stage, |_| true)
                .unwrap()
                .staging,
            Status::NotRegularFile
        );
    }
}
