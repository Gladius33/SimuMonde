use simumonde_core::command_checkpoint::{CheckpointError, CommandSession, STATE_LIMIT, load};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "simumonde-checkpoint-create-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => panic!("test directory: {e}"),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn initialized_file_reopens_and_never_clobbers_existing_bytes() {
    let dir = Scratch::new();
    let path = dir.0.join("checkpoint");
    let session = CommandSession::create(&path, vec![1, 2]).unwrap();
    assert_eq!(session.state(), [1, 2]);
    assert_eq!(CommandSession::open(&path).unwrap().state(), [1, 2]);
    assert!(load(&path).unwrap().receipts.is_empty());
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    let valid = fs::read(&path).unwrap();
    assert!(valid.starts_with(b"SMCMIT02"));

    for before in [valid, b"not a checkpoint".to_vec()] {
        fs::write(&path, &before).unwrap();
        assert!(matches!(CommandSession::create(&path, vec![9]),
            Err(CheckpointError::Io(e)) if e.kind() == ErrorKind::AlreadyExists));
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }
}

#[test]
fn racing_initializers_have_a_single_winner() {
    let dir = Scratch::new();
    let path = dir.0.join("checkpoint");
    let start = Arc::new(Barrier::new(2));
    let handles = [15, 92].map(|value| {
        let path = path.clone();
        let start = start.clone();
        std::thread::spawn(move || {
            start.wait();
            (value, CommandSession::create(&path, vec![value]))
        })
    });

    let mut winners = Vec::new();
    for handle in handles {
        let (value, result) = handle.join().unwrap();
        match result {
            Ok(session) => {
                assert_eq!(session.state(), [value]);
                winners.push(value);
            }
            Err(CheckpointError::Io(e)) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(other) => panic!("unexpected failure: {other:?}"),
        }
    }
    assert_eq!(winners.len(), 1);
    assert_eq!(load(&path).unwrap().state, winners);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[test]
fn oversized_initial_state_leaves_no_stage_or_destination() {
    let dir = Scratch::new();
    let path = dir.0.join("checkpoint");
    assert!(matches!(
        CommandSession::create(&path, vec![0; STATE_LIMIT + 1]),
        Err(CheckpointError::TooLarge)
    ));
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}
